//! Strictly user-initiated Maxroll Diablo IV URL importer, `ADR-0007` dual-phase
//! Level 1–70 normalizer, Codex Aspect fallback harvester, and companion-guide merger.
//!
//! `nem-diablo4-core` remains strictly HTTP-free: this module defines the single-hop
//! [`MaxrollTransport`] trait and owns the `0..=5` manual redirect loop, host/slug
//! validation, `<= 2 MiB` cap, and `>= 300s` TTL disk cache. Production
//! `UreqMaxrollTransport` lives exclusively in `nem-diablo4-window`.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;
use url::{Host, Url};

use crate::catalog::{CompiledD4Catalog, sanitize_d4_display_text};
use crate::model::{
    BuildPack, ClassId, ClassMechanic, CodexAspectPriority, GearSlotId, ItemRarity,
    LootFilterPreset, LootFilterSource, MercenaryPairing, PaperDollSlotId, ParagonBoardPlacement,
    ParagonStep, ProgressionPhase, ProgressionProfile, SkillBarEntry, SkillTreeStep,
    TalismanSlotId, TargetAffix, TargetAspect, TargetItem, WarPlanEntry,
};

pub const MAXROLL_ALLOWED_HOSTS: &[&str] =
    &["maxroll.gg", "planners.maxroll.gg", "assets-ng.maxroll.gg"];
pub const MAXROLL_MAX_REDIRECTS: usize = 5;
pub const MAXROLL_MAX_PROFILE_BYTES: usize = 2 * 1024 * 1024;
pub const MAXROLL_MIN_CACHE_TTL_SECS: u64 = 300;
pub const MAXROLL_MAX_CACHE_TTL_SECS: u64 = 86_400;
pub const MAXROLL_PLANNER_ID_MAX_LEN: usize = 64;
pub const MAXROLL_GUIDE_SLUG_MAX_LEN: usize = 128;

/// Canonical 5-bracket cumulative leveling skill-point budgets (`ADR-0007`).
pub const LEVELING_SLICE_BUDGETS: [(u8, u8, u8); 5] = [
    (1, 15, 15),
    (16, 30, 30),
    (31, 45, 45),
    (46, 60, 60),
    (61, 70, 70),
];

const PARAGON_BOARD_CELL_COUNT: u16 = 441;
const PARAGON_BOARD_WIDTH: u16 = 21;
const DEFAULT_CLASS_MECHANIC_UNLOCK_LEVEL: u8 = 15;

static CACHE_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaxrollHttpResponse {
    pub status: u16,
    pub location: Option<String>,
    pub cache_control: Option<String>,
    pub body: Vec<u8>,
}

/// Single-hop HTTPS transport port (`B10`, `N19`).
pub trait MaxrollTransport {
    fn fetch_https(&self, url: &str, max_bytes: usize)
    -> Result<MaxrollHttpResponse, MaxrollError>;
}

pub trait Clock {
    fn now_unix_secs(&self) -> u64;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_unix_secs(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaxrollD4Url {
    Planner {
        profile_id: String,
        canonical_url: String,
        api_url: String,
    },
    BuildGuide {
        slug: String,
        canonical_url: String,
    },
}

impl MaxrollD4Url {
    pub fn canonical_url(&self) -> &str {
        match self {
            MaxrollD4Url::Planner { canonical_url, .. } => canonical_url,
            MaxrollD4Url::BuildGuide { canonical_url, .. } => canonical_url,
        }
    }

    pub fn fetch_url(&self) -> &str {
        match self {
            MaxrollD4Url::Planner { api_url, .. } => api_url,
            MaxrollD4Url::BuildGuide { canonical_url, .. } => canonical_url,
        }
    }

    fn cache_key(&self) -> String {
        match self {
            MaxrollD4Url::Planner { profile_id, .. } => format!("planner_{profile_id}"),
            MaxrollD4Url::BuildGuide { slug, .. } => format!("guide_{slug}"),
        }
    }

    fn cache_ext(&self) -> &'static str {
        match self {
            MaxrollD4Url::Planner { .. } => "json",
            MaxrollD4Url::BuildGuide { .. } => "html",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MaxrollImportReceipt {
    pub pack: BuildPack,
    pub source_url: String,
    pub from_cache: bool,
    pub cache_ttl_secs: u64,
}

#[derive(Debug, Error)]
pub enum MaxrollError {
    #[error("invalid or unsupported Maxroll Diablo IV URL: {0}")]
    InvalidUrl(String),
    #[error("disallowed Maxroll host or redirect target: {0}")]
    DisallowedHost(String),
    #[error("response exceeded {max} byte cap")]
    PayloadTooLarge { max: usize },
    #[error("too many redirects (exceeded {max} hops)")]
    TooManyRedirects { max: usize },
    #[error("Maxroll network error: {0}")]
    Network(String),
    #[error("Maxroll JSON parse error: {0}")]
    InvalidJson(String),
    #[error("Maxroll build guide missing inline plannerProfile or planner link: {0}")]
    MissingRemixProfile(String),
    #[error("Maxroll profile contains no usable Diablo IV progression profiles: {0}")]
    EmptyProfile(String),
    #[error("invalid Paragon board rotation {raw} on board '{board_id}' (must be 0..=3)")]
    InvalidParagonRotation { board_id: String, raw: i64 },
    #[error("invalid Paragon cell key '{raw_key}' on board '{board_id}' (must be 0..441)")]
    InvalidParagonCell { board_id: String, raw_key: String },
    #[error("cannot merge companion guide: class mismatch ({base:?} vs {companion:?})")]
    ClassMismatch { base: ClassId, companion: ClassId },
    #[error("cache I/O error: {0}")]
    Io(String),
}

/// Strict `[A-Za-z0-9_-]` slug/ID validator (non-empty, not `"."`/`".."`, `<= max_len`).
pub fn is_safe_slug(raw: &str, max_len: usize) -> bool {
    !raw.is_empty()
        && raw.len() <= max_len
        && raw != "."
        && raw != ".."
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn raw_authority_has_explicit_port(trimmed: &str) -> bool {
    let Some(after_scheme) = trimmed.strip_prefix("https://") else {
        return false;
    };
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host_part = authority
        .rsplit_once('@')
        .map_or(authority, |(_, right)| right);
    host_part.contains(':')
}

fn raw_path_has_dot_segment(trimmed: &str) -> bool {
    let Some(after_scheme) = trimmed.split_once("://").map(|(_, rest)| rest) else {
        return false;
    };
    let Some((_, path_and_rest)) = after_scheme.split_once('/') else {
        return false;
    };
    let raw_path = path_and_rest.split(['?', '#']).next().unwrap_or_default();
    raw_path
        .split('/')
        .any(|seg| seg == "." || seg == ".." || seg.contains('\\'))
}

/// Validates any outbound Maxroll HTTPS fetch URL against the strict host allowlist,
/// rejecting non-HTTPS schemes, userinfo, custom/explicit ports, and IP literals.
pub fn validate_maxroll_fetch_url(raw: &str) -> Result<Url, MaxrollError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return Err(MaxrollError::InvalidUrl(
            "empty or contains control characters".into(),
        ));
    }
    let url = Url::parse(trimmed).map_err(|e| MaxrollError::InvalidUrl(e.to_string()))?;
    if url.scheme() != "https" {
        return Err(MaxrollError::DisallowedHost(format!(
            "HTTPS required (got '{}')",
            url.scheme()
        )));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(MaxrollError::DisallowedHost(
            "userinfo is forbidden in Maxroll URLs".into(),
        ));
    }
    if url.port().is_some() || raw_authority_has_explicit_port(trimmed) {
        return Err(MaxrollError::DisallowedHost(
            "custom ports are forbidden in Maxroll URLs".into(),
        ));
    }
    let host = match url.host() {
        Some(Host::Domain(domain)) => domain,
        Some(Host::Ipv4(_) | Host::Ipv6(_)) => {
            return Err(MaxrollError::DisallowedHost(
                "IP literal hosts are forbidden".into(),
            ));
        }
        None => {
            return Err(MaxrollError::DisallowedHost("missing host".into()));
        }
    };
    if !MAXROLL_ALLOWED_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        return Err(MaxrollError::DisallowedHost(format!(
            "host '{host}' is not in Maxroll allowlist"
        )));
    }
    Ok(url)
}

/// Validates a user-pasted Maxroll Diablo IV planner or build-guide URL.
pub fn validate_maxroll_d4_url(raw: &str) -> Result<MaxrollD4Url, MaxrollError> {
    let trimmed = raw.trim();
    if raw_path_has_dot_segment(trimmed) {
        return Err(MaxrollError::InvalidUrl(
            "path traversal segments are forbidden".into(),
        ));
    }
    let url = validate_maxroll_fetch_url(trimmed)?;
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let segments: Vec<&str> = url.path().split('/').filter(|s| !s.is_empty()).collect();

    if host == "maxroll.gg" && segments.len() == 3 && segments[0].eq_ignore_ascii_case("d4") {
        if segments[1].eq_ignore_ascii_case("planner") {
            let id = segments[2];
            if !is_safe_slug(id, MAXROLL_PLANNER_ID_MAX_LEN) {
                return Err(MaxrollError::InvalidUrl(format!(
                    "invalid planner profile ID '{id}'"
                )));
            }
            return Ok(MaxrollD4Url::Planner {
                profile_id: id.to_string(),
                canonical_url: format!("https://maxroll.gg/d4/planner/{id}"),
                api_url: format!("https://planners.maxroll.gg/profiles/load/d4/{id}"),
            });
        }
        if segments[1].eq_ignore_ascii_case("build-guides") {
            let slug = segments[2];
            if !is_safe_slug(slug, MAXROLL_GUIDE_SLUG_MAX_LEN) {
                return Err(MaxrollError::InvalidUrl(format!(
                    "invalid build-guide slug '{slug}'"
                )));
            }
            return Ok(MaxrollD4Url::BuildGuide {
                slug: slug.to_string(),
                canonical_url: format!("https://maxroll.gg/d4/build-guides/{slug}"),
            });
        }
    }

    if host == "planners.maxroll.gg"
        && segments.len() == 4
        && segments[0].eq_ignore_ascii_case("profiles")
        && segments[1].eq_ignore_ascii_case("load")
        && segments[2].eq_ignore_ascii_case("d4")
    {
        let id = segments[3];
        if !is_safe_slug(id, MAXROLL_PLANNER_ID_MAX_LEN) {
            return Err(MaxrollError::InvalidUrl(format!(
                "invalid planner profile ID '{id}'"
            )));
        }
        return Ok(MaxrollD4Url::Planner {
            profile_id: id.to_string(),
            canonical_url: format!("https://maxroll.gg/d4/planner/{id}"),
            api_url: format!("https://planners.maxroll.gg/profiles/load/d4/{id}"),
        });
    }

    Err(MaxrollError::InvalidUrl(
        "expected https://maxroll.gg/d4/planner/<id>, https://planners.maxroll.gg/profiles/load/d4/<id>, or https://maxroll.gg/d4/build-guides/<slug>".into(),
    ))
}

/// Parses `s-maxage=<secs>` (or `max-age=<secs>` fallback) from HTTP `Cache-Control`,
/// clamping strictly to [`MAXROLL_MIN_CACHE_TTL_SECS`]..=[`MAXROLL_MAX_CACHE_TTL_SECS`]
/// (`300..=86_400` seconds, `SP7`).
pub fn parse_cache_control_ttl_secs(header: Option<&str>) -> u64 {
    let Some(raw) = header else {
        return MAXROLL_MIN_CACHE_TTL_SECS;
    };
    let mut s_maxage: Option<u64> = None;
    let mut max_age: Option<u64> = None;
    for part in raw.split(',') {
        let trimmed = part.trim().to_ascii_lowercase();
        if let Some(val) = trimmed.strip_prefix("s-maxage=")
            && let Ok(n) = val.trim().parse::<u64>()
        {
            s_maxage = Some(n);
        } else if let Some(val) = trimmed.strip_prefix("max-age=")
            && let Ok(n) = val.trim().parse::<u64>()
        {
            max_age = Some(n);
        }
    }
    s_maxage
        .or(max_age)
        .unwrap_or(MAXROLL_MIN_CACHE_TTL_SECS)
        .clamp(MAXROLL_MIN_CACHE_TTL_SECS, MAXROLL_MAX_CACHE_TTL_SECS)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct MaxrollCacheMeta {
    entries: BTreeMap<String, MaxrollCacheEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MaxrollCacheEntry {
    fetched_at_secs: u64,
    ttl_secs: u64,
    filename: String,
    source_url: String,
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = OsString::from(path.as_os_str());
    os.push(suffix);
    PathBuf::from(os)
}

fn write_cache_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), MaxrollError> {
    let seq = CACHE_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = append_suffix(target, &format!(".tmp.{}.{seq}", std::process::id()));
    let write_res = (|| -> Result<(), std::io::Error> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(MaxrollError::Io(err.to_string()));
    }
    if let Err(err) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(MaxrollError::Io(err.to_string()));
    }
    Ok(())
}

/// Returns the number of cached Maxroll entries currently stored under `cache_dir`.
pub fn count_maxroll_cache_entries(cache_dir: &Path) -> usize {
    if !cache_dir.exists() {
        return 0;
    }
    let meta_path = cache_dir.join("meta.json");
    if let Ok(bytes) = fs::read(&meta_path)
        && let Ok(meta) = serde_json::from_slice::<MaxrollCacheMeta>(&bytes)
        && !meta.entries.is_empty()
    {
        return meta.entries.len();
    }
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let p = e.path();
            p.is_file() && p.file_name().and_then(|n| n.to_str()) != Some("meta.json")
        })
        .count()
}

/// Removes all cached Maxroll files under `cache_dir`, returning the number of deleted files.
pub fn clear_maxroll_cache(cache_dir: &Path) -> Result<usize, MaxrollError> {
    if !cache_dir.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    let entries = fs::read_dir(cache_dir).map_err(|e| MaxrollError::Io(e.to_string()))?;
    for entry in entries {
        let entry = entry.map_err(|e| MaxrollError::Io(e.to_string()))?;
        let path = entry.path();
        if path.is_dir() {
            removed += clear_maxroll_cache(&path)?;
            let _ = fs::remove_dir(&path);
        } else if path.is_file() {
            fs::remove_file(&path).map_err(|e| MaxrollError::Io(e.to_string()))?;
            removed += 1;
        }
    }
    Ok(removed)
}

fn fetch_https_with_redirects(
    initial_url: &str,
    max_bytes: usize,
    transport: &dyn MaxrollTransport,
) -> Result<MaxrollHttpResponse, MaxrollError> {
    let mut current = validate_maxroll_fetch_url(initial_url)?;
    for hop in 0..=MAXROLL_MAX_REDIRECTS {
        let resp = transport.fetch_https(current.as_str(), max_bytes)?;
        if resp.body.len() > max_bytes {
            return Err(MaxrollError::PayloadTooLarge { max: max_bytes });
        }
        if matches!(resp.status, 301 | 302 | 303 | 307 | 308) {
            if hop == MAXROLL_MAX_REDIRECTS {
                return Err(MaxrollError::TooManyRedirects {
                    max: MAXROLL_MAX_REDIRECTS,
                });
            }
            let loc = resp.location.as_deref().ok_or_else(|| {
                MaxrollError::Network(format!("HTTP {} redirect missing Location", resp.status))
            })?;
            let next = current
                .join(loc)
                .map_err(|e| MaxrollError::DisallowedHost(e.to_string()))?;
            current = validate_maxroll_fetch_url(next.as_str())?;
            continue;
        }
        if resp.status != 200 {
            return Err(MaxrollError::Network(format!(
                "HTTP {} from {}",
                resp.status,
                current.as_str()
            )));
        }
        return Ok(resp);
    }
    Err(MaxrollError::TooManyRedirects {
        max: MAXROLL_MAX_REDIRECTS,
    })
}

fn load_cached_text(cache_dir: &Path, cache_key: &str, now_secs: u64) -> Option<(String, u64)> {
    let meta_path = cache_dir.join("meta.json");
    let meta: MaxrollCacheMeta = fs::read(&meta_path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())?;
    let entry = meta.entries.get(cache_key)?;
    let effective_ttl = entry
        .ttl_secs
        .clamp(MAXROLL_MIN_CACHE_TTL_SECS, MAXROLL_MAX_CACHE_TTL_SECS);
    if now_secs.saturating_sub(entry.fetched_at_secs) >= effective_ttl {
        return None;
    }
    let bytes = fs::read(cache_dir.join(&entry.filename)).ok()?;
    if bytes.len() > MAXROLL_MAX_PROFILE_BYTES {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    Some((text, effective_ttl))
}

fn store_cached_bytes(
    cache_dir: &Path,
    cache_key: &str,
    ext: &str,
    source_url: &str,
    bytes: &[u8],
    now_secs: u64,
    ttl_secs: u64,
) -> Result<(), MaxrollError> {
    fs::create_dir_all(cache_dir).map_err(|e| MaxrollError::Io(e.to_string()))?;
    let meta_path = cache_dir.join("meta.json");
    let mut meta: MaxrollCacheMeta = fs::read(&meta_path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();

    let filename = format!("{cache_key}.{ext}");
    write_cache_file_atomic(&cache_dir.join(&filename), bytes)?;
    meta.entries.insert(
        cache_key.to_string(),
        MaxrollCacheEntry {
            fetched_at_secs: now_secs,
            ttl_secs,
            filename,
            source_url: source_url.to_string(),
        },
    );
    let meta_bytes =
        serde_json::to_vec_pretty(&meta).map_err(|e| MaxrollError::Io(e.to_string()))?;
    write_cache_file_atomic(&meta_path, &meta_bytes)?;
    Ok(())
}

/// Strictly user-initiated Maxroll Diablo IV URL importer with injected single-hop
/// transport and clock, manual `0..=5` redirect validation, `<= 2 MiB` cap, and
/// `>= 300s` TTL disk caching under `cache_dir`.
pub fn import_maxroll_d4_url_with(
    raw_url: &str,
    cache_dir: &Path,
    catalog: &CompiledD4Catalog,
    transport: &dyn MaxrollTransport,
    clock: &dyn Clock,
) -> Result<MaxrollImportReceipt, MaxrollError> {
    let target = validate_maxroll_d4_url(raw_url)?;
    let now_secs = clock.now_unix_secs();
    let cache_key = target.cache_key();

    let (body_text, from_cache, ttl_secs, pending_cache_bytes) = if let Some((
        cached_text,
        cached_ttl,
    )) =
        load_cached_text(cache_dir, &cache_key, now_secs)
    {
        (cached_text, true, cached_ttl, None)
    } else {
        let resp =
            fetch_https_with_redirects(target.fetch_url(), MAXROLL_MAX_PROFILE_BYTES, transport)?;
        let fetched_ttl = parse_cache_control_ttl_secs(resp.cache_control.as_deref());
        let text = String::from_utf8(resp.body.clone())
            .map_err(|e| MaxrollError::InvalidJson(format!("non-UTF-8 response: {e}")))?;
        // Defer writing to disk cache until after parsing succeeds (`SP7`).
        (text, false, fetched_ttl, Some(resp.body))
    };

    let pack = match &target {
        MaxrollD4Url::Planner { canonical_url, .. } => {
            parse_maxroll_d4_planner_json(&body_text, Some(canonical_url), catalog)?
        }
        MaxrollD4Url::BuildGuide { canonical_url, .. } => {
            match extract_maxroll_d4_remix_profile(&body_text) {
                Ok((profile_val, block_link)) => {
                    if let Some(link) = block_link.as_deref() {
                        validate_embedded_planner_link_if_d4(link)?;
                    }
                    let mut pack =
                        parse_maxroll_d4_planner_value(&profile_val, Some(canonical_url), catalog)?;
                    apply_prose_codex_fallback(&mut pack, &body_text, catalog);
                    pack
                }
                Err(_) => {
                    let planner_id = extract_html_planner_id(&body_text)?.ok_or_else(|| {
                        MaxrollError::MissingRemixProfile(
                            "neither inline plannerProfile nor d4 planner link found".into(),
                        )
                    })?;
                    let planner_url = format!("https://maxroll.gg/d4/planner/{planner_id}");
                    let sub_receipt = import_maxroll_d4_url_with(
                        &planner_url,
                        cache_dir,
                        catalog,
                        transport,
                        clock,
                    )?;
                    let mut pack = sub_receipt.pack;
                    pack.source_url = Some(canonical_url.to_string());
                    apply_prose_codex_fallback(&mut pack, &body_text, catalog);
                    pack
                }
            }
        }
    };

    if let Some(raw_bytes) = pending_cache_bytes {
        store_cached_bytes(
            cache_dir,
            &cache_key,
            target.cache_ext(),
            target.canonical_url(),
            &raw_bytes,
            now_secs,
            ttl_secs,
        )?;
    }

    Ok(MaxrollImportReceipt {
        pack,
        source_url: target.canonical_url().to_string(),
        from_cache,
        cache_ttl_secs: ttl_secs,
    })
}

fn validate_embedded_planner_link_if_d4(link: &str) -> Result<(), MaxrollError> {
    if link.contains("/d4/planner/") || link.contains("/profiles/load/d4/") {
        validate_maxroll_d4_url(link)?;
    }
    Ok(())
}

/// Extracts a planner ID referenced inside guide HTML (e.g. `maxroll.gg/d4/planner/{id}`
/// or `planners.maxroll.gg/profiles/load/d4/{id}`) and enforces `is_safe_slug(id, 64)`.
fn extract_html_planner_id(raw_html: &str) -> Result<Option<String>, MaxrollError> {
    let markers = [
        "maxroll.gg/d4/planner/",
        "planners.maxroll.gg/profiles/load/d4/",
    ];
    for marker in markers {
        if let Some(pos) = raw_html.find(marker) {
            let tail = &raw_html[pos + marker.len()..];
            let end = tail
                .find(|c: char| {
                    matches!(c, '"' | '\'' | '<' | '>' | '?' | '#' | ')' | ']') || c.is_whitespace()
                })
                .unwrap_or(tail.len());
            let raw_id = &tail[..end];
            let raw_id = raw_id.trim_end_matches('/');
            if raw_id.contains('/')
                || raw_id.contains('\\')
                || !is_safe_slug(raw_id, MAXROLL_PLANNER_ID_MAX_LEN)
            {
                return Err(MaxrollError::InvalidUrl(format!(
                    "unsafe planner ID extracted from guide HTML: '{raw_id}'"
                )));
            }
            return Ok(Some(raw_id.to_string()));
        }
    }
    Ok(None)
}

/// Extracts an inline `plannerProfile` object and optional `attributes.link` from a
/// Maxroll Diablo IV Remix SSR `window.__remixContext` HTML document.
fn extract_maxroll_d4_remix_profile(
    raw_html: &str,
) -> Result<(Value, Option<String>), MaxrollError> {
    let marker = "window.__remixContext";
    let start_pos = raw_html.find(marker).ok_or_else(|| {
        MaxrollError::MissingRemixProfile("window.__remixContext not found".into())
    })?;
    let after_marker = &raw_html[start_pos + marker.len()..];
    let eq_pos = after_marker.find('=').ok_or_else(|| {
        MaxrollError::MissingRemixProfile("missing '=' after window.__remixContext".into())
    })?;
    let after_eq = after_marker[eq_pos + 1..].trim_start();
    let json_slice = extract_balanced_json_object(after_eq).ok_or_else(|| {
        MaxrollError::MissingRemixProfile("unterminated __remixContext JSON object".into())
    })?;

    let remix_ctx: Value = serde_json::from_str(json_slice)
        .map_err(|e| MaxrollError::InvalidJson(format!("__remixContext JSON error: {e}")))?;

    let loader_data = remix_ctx
        .pointer("/state/loaderData")
        .and_then(Value::as_object)
        .ok_or_else(|| MaxrollError::MissingRemixProfile("missing state.loaderData".into()))?;

    let mut candidate_posts: Vec<&Value> = Vec::new();
    if let Some(bp) = loader_data.get("branch-posts").and_then(|v| v.get("post")) {
        candidate_posts.push(bp);
    }
    for (k, v) in loader_data {
        if k != "branch-posts"
            && let Some(post) = v.get("post")
        {
            candidate_posts.push(post);
        }
    }

    for post in candidate_posts {
        let Some(blocks) = post.get("gutenbergBlock").and_then(Value::as_array) else {
            continue;
        };
        if let Some(found) = find_planner_block_recursive(blocks) {
            return Ok(found);
        }
    }

    Err(MaxrollError::MissingRemixProfile(
        "no maxroll/planner-page block with plannerProfile found".into(),
    ))
}

fn find_planner_block_recursive(blocks: &[Value]) -> Option<(Value, Option<String>)> {
    for block in blocks {
        let is_planner_block = block
            .get("blockName")
            .and_then(Value::as_str)
            .is_some_and(|n| n.eq_ignore_ascii_case("maxroll/planner-page"));
        if let Some(profile) = block.get("plannerProfile")
            && profile.is_object()
            && (is_planner_block || profile.get("data").is_some())
        {
            let link = block
                .pointer("/attributes/link")
                .and_then(Value::as_str)
                .map(str::to_string);
            return Some((profile.clone(), link));
        }
        if let Some(inner) = block.get("innerBlocks").and_then(Value::as_array)
            && let Some(found) = find_planner_block_recursive(inner)
        {
            return Some(found);
        }
    }
    None
}

fn extract_balanced_json_object(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    if bytes.first() != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escape = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(&s[..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Parses a Maxroll Diablo IV Build Guide SSR HTML page (`window.__remixContext`)
/// into a dual-phase [`BuildPack`], enriching Leveling stages with Codex Aspect prose
/// whenever `prof[0]` omits aspects.
pub fn parse_maxroll_d4_guide_html(
    raw_html: &str,
    source_url: Option<&str>,
    catalog: &CompiledD4Catalog,
) -> Result<BuildPack, MaxrollError> {
    let (profile_val, block_link) = extract_maxroll_d4_remix_profile(raw_html)?;
    if let Some(link) = block_link.as_deref() {
        validate_embedded_planner_link_if_d4(link)?;
    }
    let effective_url = source_url.or(block_link.as_deref());
    let mut pack = parse_maxroll_d4_planner_value(&profile_val, effective_url, catalog)?;
    apply_prose_codex_fallback(&mut pack, raw_html, catalog);
    Ok(pack)
}

/// Parses a Maxroll Diablo IV Planner JSON response (`planners.maxroll.gg/profiles/load/d4/{id}`),
/// handling both double-encoded `data` JSON strings and inline `data` objects.
pub fn parse_maxroll_d4_planner_json(
    raw_json: &str,
    source_url: Option<&str>,
    catalog: &CompiledD4Catalog,
) -> Result<BuildPack, MaxrollError> {
    let root: Value = serde_json::from_str(raw_json.trim())
        .map_err(|e| MaxrollError::InvalidJson(e.to_string()))?;
    parse_maxroll_d4_planner_value(&root, source_url, catalog)
}

/// Deterministically slices a flat leveling skill allocation sequence into 5 full-snapshot
/// prefix [`SkillTreeStep`] values (`15 / 30 / 45 / 60 / 70`, `ADR-0007`, `N15`).
pub fn slice_flat_leveling_allocations(flat_allocations: &[String]) -> Vec<SkillTreeStep> {
    LEVELING_SLICE_BUDGETS
        .iter()
        .map(|&(min_lv, max_lv, budget)| {
            let take = flat_allocations.len().min(usize::from(budget));
            let slice = flat_allocations[..take].to_vec();
            let target_ranks = compute_target_ranks(&slice);
            SkillTreeStep {
                id: format!("lv_{min_lv}_{max_lv}"),
                display_name: format!("Lv {min_lv}–{max_lv}"),
                allocations: slice,
                target_ranks,
            }
        })
        .collect()
}

fn compute_target_ranks(allocations: &[String]) -> BTreeMap<String, u8> {
    let mut ranks = BTreeMap::new();
    for node_id in allocations {
        let entry = ranks.entry(node_id.clone()).or_insert(0u8);
        *entry = entry.saturating_add(1);
    }
    ranks
}

fn is_leveling_profile_name(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("1-70") || lower.contains("1–70") || lower.contains("leveling")
}

fn is_auxiliary_profile_name(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("all paragon") || lower.contains("(skills)")
}

fn is_post_cap_step(trimmed: &str, alloc_len: usize, prior_reached_65: bool) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("70+")
        || lower.contains("season journey")
        || lower.contains("extra points")
        || (alloc_len > 70 && prior_reached_65)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepLevelHint {
    Range(u8, u8),
    SingleLevel(u8),
}

fn parse_step_level_hint(trimmed: &str) -> Option<StepLevelHint> {
    // 1. Look for explicit A-B or A–B range (ignoring arrow syntax `->`).
    let chars: Vec<char> = trimmed.chars().collect();
    let mut best_range: Option<(u8, u8, bool)> = None; // (min, max, in_parens)
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            let mut a: u32 = 0;
            while i < chars.len() && chars[i].is_ascii_digit() {
                a = a.saturating_mul(10) + (chars[i] as u32 - '0' as u32);
                i += 1;
            }
            let after_a = i;
            while i < chars.len() && chars[i] == ' ' {
                i += 1;
            }
            if i < chars.len() && (chars[i] == '-' || chars[i] == '–') {
                // Skip arrow `->`
                if chars[i] == '-' && i + 1 < chars.len() && chars[i + 1] == '>' {
                    continue;
                }
                i += 1;
                while i < chars.len() && chars[i] == ' ' {
                    i += 1;
                }
                if i < chars.len() && chars[i].is_ascii_digit() {
                    let mut b: u32 = 0;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        b = b.saturating_mul(10) + (chars[i] as u32 - '0' as u32);
                        i += 1;
                    }
                    if (1..=70).contains(&a) && (1..=70).contains(&b) && a <= b {
                        let in_parens = start > 0 && chars[start - 1] == '(';
                        if best_range.is_none_or(|(_, _, prev_p)| in_parens && !prev_p) {
                            best_range = Some((a as u8, b as u8, in_parens));
                        }
                    }
                } else {
                    i = after_a;
                }
            } else {
                i = after_a;
            }
        } else {
            i += 1;
        }
    }
    if let Some((a, b, _)) = best_range {
        return Some(StepLevelHint::Range(a, b));
    }

    // 2. Look for `Lvl N`, `Level N`, or `Lv N` (case-insensitive).
    let lower = trimmed.to_ascii_lowercase();
    for prefix in ["level ", "lvl ", "lv ", "lvl.", "lv."] {
        if let Some(pos) = lower.find(prefix) {
            let rest = lower[pos + prefix.len()..].trim_start();
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u32>()
                && (1..=70).contains(&n)
            {
                return Some(StepLevelHint::SingleLevel(n as u8));
            }
        }
    }
    None
}

fn clean_native_step_subtitle(trimmed: &str) -> String {
    let mut s = trimmed.trim();
    // Strip leading numeric index like "1. " or "2) "
    let bytes = s.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        idx += 1;
    }
    if idx > 0 && idx < bytes.len() && matches!(bytes[idx], b'.' | b')') {
        s = s[idx + 1..].trim_start();
    }
    // Strip trailing "(1-14)" range suffix if present to avoid repeating it after "Lv 1–14"
    if let Some(open) = s.rfind('(')
        && s.ends_with(')')
    {
        let inner = &s[open + 1..s.len() - 1];
        if parse_step_level_hint(inner).is_some() {
            s = s[..open].trim_end();
        }
    }
    s.to_string()
}

fn slugify_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_underscore = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_underscore = false;
        } else if !last_underscore && !out.is_empty() {
            out.push('_');
            last_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "profile".to_string()
    } else {
        out
    }
}

fn parse_maxroll_d4_planner_value(
    envelope: &Value,
    source_url: Option<&str>,
    catalog: &CompiledD4Catalog,
) -> Result<BuildPack, MaxrollError> {
    let env_obj = envelope
        .as_object()
        .ok_or_else(|| MaxrollError::InvalidJson("planner root must be a JSON object".into()))?;

    let raw_id = env_obj
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("maxroll_build");
    let raw_name = env_obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Maxroll Diablo 4 Build");

    // Handle BOTH double-encoded string `data` (API endpoint) AND inline object `data` (Remix SSR).
    let data_val: Value = match env_obj.get("data") {
        Some(Value::String(s)) => serde_json::from_str(s).map_err(|e| {
            MaxrollError::InvalidJson(format!("double-encoded data JSON invalid: {e}"))
        })?,
        Some(Value::Object(_)) => env_obj.get("data").cloned().unwrap(),
        _ => {
            return Err(MaxrollError::InvalidJson(
                "missing or invalid 'data' field in Maxroll planner".into(),
            ));
        }
    };

    let raw_profiles = data_val
        .get("profiles")
        .and_then(Value::as_array)
        .ok_or_else(|| MaxrollError::EmptyProfile("missing data.profiles array".into()))?;
    if raw_profiles.is_empty() {
        return Err(MaxrollError::EmptyProfile("data.profiles is empty".into()));
    }

    let season = parse_season(env_obj.get("season").or_else(|| data_val.get("season")));
    let class = env_obj
        .get("class")
        .and_then(Value::as_str)
        .and_then(ClassId::from_maxroll_name)
        .or_else(|| {
            raw_profiles
                .first()
                .and_then(|p| p.get("class"))
                .and_then(Value::as_u64)
                .and_then(|idx| u8::try_from(idx).ok())
                .and_then(ClassId::from_maxroll_index)
        })
        .ok_or_else(|| MaxrollError::InvalidJson("unrecognized Diablo IV class".into()))?;

    let items_dict = data_val
        .get("items")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let loot_filters = parse_loot_filters(data_val.get("lootFilters"));

    // Determine whether any profile carries items so zero-item duplicates/auxiliaries are skipped.
    let any_profile_has_items = raw_profiles.iter().any(|p| profile_item_count(p) > 0);

    struct ParsedRawProfile {
        original_index: usize,
        trimmed_name: String,
        item_count: usize,
        skill_bar: Vec<SkillBarEntry>,
        skill_steps: Vec<SkillTreeStep>,
        paragon_steps: Vec<ParagonStep>,
        class_mechanic: Option<ClassMechanic>,
        mercenary: Option<MercenaryPairing>,
        war_plan: Vec<WarPlanEntry>,
        target_items: BTreeMap<PaperDollSlotId, TargetItem>,
        elixirs: Vec<String>,
        notes: String,
    }

    let mut usable_profiles: Vec<ParsedRawProfile> = Vec::new();
    for (p_idx, prof_val) in raw_profiles.iter().enumerate() {
        let trimmed_name = prof_val
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let item_count = profile_item_count(prof_val);

        // Skip zero-item duplicate/auxiliary profiles (`"1-70 (Skills)"`, `"All Paragon Steps"`).
        if item_count == 0 && (any_profile_has_items || is_auxiliary_profile_name(&trimmed_name)) {
            continue;
        }

        let skill_steps = parse_skill_steps(prof_val);
        let paragon_steps = parse_paragon_steps(prof_val)?;
        if item_count == 0
            && skill_steps.iter().all(|s| s.allocations.is_empty())
            && paragon_steps.is_empty()
        {
            continue;
        }

        let target_items = parse_profile_items(prof_val, &items_dict, catalog);
        let skill_bar = parse_skill_bar(prof_val, class, catalog);
        let class_mechanic = parse_class_mechanic(prof_val, class);
        let mercenary = parse_mercenary(prof_val, catalog);
        let war_plan = parse_war_plans(prof_val, catalog);
        let elixirs = parse_elixirs(prof_val);
        let notes = parse_profile_notes(prof_val);

        usable_profiles.push(ParsedRawProfile {
            original_index: p_idx,
            trimmed_name: if trimmed_name.is_empty() {
                format!("Profile {}", p_idx + 1)
            } else {
                trimmed_name
            },
            item_count,
            skill_bar,
            skill_steps,
            paragon_steps,
            class_mechanic,
            mercenary,
            war_plan,
            target_items,
            elixirs,
            notes,
        });
    }

    if usable_profiles.is_empty() {
        return Err(MaxrollError::EmptyProfile(
            "no usable profiles remained after skipping zero-item auxiliaries".into(),
        ));
    }

    // Select strictly ONE primary Leveling profile strictly from candidates whose trimmed names
    // match `1-70` or `leveling` (highest items.len(), lowest original_index tie-break).
    let primary_leveling_pos = usable_profiles
        .iter()
        .enumerate()
        .filter(|(_, p)| is_leveling_profile_name(&p.trimmed_name))
        .max_by(|(_, a), (_, b)| {
            a.item_count
                .cmp(&b.item_count)
                .then_with(|| b.original_index.cmp(&a.original_index))
        })
        .map(|(idx, _)| idx);

    // Harvest Codex Aspect fallback from Starter profile items (when primary leveling has 0 aspects).
    let starter_pos = usable_profiles.iter().enumerate().find_map(|(idx, p)| {
        if Some(idx) != primary_leveling_pos && p.trimmed_name.eq_ignore_ascii_case("starter") {
            Some(idx)
        } else {
            None
        }
    });

    let mut leveling_profiles: Vec<ProgressionProfile> = Vec::new();
    let mut routed_post_cap_steps: Vec<SkillTreeStep> = Vec::new();
    let mut leveling_template_for_synth: Option<&ParsedRawProfile> = None;

    if let Some(lev_idx) = primary_leveling_pos {
        let lev = &usable_profiles[lev_idx];
        leveling_template_for_synth = Some(lev);

        let mut codex_aspects = extract_codex_aspects_from_items(&lev.target_items);
        if codex_aspects.is_empty()
            && let Some(s_idx) = starter_pos
        {
            codex_aspects = extract_codex_aspects_from_items(&usable_profiles[s_idx].target_items);
        }

        if lev.skill_steps.len() >= 2 {
            // Native multi-step leveling (`steps.len() >= 2`).
            let mut kept_steps: Vec<&SkillTreeStep> = Vec::new();
            let mut prior_reached_65 = false;
            for step in &lev.skill_steps {
                let len = step.allocations.len();
                if is_post_cap_step(&step.display_name, len, prior_reached_65) {
                    routed_post_cap_steps.push(step.clone());
                } else {
                    if len >= 65 {
                        prior_reached_65 = true;
                    }
                    kept_steps.push(step);
                }
            }

            if kept_steps.is_empty() {
                let fallback_allocs = lev
                    .skill_steps
                    .first()
                    .map(|s| s.allocations.as_slice())
                    .unwrap_or(&[]);
                for (stage_idx, sliced) in slice_flat_leveling_allocations(fallback_allocs)
                    .into_iter()
                    .enumerate()
                {
                    let (min_lv, max_lv, budget) = LEVELING_SLICE_BUDGETS[stage_idx];
                    leveling_profiles.push(ProgressionProfile {
                        id: format!("lv_{min_lv}_{max_lv}"),
                        display_name: format!("Lv {min_lv}–{max_lv}"),
                        phase: ProgressionPhase::Leveling {
                            min_level: min_lv,
                            max_level: max_lv,
                        },
                        skill_point_budget: budget,
                        skill_bar: lev.skill_bar.clone(),
                        skill_steps: vec![sliced],
                        paragon_steps: Vec::new(),
                        class_mechanic: lev.class_mechanic.clone(),
                        class_mechanic_unlock_level: DEFAULT_CLASS_MECHANIC_UNLOCK_LEVEL,
                        mercenary: lev.mercenary.clone(),
                        war_plan: Vec::new(),
                        codex_aspect_priorities: codex_aspects.clone(),
                        target_items: lev.target_items.clone(),
                        elixirs: lev.elixirs.clone(),
                        notes: lev.notes.clone(),
                    });
                }
            } else {
                let total_kept = kept_steps.len();
                let mut prev_max: u8 = 0;
                for (i, step) in kept_steps.into_iter().enumerate() {
                    let is_last = i + 1 == total_kept;
                    let alloc_len_u8 = u8::try_from(step.allocations.len().min(70)).unwrap_or(70);
                    let (min_lv, max_lv) = match parse_step_level_hint(&step.display_name) {
                        Some(StepLevelHint::Range(a, b)) => {
                            let min_v = a.clamp(1, 70);
                            let max_v = b.clamp(min_v, 70);
                            (min_v, max_v)
                        }
                        Some(StepLevelHint::SingleLevel(n)) => {
                            let min_v = if i == 0 {
                                1
                            } else {
                                prev_max.saturating_add(1).min(70)
                            };
                            let max_v = if is_last { 70 } else { n.clamp(min_v, 70) };
                            (min_v, max_v)
                        }
                        None => {
                            let min_v = if i == 0 {
                                1
                            } else {
                                prev_max.saturating_add(1).min(70)
                            };
                            let max_v = if is_last {
                                70
                            } else {
                                alloc_len_u8.clamp(min_v, 70)
                            };
                            (min_v, max_v)
                        }
                    };
                    prev_max = max_lv;

                    let subtitle = clean_native_step_subtitle(&step.display_name);
                    let display_name = if subtitle.is_empty() {
                        format!("Lv {min_lv}–{max_lv}")
                    } else {
                        format!("Lv {min_lv}–{max_lv} · {subtitle}")
                    };
                    let budget = alloc_len_u8.max(1);
                    leveling_profiles.push(ProgressionProfile {
                        id: format!("lv_{min_lv}_{max_lv}"),
                        display_name,
                        phase: ProgressionPhase::Leveling {
                            min_level: min_lv,
                            max_level: max_lv,
                        },
                        skill_point_budget: budget,
                        skill_bar: lev.skill_bar.clone(),
                        skill_steps: vec![step.clone()],
                        paragon_steps: Vec::new(),
                        class_mechanic: lev.class_mechanic.clone(),
                        class_mechanic_unlock_level: DEFAULT_CLASS_MECHANIC_UNLOCK_LEVEL,
                        mercenary: lev.mercenary.clone(),
                        war_plan: Vec::new(),
                        codex_aspect_priorities: codex_aspects.clone(),
                        target_items: lev.target_items.clone(),
                        elixirs: lev.elixirs.clone(),
                        notes: lev.notes.clone(),
                    });
                }
            }
        } else {
            // Flat single-step leveling (`steps.len() <= 1`): deterministic 5-bracket slicing.
            let flat_allocs: &[String] = lev
                .skill_steps
                .first()
                .map(|s| s.allocations.as_slice())
                .unwrap_or(&[]);
            for (stage_idx, sliced) in slice_flat_leveling_allocations(flat_allocs)
                .into_iter()
                .enumerate()
            {
                let (min_lv, max_lv, budget) = LEVELING_SLICE_BUDGETS[stage_idx];
                leveling_profiles.push(ProgressionProfile {
                    id: format!("lv_{min_lv}_{max_lv}"),
                    display_name: format!("Lv {min_lv}–{max_lv}"),
                    phase: ProgressionPhase::Leveling {
                        min_level: min_lv,
                        max_level: max_lv,
                    },
                    skill_point_budget: budget,
                    skill_bar: lev.skill_bar.clone(),
                    skill_steps: vec![sliced],
                    paragon_steps: Vec::new(),
                    class_mechanic: lev.class_mechanic.clone(),
                    class_mechanic_unlock_level: DEFAULT_CLASS_MECHANIC_UNLOCK_LEVEL,
                    mercenary: lev.mercenary.clone(),
                    war_plan: Vec::new(),
                    codex_aspect_priorities: codex_aspects.clone(),
                    target_items: lev.target_items.clone(),
                    elixirs: lev.elixirs.clone(),
                    notes: lev.notes.clone(),
                });
            }

            if flat_allocs.len() > 70 {
                let full_vec = flat_allocs.to_vec();
                routed_post_cap_steps.push(SkillTreeStep {
                    id: "post_cap_71_plus".to_string(),
                    display_name: format!("Level 70+ ({} pts)", full_vec.len()),
                    target_ranks: compute_target_ranks(&full_vec),
                    allocations: full_vec,
                });
            }
        }
    }

    // Build Endgame profiles from all non-leveling usable profiles (skipping any duplicate leveling candidate).
    let mut endgame_profiles: Vec<ProgressionProfile> = Vec::new();
    for (idx, prof) in usable_profiles.iter().enumerate() {
        if Some(idx) == primary_leveling_pos || is_leveling_profile_name(&prof.trimmed_name) {
            continue;
        }
        let is_starter = prof.trimmed_name.eq_ignore_ascii_case("starter");
        let display_name = if is_starter {
            "Endgame · Starter (Lv 70)".to_string()
        } else if prof
            .trimmed_name
            .to_ascii_lowercase()
            .starts_with("endgame ·")
        {
            prof.trimmed_name.clone()
        } else {
            format!("Endgame · {}", prof.trimmed_name)
        };
        let id = if is_starter {
            "endgame_starter".to_string()
        } else {
            format!("endgame_{}", slugify_id(&prof.trimmed_name))
        };

        let target_paragon = prof
            .paragon_steps
            .last()
            .map_or(0, ParagonStep::planned_point_count);

        let skill_steps = prof.skill_steps.clone();
        let max_skill_pts = skill_steps
            .iter()
            .map(|s| s.allocations.len())
            .max()
            .unwrap_or(0);
        let skill_point_budget = u8::try_from(max_skill_pts.min(255)).unwrap_or(83).max(70);

        endgame_profiles.push(ProgressionProfile {
            id,
            display_name,
            phase: ProgressionPhase::Endgame { target_paragon },
            skill_point_budget,
            skill_bar: prof.skill_bar.clone(),
            skill_steps,
            paragon_steps: prof.paragon_steps.clone(),
            class_mechanic: prof.class_mechanic.clone(),
            class_mechanic_unlock_level: DEFAULT_CLASS_MECHANIC_UNLOCK_LEVEL,
            mercenary: prof.mercenary.clone(),
            war_plan: prof.war_plan.clone(),
            codex_aspect_priorities: extract_codex_aspects_from_items(&prof.target_items),
            target_items: prof.target_items.clone(),
            elixirs: prof.elixirs.clone(),
            notes: prof.notes.clone(),
        });
    }

    // Route post-cap (>70) leveling steps onto the exact `endgame_starter` profile if present,
    // else the first Endgame Starter variant (e.g. "Starter (Torment 1)", `SP11`), or synthesize
    // `Endgame · Starter (Lv 70)` if no Endgame Starter profile exists.
    if !routed_post_cap_steps.is_empty() {
        let target_idx = endgame_profiles
            .iter()
            .position(|p| p.id == "endgame_starter")
            .or_else(|| endgame_profiles.iter().position(is_starter_endgame_profile));

        if let Some(idx) = target_idx {
            let starter_prof = &mut endgame_profiles[idx];
            for post_step in &routed_post_cap_steps {
                let already_identical = starter_prof
                    .skill_steps
                    .iter()
                    .any(|s| s.allocations == post_step.allocations);
                if !already_identical {
                    starter_prof.skill_steps.push(post_step.clone());
                }
            }
            let max_skill_pts = starter_prof
                .skill_steps
                .iter()
                .map(|s| s.allocations.len())
                .max()
                .unwrap_or(0);
            starter_prof.skill_point_budget =
                u8::try_from(max_skill_pts.min(255)).unwrap_or(83).max(70);
        } else if let Some(lev) = leveling_template_for_synth {
            let max_skill_pts = routed_post_cap_steps
                .iter()
                .map(|s| s.allocations.len())
                .max()
                .unwrap_or(70);
            let synth = ProgressionProfile {
                id: "endgame_starter".to_string(),
                display_name: "Endgame · Starter (Lv 70)".to_string(),
                phase: ProgressionPhase::Endgame { target_paragon: 0 },
                skill_point_budget: u8::try_from(max_skill_pts.min(255)).unwrap_or(83),
                skill_bar: lev.skill_bar.clone(),
                skill_steps: routed_post_cap_steps,
                paragon_steps: Vec::new(),
                class_mechanic: lev.class_mechanic.clone(),
                class_mechanic_unlock_level: DEFAULT_CLASS_MECHANIC_UNLOCK_LEVEL,
                mercenary: lev.mercenary.clone(),
                war_plan: lev.war_plan.clone(),
                codex_aspect_priorities: extract_codex_aspects_from_items(&lev.target_items),
                target_items: lev.target_items.clone(),
                elixirs: lev.elixirs.clone(),
                notes: lev.notes.clone(),
            };
            endgame_profiles.insert(0, synth);
        }
    }

    let is_endgame_only = leveling_profiles.is_empty();
    let mut profiles = leveling_profiles;
    profiles.extend(endgame_profiles);
    deduplicate_profile_ids(&mut profiles);

    if profiles.is_empty() {
        return Err(MaxrollError::EmptyProfile(
            "no progression profiles produced".into(),
        ));
    }

    Ok(BuildPack {
        id: format!("maxroll_{}", slugify_id(raw_id)),
        name: raw_name.to_string(),
        class,
        season,
        source_url: source_url.map(str::to_string),
        companion_source_url: None,
        is_endgame_only,
        user_modified: false,
        profiles,
        loot_filters,
    })
}

fn is_starter_endgame_profile(profile: &ProgressionProfile) -> bool {
    !profile.phase.is_leveling()
        && (profile.id == "endgame_starter"
            || profile
                .display_name
                .to_ascii_lowercase()
                .contains("starter"))
}

fn deduplicate_profile_ids(profiles: &mut [ProgressionProfile]) {
    let mut used: HashSet<String> = HashSet::new();
    for prof in profiles {
        let base_id = if prof.id.trim().is_empty() {
            slugify_id(&prof.display_name)
        } else {
            prof.id.clone()
        };
        if used.insert(base_id.clone()) {
            prof.id = base_id;
            continue;
        }
        let mut suffix = 2usize;
        loop {
            let candidate = format!("{base_id}_{suffix}");
            if used.insert(candidate.clone()) {
                prof.id = candidate;
                break;
            }
            suffix += 1;
        }
    }
}

/// Pure companion-guide merger uniting two [`BuildPack`] values of the same [`ClassId`]
/// into one continuous `Lv 1 -> Endgame` [`BuildPack`] (`ADR-0007`).
///
/// Replaces the Leveling pack's duplicate `Starter` profile wholesale with the companion
/// Endgame `Starter` profile, rewrites colliding profile IDs, deduplicates Loot Filters,
/// and clears `is_endgame_only`.
pub fn merge_companion_build_pack(
    base: &BuildPack,
    companion: &BuildPack,
) -> Result<BuildPack, MaxrollError> {
    if base.class != companion.class {
        return Err(MaxrollError::ClassMismatch {
            base: base.class,
            companion: companion.class,
        });
    }

    let base_leveling: Vec<ProgressionProfile> = base
        .profiles
        .iter()
        .filter(|p| p.phase.is_leveling())
        .cloned()
        .collect();
    let base_endgame: Vec<ProgressionProfile> = base
        .profiles
        .iter()
        .filter(|p| !p.phase.is_leveling())
        .cloned()
        .collect();
    let comp_leveling: Vec<ProgressionProfile> = companion
        .profiles
        .iter()
        .filter(|p| p.phase.is_leveling())
        .cloned()
        .collect();
    let comp_endgame: Vec<ProgressionProfile> = companion
        .profiles
        .iter()
        .filter(|p| !p.phase.is_leveling())
        .cloned()
        .collect();

    let mut merged_leveling = if !base_leveling.is_empty() {
        base_leveling
    } else {
        comp_leveling
    };

    let base_is_leveling_primary = base.profiles.iter().any(|p| p.phase.is_leveling());
    let comp_is_endgame_source = !comp_endgame.is_empty();

    let merged_endgame: Vec<ProgressionProfile> =
        if base_is_leveling_primary && comp_is_endgame_source {
            // Companion provides Endgame milestones: companion Starter replaces base's duplicate Starter wholesale.
            let comp_has_starter = comp_endgame.iter().any(is_starter_endgame_profile);
            let mut out = comp_endgame;
            for prof in base_endgame {
                if comp_has_starter && is_starter_endgame_profile(&prof) {
                    continue;
                }
                if !out.iter().any(|existing| {
                    existing
                        .display_name
                        .eq_ignore_ascii_case(&prof.display_name)
                }) {
                    out.push(prof);
                }
            }
            out
        } else if !base_is_leveling_primary && !base_endgame.is_empty() {
            // Base is Endgame-only and companion attaches Leveling: keep base's Endgame Starter wholesale.
            let base_has_starter = base_endgame.iter().any(is_starter_endgame_profile);
            let mut out = base_endgame;
            for prof in comp_endgame {
                if base_has_starter && is_starter_endgame_profile(&prof) {
                    continue;
                }
                if !out.iter().any(|existing| {
                    existing
                        .display_name
                        .eq_ignore_ascii_case(&prof.display_name)
                }) {
                    out.push(prof);
                }
            }
            out
        } else {
            let comp_has_starter = comp_endgame.iter().any(is_starter_endgame_profile);
            let mut out = Vec::new();
            for prof in base_endgame {
                if comp_has_starter && is_starter_endgame_profile(&prof) {
                    continue;
                }
                out.push(prof);
            }
            out.extend(comp_endgame);
            out
        };

    // Backfill Codex Aspects onto leveling stages if empty and merged Endgame Starter provides aspects.
    if let Some(starter) = merged_endgame
        .iter()
        .find(|p| is_starter_endgame_profile(p))
    {
        let fallback_aspects = if !starter.codex_aspect_priorities.is_empty() {
            starter.codex_aspect_priorities.clone()
        } else {
            extract_codex_aspects_from_items(&starter.target_items)
        };
        if !fallback_aspects.is_empty() {
            for stage in &mut merged_leveling {
                if stage.codex_aspect_priorities.is_empty() {
                    stage.codex_aspect_priorities = fallback_aspects.clone();
                }
            }
        }
    }

    let mut profiles = merged_leveling;
    profiles.extend(merged_endgame);
    if profiles.is_empty() {
        return Err(MaxrollError::EmptyProfile(
            "merged BuildPack contains zero profiles".into(),
        ));
    }
    deduplicate_profile_ids(&mut profiles);

    let is_endgame_only = !profiles.iter().any(|p| p.phase.is_leveling());
    let loot_filters = deduplicate_loot_filters(&base.loot_filters, &companion.loot_filters);

    Ok(BuildPack {
        id: base.id.clone(),
        name: base.name.clone(),
        class: base.class,
        season: base.season.max(companion.season),
        source_url: base.source_url.clone(),
        companion_source_url: companion
            .source_url
            .clone()
            .or_else(|| base.companion_source_url.clone()),
        is_endgame_only,
        user_modified: base.user_modified,
        profiles,
        loot_filters,
    })
}

fn deduplicate_loot_filters(
    first: &[LootFilterPreset],
    second: &[LootFilterPreset],
) -> Vec<LootFilterPreset> {
    let mut out: Vec<LootFilterPreset> = Vec::new();
    let mut seen_codes: HashSet<String> = HashSet::new();
    let mut maxroll_name_to_idx: BTreeMap<String, usize> = BTreeMap::new();

    for (from_second, preset) in first
        .iter()
        .map(|p| (false, p))
        .chain(second.iter().map(|p| (true, p)))
    {
        let norm_code = preset.code.trim();
        if norm_code.is_empty() {
            continue;
        }
        let norm_name = preset.name.trim().to_ascii_lowercase();
        if preset.source == LootFilterSource::Maxroll
            && let Some(&existing_idx) = maxroll_name_to_idx.get(&norm_name)
        {
            if from_second && out[existing_idx].code.trim() != norm_code {
                // Companion Endgame Maxroll filter supersedes earlier same-named filter.
                seen_codes.remove(out[existing_idx].code.trim());
                seen_codes.insert(norm_code.to_string());
                out[existing_idx].code = norm_code.to_string();
            }
            continue;
        }
        if !seen_codes.insert(norm_code.to_string()) {
            continue;
        }
        let mut cloned = preset.clone();
        cloned.code = norm_code.to_string();
        if cloned.id.trim().is_empty() {
            cloned.id = format!("maxroll_{}", slugify_id(&cloned.name));
        }
        let idx = out.len();
        if cloned.source == LootFilterSource::Maxroll {
            maxroll_name_to_idx.insert(norm_name, idx);
        }
        out.push(cloned);
    }

    // Ensure unique preset IDs.
    let mut seen_ids: HashSet<String> = HashSet::new();
    for preset in &mut out {
        let base_id = preset.id.clone();
        if seen_ids.insert(base_id.clone()) {
            continue;
        }
        let mut suffix = 2usize;
        loop {
            let candidate = format!("{base_id}_{suffix}");
            if seen_ids.insert(candidate.clone()) {
                preset.id = candidate;
                break;
            }
            suffix += 1;
        }
    }

    out
}

fn parse_season(val: Option<&Value>) -> u16 {
    match val {
        Some(Value::Number(n)) => n.as_u64().and_then(|v| u16::try_from(v).ok()).unwrap_or(16),
        Some(Value::String(s)) => s.trim().parse::<u16>().unwrap_or(16),
        _ => 16,
    }
}

fn profile_item_count(prof_val: &Value) -> usize {
    prof_val
        .get("items")
        .and_then(Value::as_object)
        .map_or(0, Map::len)
}

fn parse_skill_steps(prof_val: &Value) -> Vec<SkillTreeStep> {
    let Some(steps) = prof_val
        .pointer("/skillTree/steps")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    steps
        .iter()
        .enumerate()
        .map(|(idx, step)| {
            let display_name = step
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let display_name = if display_name.is_empty() {
                format!("Step {}", idx + 1)
            } else {
                display_name
            };
            let allocations: Vec<String> = step
                .get("data")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| match v {
                            Value::Number(n) => Some(n.to_string()),
                            Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let target_ranks = compute_target_ranks(&allocations);
            SkillTreeStep {
                id: format!("skill_step_{}", idx + 1),
                display_name,
                allocations,
                target_ranks,
            }
        })
        .collect()
}

fn parse_paragon_steps(prof_val: &Value) -> Result<Vec<ParagonStep>, MaxrollError> {
    let Some(steps) = prof_val.pointer("/paragon/steps").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(steps.len());
    for (idx, step_val) in steps.iter().enumerate() {
        let display_name = step_val
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let display_name = if display_name.is_empty() {
            format!("Step {}", idx + 1)
        } else {
            display_name
        };

        let raw_boards: &[Value] = match step_val.get("data") {
            Some(Value::Object(obj)) => obj
                .get("boards")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]),
            Some(Value::Array(arr)) => arr.as_slice(),
            _ => step_val
                .get("boards")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]),
        };

        let mut boards = Vec::with_capacity(raw_boards.len());
        for b_val in raw_boards {
            let board_id = b_val
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if board_id.is_empty() {
                continue;
            }
            let raw_rot = match b_val.get("rotation") {
                None | Some(Value::Null) => 0i64,
                Some(Value::Number(n)) => {
                    n.as_i64()
                        .ok_or_else(|| MaxrollError::InvalidParagonRotation {
                            board_id: board_id.clone(),
                            raw: -1,
                        })?
                }
                Some(_) => {
                    return Err(MaxrollError::InvalidParagonRotation { board_id, raw: -1 });
                }
            };
            if !(0..=3).contains(&raw_rot) {
                return Err(MaxrollError::InvalidParagonRotation {
                    board_id,
                    raw: raw_rot,
                });
            }
            let rotation_deg = (raw_rot as u16) * 90;

            let world_x = b_val
                .pointer("/position/x")
                .and_then(Value::as_i64)
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(0);
            let world_y = b_val
                .pointer("/position/y")
                .and_then(Value::as_i64)
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(0);

            let glyph_id = b_val
                .get("glyph")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let glyph_level = b_val.get("glyphLevel").and_then(Value::as_u64).unwrap_or(1);
            let glyph_radius = if glyph_level >= 46 {
                5
            } else if glyph_level >= 15 {
                4
            } else {
                3
            };

            let mut unrotated_cells = BTreeSet::new();
            if let Some(nodes_obj) = b_val.get("nodes").and_then(Value::as_object) {
                for (raw_key, val) in nodes_obj {
                    if val.as_u64() == Some(0) || val.as_bool() == Some(false) {
                        continue;
                    }
                    let idx_u16 =
                        raw_key
                            .parse::<u16>()
                            .map_err(|_| MaxrollError::InvalidParagonCell {
                                board_id: board_id.clone(),
                                raw_key: raw_key.clone(),
                            })?;
                    if idx_u16 >= PARAGON_BOARD_CELL_COUNT {
                        return Err(MaxrollError::InvalidParagonCell {
                            board_id: board_id.clone(),
                            raw_key: raw_key.clone(),
                        });
                    }
                    let row = (idx_u16 / PARAGON_BOARD_WIDTH) as u8;
                    let col = (idx_u16 % PARAGON_BOARD_WIDTH) as u8;
                    unrotated_cells.insert((row, col));
                }
            }

            boards.push(ParagonBoardPlacement {
                board_id,
                rotation_deg,
                world_x,
                world_y,
                glyph_id,
                glyph_radius,
                unrotated_cells,
            });
        }

        out.push(ParagonStep {
            id: format!("paragon_step_{}", idx + 1),
            display_name,
            boards,
        });
    }
    Ok(out)
}

fn map_maxroll_slot_id(raw_slot: &str) -> Option<PaperDollSlotId> {
    match raw_slot.trim() {
        "4" => Some(PaperDollSlotId::Gear(GearSlotId::Helm)),
        "5" => Some(PaperDollSlotId::Gear(GearSlotId::Chest)),
        "6" => Some(PaperDollSlotId::Gear(GearSlotId::OffHand)),
        "7" => Some(PaperDollSlotId::Gear(GearSlotId::MainHand)),
        "8" => Some(PaperDollSlotId::Gear(GearSlotId::TwoHandBludgeoning)),
        "9" => Some(PaperDollSlotId::Gear(GearSlotId::TwoHandSlashing)),
        "10" => Some(PaperDollSlotId::Gear(GearSlotId::Ranged)),
        "11" => Some(PaperDollSlotId::Gear(GearSlotId::DualWieldMain)),
        "12" => Some(PaperDollSlotId::Gear(GearSlotId::DualWieldOff)),
        "13" => Some(PaperDollSlotId::Gear(GearSlotId::Gloves)),
        "14" => Some(PaperDollSlotId::Gear(GearSlotId::Pants)),
        "15" => Some(PaperDollSlotId::Gear(GearSlotId::Boots)),
        "16" => Some(PaperDollSlotId::Gear(GearSlotId::Ring1)),
        "17" => Some(PaperDollSlotId::Gear(GearSlotId::Ring2)),
        "18" => Some(PaperDollSlotId::Gear(GearSlotId::Amulet)),
        "20" => Some(PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal)),
        "21" => Some(PaperDollSlotId::Talisman(TalismanSlotId::Charm1)),
        "22" => Some(PaperDollSlotId::Talisman(TalismanSlotId::Charm2)),
        "23" => Some(PaperDollSlotId::Talisman(TalismanSlotId::Charm3)),
        "24" => Some(PaperDollSlotId::Talisman(TalismanSlotId::Charm4)),
        "25" => Some(PaperDollSlotId::Talisman(TalismanSlotId::Charm5)),
        "26" => Some(PaperDollSlotId::Talisman(TalismanSlotId::Charm6)),
        _ => None,
    }
}

fn parse_profile_items(
    prof_val: &Value,
    items_dict: &Map<String, Value>,
    catalog: &CompiledD4Catalog,
) -> BTreeMap<PaperDollSlotId, TargetItem> {
    let mut result = BTreeMap::new();
    let Some(slot_map) = prof_val.get("items").and_then(Value::as_object) else {
        return result;
    };

    for (raw_slot, ref_val) in slot_map {
        let Some(slot_id) = map_maxroll_slot_id(raw_slot) else {
            continue;
        };
        let item_ref_key = match ref_val {
            Value::Number(n) => n.to_string(),
            Value::String(s) => s.clone(),
            _ => continue,
        };
        let Some(item_obj) = items_dict.get(&item_ref_key).and_then(Value::as_object) else {
            continue;
        };
        let item_id = item_obj
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if item_id.is_empty() {
            continue;
        }

        let cat_item = catalog.resolve_item(&item_id);
        let base_type = cat_item
            .map(|ci| ci.item_type.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_default();

        let explicits = parse_affix_list(item_obj.get("explicits"), catalog);
        let tempered = parse_affix_list(item_obj.get("tempered"), catalog);
        let aspect = parse_first_aspect(item_obj.get("aspects"), catalog);
        let horadric_affix = parse_horadric_affix(item_obj.get("horadric"), catalog);

        let sockets = item_obj
            .get("sockets")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|sid| catalog.classify_socket(sid))
                    .collect()
            })
            .unwrap_or_default();

        let is_mythic = item_obj
            .get("mythic")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || item_id.contains("Mythic");

        let rarity = if is_mythic {
            ItemRarity::Mythic
        } else if cat_item.is_some_and(|ci| ci.magic_type == 3)
            || item_id.contains("_Unique_")
            || item_id.contains("Unique")
        {
            ItemRarity::Unique
        } else if item_id.contains("Legendary") || aspect.is_some() {
            ItemRarity::Legendary
        } else if item_id.contains("Rare") {
            ItemRarity::Rare
        } else if item_id.contains("Magic") {
            ItemRarity::Magic
        } else if cat_item.is_some_and(|ci| ci.magic_type == 2) {
            ItemRarity::Legendary
        } else {
            ItemRarity::Rare
        };

        let display_name = match rarity {
            ItemRarity::Mythic | ItemRarity::Unique => cat_item
                .map(|ci| ci.name.clone())
                .filter(|n| !n.is_empty())
                .or_else(|| {
                    item_obj
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| item_id.clone()),
            _ => cat_item
                .map(|ci| ci.name.clone())
                .filter(|n| !n.is_empty() && n != &item_id)
                .or_else(|| {
                    item_obj
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| item_id.clone()),
        };

        let item_power = item_obj
            .get("power")
            .and_then(Value::as_u64)
            .and_then(|v| u16::try_from(v).ok())
            .unwrap_or(0);
        let target_masterwork = item_obj
            .get("upgrade")
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v.min(25)).ok())
            .unwrap_or(0);

        let talisman_set_id = derive_talisman_set_id(&item_id, catalog);

        result.insert(
            slot_id,
            TargetItem {
                slot: slot_id,
                item_id,
                display_name,
                base_type,
                rarity,
                item_power,
                target_masterwork,
                explicits,
                tempered,
                aspect,
                horadric_affix,
                sockets,
                talisman_set_id,
            },
        );
    }

    result
}

fn derive_talisman_set_id(item_id: &str, catalog: &CompiledD4Catalog) -> Option<String> {
    let rest = item_id.strip_prefix("Talisman_Charm_Set_")?;
    let (prefix, _piece) = rest.rsplit_once('_')?;
    let direct = format!("Talisman_{prefix}");
    if catalog.resolve_item_set(&direct).is_some() {
        return Some(direct);
    }
    let stripped_pretorment = prefix.replace("Small_PreTorment_", "Small_");
    let candidate = format!("Talisman_{stripped_pretorment}");
    if catalog.resolve_item_set(&candidate).is_some() {
        return Some(candidate);
    }
    None
}

fn parse_single_affix(val: &Value, catalog: &CompiledD4Catalog) -> Option<TargetAffix> {
    let obj = val.as_object()?;
    let nid = obj
        .get("nid")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())?;
    let values: Vec<f64> = obj
        .get("values")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    let is_greater_affix = obj.get("greater").and_then(Value::as_bool).unwrap_or(false);
    let masterwork_crits = obj
        .get("upgrade")
        .and_then(Value::as_u64)
        .and_then(|v| u8::try_from(v.min(255)).ok())
        .unwrap_or(0);
    let resolved = catalog.resolve_affix(nid, &values);
    Some(TargetAffix {
        nid: Some(nid),
        display_text: resolved.label,
        values,
        is_greater_affix,
        masterwork_crits,
    })
}

fn parse_affix_list(val: Option<&Value>, catalog: &CompiledD4Catalog) -> Vec<TargetAffix> {
    val.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| parse_single_affix(v, catalog))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_horadric_affix(val: Option<&Value>, catalog: &CompiledD4Catalog) -> Option<TargetAffix> {
    match val? {
        Value::Object(_) => parse_single_affix(val?, catalog),
        Value::Array(arr) => arr.first().and_then(|v| parse_single_affix(v, catalog)),
        _ => None,
    }
}

fn parse_first_aspect(val: Option<&Value>, catalog: &CompiledD4Catalog) -> Option<TargetAspect> {
    let arr = val?.as_array()?;
    let first = arr.first()?.as_object()?;
    let nid = first
        .get("nid")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())?;

    if let Some(resolved) = catalog.resolve_aspect(nid) {
        return Some(TargetAspect {
            nid: Some(nid),
            aspect_key: resolved.key,
            display_name: resolved.display_name,
            description: resolved.desc.unwrap_or_default(),
        });
    }

    let values: Vec<f64> = first
        .get("values")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    let fallback = catalog.resolve_affix(nid, &values);
    Some(TargetAspect {
        nid: Some(nid),
        aspect_key: fallback.key.unwrap_or_else(|| format!("aspect_{nid}")),
        display_name: fallback.label,
        description: String::new(),
    })
}

fn extract_codex_aspects_from_items(
    items: &BTreeMap<PaperDollSlotId, TargetItem>,
) -> Vec<CodexAspectPriority> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for (slot_id, item) in items {
        let Some(aspect) = &item.aspect else {
            continue;
        };
        let key_norm = aspect.display_name.to_ascii_lowercase();
        if key_norm.is_empty() || !seen.insert(key_norm) {
            continue;
        }
        let slot_hint = match slot_id {
            PaperDollSlotId::Gear(g) => Some(*g),
            PaperDollSlotId::Talisman(_) => None,
        };
        let rank = u8::try_from(out.len() + 1).unwrap_or(u8::MAX);
        out.push(CodexAspectPriority {
            aspect_id: aspect.aspect_key.clone(),
            display_name: aspect.display_name.clone(),
            slot_hint,
            dungeon_source: None,
            effect_summary: aspect.description.clone(),
            priority_rank: rank,
        });
    }
    out
}

fn apply_prose_codex_fallback(pack: &mut BuildPack, raw_html: &str, catalog: &CompiledD4Catalog) {
    let needs_fallback = pack
        .profiles
        .iter()
        .any(|p| p.phase.is_leveling() && p.codex_aspect_priorities.is_empty());
    if !needs_fallback {
        return;
    }

    let harvested = harvest_prose_codex_aspects(raw_html, catalog);
    if harvested.is_empty() {
        return;
    }
    for prof in &mut pack.profiles {
        if prof.phase.is_leveling() && prof.codex_aspect_priorities.is_empty() {
            prof.codex_aspect_priorities = harvested.clone();
        }
    }
}

fn harvest_prose_codex_aspects(
    raw_html: &str,
    catalog: &CompiledD4Catalog,
) -> Vec<CodexAspectPriority> {
    let lower_html = raw_html.to_ascii_lowercase();
    let mut hits: Vec<(usize, u32, String, String, String)> = Vec::new();
    let mut seen_names: HashSet<String> = HashSet::new();

    for &nid in catalog.affixes_by_nid.keys() {
        let Some(aspect) = catalog.resolve_aspect(nid) else {
            continue;
        };
        let name = aspect.display_name.trim();
        if name.len() < 10 {
            continue;
        }
        let lower_name = name.to_ascii_lowercase();
        if seen_names.contains(&lower_name) {
            continue;
        }
        if let Some(pos) = lower_html.find(&lower_name) {
            seen_names.insert(lower_name);
            hits.push((
                pos,
                nid,
                aspect.key,
                name.to_string(),
                aspect.desc.unwrap_or_default(),
            ));
        }
    }

    hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    hits.into_iter()
        .enumerate()
        .map(|(i, (_, _, key, display_name, desc))| CodexAspectPriority {
            aspect_id: key,
            display_name,
            slot_hint: None,
            dungeon_source: None,
            effect_summary: desc,
            priority_rank: u8::try_from(i + 1).unwrap_or(u8::MAX),
        })
        .collect()
}

fn parse_skill_bar(
    prof_val: &Value,
    class: ClassId,
    catalog: &CompiledD4Catalog,
) -> Vec<SkillBarEntry> {
    let Some(arr) = prof_val.get("skillBar").and_then(Value::as_array) else {
        return Vec::new();
    };
    let tree = catalog.class_skill_tree(class);
    arr.iter()
        .enumerate()
        .filter_map(|(idx, v)| {
            let skill_id = v.as_str()?.trim();
            if skill_id.is_empty() {
                return None;
            }
            let display_name = tree
                .and_then(|t| {
                    t.nodes
                        .iter()
                        .find(|n| n.power_id.as_deref() == Some(skill_id))
                        .map(|n| n.name.clone())
                })
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| humanize_identifier(skill_id));
            Some(SkillBarEntry {
                slot_index: u8::try_from(idx).unwrap_or(u8::MAX),
                skill_id: skill_id.to_string(),
                display_name,
            })
        })
        .collect()
}

fn humanize_identifier(raw: &str) -> String {
    let stripped = raw.split('_').next_back().unwrap_or(raw);
    let mut out = String::new();
    for (i, ch) in stripped.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
    }
    if out.is_empty() { raw.to_string() } else { out }
}

fn parse_class_mechanic(prof_val: &Value, class: ClassId) -> Option<ClassMechanic> {
    match class {
        ClassId::Sorcerer => {
            let slots: Vec<String> = prof_val
                .get("enchants")
                .and_then(Value::as_array)?
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            (!slots.is_empty()).then_some(ClassMechanic::SorcererEnchantments { slots })
        }
        ClassId::Druid => {
            let raw_boons = prof_val.get("spiritBoons").and_then(Value::as_array)?;
            let mut boons: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for entry in raw_boons {
                let Some(s) = entry.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                    continue;
                };
                let spirit = if s.contains("Deer") {
                    "Deer"
                } else if s.contains("Eagle") {
                    "Eagle"
                } else if s.contains("Wolf") {
                    "Wolf"
                } else if s.contains("Snake") {
                    "Snake"
                } else {
                    "Spirit"
                };
                boons
                    .entry(spirit.to_string())
                    .or_default()
                    .push(s.to_string());
            }
            if boons.is_empty() {
                return None;
            }
            let bonded_spirit = boons
                .iter()
                .find(|(_, list)| list.len() >= 2)
                .map(|(k, _)| k.clone());
            Some(ClassMechanic::DruidSpiritBoons {
                boons,
                bonded_spirit,
            })
        }
        ClassId::Barbarian => {
            let technique = prof_val
                .get("technique")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let mut weapon_assignments = BTreeMap::new();
            if let Some(obj) = prof_val.get("arsenal").and_then(Value::as_object) {
                for (k, v) in obj {
                    if let Some(val) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        weapon_assignments.insert(k.clone(), val.to_string());
                    }
                }
            }
            if technique.is_none() && weapon_assignments.is_empty() {
                None
            } else {
                Some(ClassMechanic::BarbarianArsenal {
                    technique,
                    weapon_assignments,
                })
            }
        }
        ClassId::Rogue => {
            let specialization = prof_val
                .get("specialization")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())?
                .to_string();
            Some(ClassMechanic::RogueSpecialization { specialization })
        }
        ClassId::Necromancer => {
            let upgrades: Vec<String> = prof_val
                .get("minionUpgrades")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let mut minion_spec = BTreeMap::new();
            if let Some(arr) = prof_val.get("minionSpec").and_then(Value::as_array) {
                let labels = ["Warriors", "Mages", "Golem"];
                for (i, v) in arr.iter().enumerate() {
                    let key = labels
                        .get(i)
                        .copied()
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("Slot {i}"));
                    let val_str = match v {
                        Value::Number(n) => n.to_string(),
                        Value::String(s) => s.clone(),
                        _ => continue,
                    };
                    minion_spec.insert(key, val_str);
                }
            }
            if upgrades.is_empty() && minion_spec.is_empty() {
                None
            } else {
                Some(ClassMechanic::NecromancerBookOfTheDead {
                    minion_spec,
                    upgrades,
                })
            }
        }
        ClassId::Spiritborn => {
            let spirits: Vec<String> = prof_val
                .get("animalSpirits")
                .and_then(Value::as_array)?
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            let primary_spirit = spirits.first()?.clone();
            let secondary_spirit = spirits.get(1).cloned();
            Some(ClassMechanic::SpiritbornSpiritHall {
                primary_spirit,
                secondary_spirit,
            })
        }
        ClassId::Paladin => {
            let oath = prof_val
                .get("oath")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())?
                .to_string();
            Some(ClassMechanic::PaladinOath { oath })
        }
        ClassId::Warlock => {
            let shard = prof_val
                .get("warlockShard")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let fragment = prof_val
                .get("warlockFragment")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if shard.is_none() && fragment.is_none() {
                None
            } else {
                Some(ClassMechanic::WarlockShardFragment { shard, fragment })
            }
        }
    }
}

fn parse_mercenary(prof_val: &Value, catalog: &CompiledD4Catalog) -> Option<MercenaryPairing> {
    let merc = prof_val.get("mercenary")?.as_object()?;
    let primary_id = merc
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();
    let primary_display_name = catalog
        .mercenaries
        .get(&primary_id)
        .map(|m| m.name.clone())
        .unwrap_or_else(|| humanize_identifier(&primary_id));

    let selected_nodes: Vec<String> = merc
        .get("tree")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| match v {
                    Value::Number(n) => Some(n.to_string()),
                    Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();

    let reinforcement_id = merc
        .get("support")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let reinforcement_display_name = reinforcement_id.as_deref().map(|rid| {
        catalog
            .mercenaries
            .get(rid)
            .map(|m| m.name.clone())
            .unwrap_or_else(|| humanize_identifier(rid))
    });

    let support_skills: Vec<String> = merc
        .get("supportSkills")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    Some(MercenaryPairing {
        primary_mercenary_id: primary_id,
        primary_display_name,
        selected_nodes,
        reinforcement_mercenary_id: reinforcement_id,
        reinforcement_display_name,
        reinforcement_skill: support_skills.first().cloned(),
        trigger_skill: support_skills.get(1).cloned(),
    })
}

fn parse_war_plans(prof_val: &Value, catalog: &CompiledD4Catalog) -> Vec<WarPlanEntry> {
    let Some(arr) = prof_val.get("warPlans").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .enumerate()
        .filter_map(|(idx, entry)| {
            let nodes: Vec<String> = entry
                .as_array()?
                .iter()
                .filter_map(|v| match v {
                    Value::Number(n) => Some(n.to_string()),
                    Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                    _ => None,
                })
                .collect();
            if nodes.is_empty() {
                return None;
            }
            let (plan_id, display_name) = catalog
                .war_plans
                .get(idx)
                .map(|wp| (wp.id.clone(), wp.name.clone()))
                .unwrap_or_else(|| (format!("war_plan_{idx}"), format!("War Plan {}", idx + 1)));
            Some(WarPlanEntry {
                plan_id,
                display_name,
                selected_nodes: nodes,
            })
        })
        .collect()
}

fn parse_elixirs(prof_val: &Value) -> Vec<String> {
    prof_val
        .get("elixirs")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn parse_profile_notes(prof_val: &Value) -> String {
    if let Some(notes) = prof_val.get("widgetNotes").and_then(Value::as_object) {
        let mut parts = Vec::new();
        for v in notes.values() {
            if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                parts.push(sanitize_d4_display_text(s));
            }
        }
        return parts.join("\n");
    }
    String::new()
}

fn parse_loot_filters(val: Option<&Value>) -> Vec<LootFilterPreset> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (idx, item) in arr.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let code = obj
            .get("code")
            .or_else(|| obj.get("data"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if code.is_empty() {
            continue;
        }
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Maxroll Filter {}", idx + 1));
        out.push(LootFilterPreset {
            id: format!("maxroll_{}", slugify_id(&name)),
            name,
            code: code.to_string(),
            source: LootFilterSource::Maxroll,
        });
    }
    out
}
