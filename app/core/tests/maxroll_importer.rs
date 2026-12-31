use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use flate2::read::GzDecoder;
use nem_diablo4_core::{
    ClassId, ClassMechanic, Clock, GearSlotId, MAXROLL_GUIDE_SLUG_MAX_LEN,
    MAXROLL_MAX_PROFILE_BYTES, MAXROLL_MAX_REDIRECTS, MAXROLL_MIN_CACHE_TTL_SECS,
    MAXROLL_PLANNER_ID_MAX_LEN, MaxrollD4Url, MaxrollError, MaxrollHttpResponse, MaxrollTransport,
    PaperDollSlotId, ProgressionPhase, SocketKind, clear_maxroll_cache, import_maxroll_d4_url_with,
    is_safe_slug, load_embedded_catalog, merge_companion_build_pack, parse_cache_control_ttl_secs,
    parse_maxroll_d4_guide_html, parse_maxroll_d4_planner_json, validate_maxroll_d4_url,
};

struct FakeClock {
    now: AtomicU64,
}

impl FakeClock {
    fn new(start: u64) -> Self {
        Self {
            now: AtomicU64::new(start),
        }
    }

    fn advance(&self, secs: u64) {
        self.now.fetch_add(secs, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now_unix_secs(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }
}

struct FakeMaxrollTransport {
    routes: HashMap<String, MaxrollHttpResponse>,
    calls: AtomicUsize,
    requested_urls: Mutex<Vec<(String, usize)>>,
}

impl FakeMaxrollTransport {
    fn new() -> Self {
        Self {
            routes: HashMap::new(),
            calls: AtomicUsize::new(0),
            requested_urls: Mutex::new(Vec::new()),
        }
    }

    fn with_route(mut self, url: impl Into<String>, resp: MaxrollHttpResponse) -> Self {
        self.routes.insert(url.into(), resp);
        self
    }

    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn last_max_bytes(&self) -> Option<usize> {
        self.requested_urls
            .lock()
            .expect("lock")
            .last()
            .map(|(_, max)| *max)
    }
}

impl MaxrollTransport for FakeMaxrollTransport {
    fn fetch_https(
        &self,
        url: &str,
        max_bytes: usize,
    ) -> Result<MaxrollHttpResponse, MaxrollError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.requested_urls
            .lock()
            .expect("lock")
            .push((url.to_string(), max_bytes));
        self.routes
            .get(url)
            .cloned()
            .ok_or_else(|| MaxrollError::Network(format!("unexpected URL in fake: {url}")))
    }
}

fn ok_response(body: Vec<u8>, cache_control: Option<&str>) -> MaxrollHttpResponse {
    MaxrollHttpResponse {
        status: 200,
        location: None,
        cache_control: cache_control.map(str::to_string),
        body,
    }
}

fn redirect_response(status: u16, location: &str) -> MaxrollHttpResponse {
    MaxrollHttpResponse {
        status,
        location: Some(location.to_string()),
        cache_control: None,
        body: Vec::new(),
    }
}

fn load_fixture_bytes(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(format!("{name}.json.gz"));
    let gz = std::fs::read(&path).unwrap_or_else(|e| panic!("missing fixture {path:?}: {e}"));
    let mut dec = GzDecoder::new(&gz[..]);
    let mut out = Vec::new();
    dec.read_to_end(&mut out).expect("decompress fixture");
    out
}

#[test]
fn is_safe_slug_enforces_charset_dot_guards_and_length_bounds() {
    assert!(is_safe_slug("pp1us908", MAXROLL_PLANNER_ID_MAX_LEN));
    assert!(is_safe_slug(
        "blessed-hammer_paladin-2026",
        MAXROLL_GUIDE_SLUG_MAX_LEN
    ));
    assert!(is_safe_slug(&"a".repeat(64), MAXROLL_PLANNER_ID_MAX_LEN));
    assert!(is_safe_slug(&"b".repeat(128), MAXROLL_GUIDE_SLUG_MAX_LEN));

    assert!(!is_safe_slug("", 64));
    assert!(!is_safe_slug(".", 64));
    assert!(!is_safe_slug("..", 64));
    assert!(!is_safe_slug("../evil", 64));
    assert!(!is_safe_slug("foo/bar", 64));
    assert!(!is_safe_slug("foo\\bar", 64));
    assert!(!is_safe_slug("bad$slug", 64));
    assert!(!is_safe_slug("has space", 64));
    assert!(!is_safe_slug("dot.here", 64));
    assert!(!is_safe_slug(&"a".repeat(65), MAXROLL_PLANNER_ID_MAX_LEN));
    assert!(!is_safe_slug(&"b".repeat(129), MAXROLL_GUIDE_SLUG_MAX_LEN));
}

#[test]
fn validate_maxroll_d4_url_accepts_canonical_urls_and_rejects_hostile_inputs() {
    let planner =
        validate_maxroll_d4_url("https://maxroll.gg/d4/planner/pp1us908#1").expect("planner url");
    assert_eq!(
        planner,
        MaxrollD4Url::Planner {
            profile_id: "pp1us908".into(),
            canonical_url: "https://maxroll.gg/d4/planner/pp1us908".into(),
            api_url: "https://planners.maxroll.gg/profiles/load/d4/pp1us908".into(),
        }
    );

    let api = validate_maxroll_d4_url("https://planners.maxroll.gg/profiles/load/d4/wb6xyg0u")
        .expect("api url");
    assert_eq!(
        api,
        MaxrollD4Url::Planner {
            profile_id: "wb6xyg0u".into(),
            canonical_url: "https://maxroll.gg/d4/planner/wb6xyg0u".into(),
            api_url: "https://planners.maxroll.gg/profiles/load/d4/wb6xyg0u".into(),
        }
    );

    let guide = validate_maxroll_d4_url(
        "https://maxroll.gg/d4/build-guides/blessed-hammer-paladin-leveling-guide",
    )
    .expect("guide url");
    assert_eq!(
        guide,
        MaxrollD4Url::BuildGuide {
            slug: "blessed-hammer-paladin-leveling-guide".into(),
            canonical_url:
                "https://maxroll.gg/d4/build-guides/blessed-hammer-paladin-leveling-guide".into(),
        }
    );

    let hostile_urls = [
        "http://maxroll.gg/d4/planner/pp1us908",
        "file:///etc/passwd",
        "https://user:pass@maxroll.gg/d4/planner/pp1us908",
        "https://user@maxroll.gg/d4/planner/pp1us908",
        "https://maxroll.gg:8443/d4/planner/pp1us908",
        "https://maxroll.gg:443/d4/planner/pp1us908",
        "https://127.0.0.1/d4/planner/pp1us908",
        "https://[::1]/d4/planner/pp1us908",
        "https://evil.maxroll.gg.attacker.com/d4/planner/pp1us908",
        "https://maxroll.gg/poe2/planner/pp1us908",
        "https://maxroll.gg/d4/planner/..",
        "https://maxroll.gg/d4/planner/pp1us908/../evil",
        "https://maxroll.gg/d4/planner/bad.id",
        "https://maxroll.gg/d4/planner/pp1us908/extra",
        &format!("https://maxroll.gg/d4/planner/{}", "a".repeat(65)),
        &format!("https://maxroll.gg/d4/build-guides/{}", "b".repeat(129)),
    ];
    for raw in hostile_urls {
        assert!(
            validate_maxroll_d4_url(raw).is_err(),
            "hostile URL must be rejected: {raw}"
        );
    }
}

#[test]
fn cache_control_enforces_300s_minimum_ttl() {
    assert_eq!(
        parse_cache_control_ttl_secs(None),
        MAXROLL_MIN_CACHE_TTL_SECS
    );
    assert_eq!(
        parse_cache_control_ttl_secs(Some("public, max-age=10")),
        300
    );
    assert_eq!(
        parse_cache_control_ttl_secs(Some("public, s-maxage=60, max-age=120")),
        300
    );
    assert_eq!(
        parse_cache_control_ttl_secs(Some("public, s-maxage=900, max-age=120")),
        900
    );
    assert_eq!(
        parse_cache_control_ttl_secs(Some("public, max-age=600")),
        600
    );
}

#[test]
fn pure_importer_enforces_redirect_hop_limit_allowlist_and_2mib_body_cap() {
    let cat = load_embedded_catalog();
    let clock = FakeClock::new(10_000);
    let tmp = tempfile::tempdir().expect("tempdir");
    let body = load_fixture_bytes("pp1us908");

    // 1. Disallowed redirect host is rejected on hop 1
    let transport_evil = FakeMaxrollTransport::new().with_route(
        "https://planners.maxroll.gg/profiles/load/d4/pp1us908",
        redirect_response(302, "https://attacker.example/steal"),
    );
    let err = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/planner/pp1us908",
        tmp.path(),
        cat,
        &transport_evil,
        &clock,
    )
    .expect_err("disallowed redirect host must fail");
    assert!(matches!(err, MaxrollError::DisallowedHost(_)));

    // 2. HTTP downgrade redirect is rejected
    let transport_http = FakeMaxrollTransport::new().with_route(
        "https://planners.maxroll.gg/profiles/load/d4/pp1us908",
        redirect_response(301, "http://planners.maxroll.gg/profiles/load/d4/pp1us908"),
    );
    let err = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/planner/pp1us908",
        tmp.path(),
        cat,
        &transport_http,
        &clock,
    )
    .expect_err("http downgrade must fail");
    assert!(matches!(err, MaxrollError::DisallowedHost(_)));

    // 3. Exactly 6 redirects (> MAXROLL_MAX_REDIRECTS = 5) fails with TooManyRedirects
    let mut transport_loop = FakeMaxrollTransport::new();
    transport_loop = transport_loop.with_route(
        "https://planners.maxroll.gg/profiles/load/d4/pp1us908",
        redirect_response(302, "https://planners.maxroll.gg/hop1"),
    );
    for hop in 1..=5 {
        transport_loop = transport_loop.with_route(
            format!("https://planners.maxroll.gg/hop{hop}"),
            redirect_response(302, &format!("https://planners.maxroll.gg/hop{}", hop + 1)),
        );
    }
    let err = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/planner/pp1us908",
        tmp.path(),
        cat,
        &transport_loop,
        &clock,
    )
    .expect_err("6 redirects must exceed limit");
    assert!(matches!(
        err,
        MaxrollError::TooManyRedirects {
            max: MAXROLL_MAX_REDIRECTS
        }
    ));

    // 4. Oversized body (> 2 MiB) is rejected independently by pure importer
    let oversized = vec![b' '; MAXROLL_MAX_PROFILE_BYTES + 1];
    let transport_big = FakeMaxrollTransport::new().with_route(
        "https://planners.maxroll.gg/profiles/load/d4/pp1us908",
        ok_response(oversized, None),
    );
    let err = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/planner/pp1us908",
        tmp.path(),
        cat,
        &transport_big,
        &clock,
    )
    .expect_err("oversized body must fail");
    assert!(matches!(
        err,
        MaxrollError::PayloadTooLarge {
            max: MAXROLL_MAX_PROFILE_BYTES
        }
    ));
    assert_eq!(
        transport_big.last_max_bytes(),
        Some(MAXROLL_MAX_PROFILE_BYTES)
    );

    // 5. Exactly 5 allowlisted redirects followed by 200 succeeds
    let mut transport_ok = FakeMaxrollTransport::new().with_route(
        "https://planners.maxroll.gg/profiles/load/d4/pp1us908",
        redirect_response(302, "https://planners.maxroll.gg/r1"),
    );
    for hop in 1..5 {
        transport_ok = transport_ok.with_route(
            format!("https://planners.maxroll.gg/r{hop}"),
            redirect_response(302, &format!("https://planners.maxroll.gg/r{}", hop + 1)),
        );
    }
    transport_ok = transport_ok.with_route(
        "https://planners.maxroll.gg/r5",
        ok_response(body, Some("public, s-maxage=600")),
    );
    let receipt = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/planner/pp1us908",
        tmp.path(),
        cat,
        &transport_ok,
        &clock,
    )
    .expect("5 allowlisted redirects must succeed");
    assert!(!receipt.from_cache);
    assert_eq!(receipt.cache_ttl_secs, 600);
    assert_eq!(transport_ok.call_count(), 6);

    // 6. Fresh cache hit serves without calling transport; stale/cleared refetches
    clock.advance(599);
    let cached = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/planner/pp1us908",
        tmp.path(),
        cat,
        &transport_ok,
        &clock,
    )
    .expect("fresh cache hit");
    assert!(cached.from_cache);
    assert_eq!(
        transport_ok.call_count(),
        6,
        "fresh hit must not call transport"
    );

    clock.advance(1); // elapsed = 600 >= 600 -> stale
    let refetched = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/planner/pp1us908",
        tmp.path(),
        cat,
        &transport_ok,
        &clock,
    )
    .expect("stale cache refetches");
    assert!(!refetched.from_cache);
    assert_eq!(transport_ok.call_count(), 12);

    let removed = clear_maxroll_cache(tmp.path()).expect("clear cache");
    assert!(removed >= 2);
    let after_clear = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/planner/pp1us908",
        tmp.path(),
        cat,
        &transport_ok,
        &clock,
    )
    .expect("refetch after clear");
    assert!(!after_clear.from_cache);
    assert_eq!(transport_ok.call_count(), 18);
}

fn load_fixture_str(name: &str) -> String {
    String::from_utf8(load_fixture_bytes(name)).expect("utf8 fixture")
}

#[test]
fn paladin_pp1us908_and_wb6xyg0u_dual_phase_slicing_starter_exclusion_and_merge() {
    let cat = load_embedded_catalog();
    let leveling = parse_maxroll_d4_planner_json(
        &load_fixture_str("pp1us908"),
        Some("https://maxroll.gg/d4/planner/pp1us908"),
        cat,
    )
    .expect("parse pp1us908");
    assert_eq!(leveling.class, ClassId::Paladin);
    assert!(!leveling.is_endgame_only);
    assert!(leveling.loot_filters.is_empty(), "pp1us908 ships 0 filters");

    // 5 sliced leveling stages + 1 standalone Starter
    let lev_stages: Vec<_> = leveling
        .profiles
        .iter()
        .filter(|p| p.phase.is_leveling())
        .collect();
    assert_eq!(lev_stages.len(), 5);
    let expected_ranges = [
        (1, 15, 15),
        (16, 30, 30),
        (31, 45, 45),
        (46, 60, 60),
        (61, 70, 70),
    ];
    for (stage, (min_lv, max_lv, budget)) in lev_stages.iter().zip(expected_ranges) {
        assert_eq!(
            stage.phase,
            ProgressionPhase::Leveling {
                min_level: min_lv,
                max_level: max_lv
            }
        );
        assert_eq!(stage.phase.paragon_budget(), 0);
        assert!(stage.paragon_steps.is_empty());
        assert_eq!(stage.skill_point_budget, budget);
        assert_eq!(stage.skill_steps.len(), 1);
        assert_eq!(stage.skill_steps[0].allocations.len(), usize::from(budget));
        // Codex Aspect fallback harvested from prof[1] "Starter" because prof[0] has 0 aspects
        assert!(
            !stage.codex_aspect_priorities.is_empty(),
            "leveling stage {} must inherit Starter Codex Aspects",
            stage.display_name
        );
    }
    assert_eq!(lev_stages[0].display_name, "Lv 1–15");
    // Prefix property: stage 0 allocations are exact prefix of stage 1..4
    for i in 1..5 {
        assert_eq!(
            &lev_stages[i].skill_steps[0].allocations
                [..lev_stages[i - 1].skill_steps[0].allocations.len()],
            &lev_stages[i - 1].skill_steps[0].allocations[..]
        );
    }

    // Endgame wb6xyg0u skips zero-item "All Paragon Steps"
    let endgame = parse_maxroll_d4_planner_json(
        &load_fixture_str("wb6xyg0u"),
        Some("https://maxroll.gg/d4/planner/wb6xyg0u"),
        cat,
    )
    .expect("parse wb6xyg0u");
    assert_eq!(endgame.class, ClassId::Paladin);
    assert!(endgame.is_endgame_only);
    assert_eq!(endgame.loot_filters.len(), 3);
    assert_eq!(endgame.profiles.len(), 4);
    assert_eq!(
        endgame.profiles[0].display_name,
        "Endgame · Starter (Lv 70)"
    );
    assert_eq!(
        endgame.profiles[0].phase,
        ProgressionPhase::Endgame {
            target_paragon: 223
        }
    );
    assert_eq!(
        endgame.profiles[0]
            .paragon_steps
            .last()
            .unwrap()
            .boards
            .iter()
            .map(|b| b.unrotated_cells.len())
            .sum::<usize>(),
        227
    );
    assert_eq!(
        endgame.profiles[1].phase,
        ProgressionPhase::Endgame {
            target_paragon: 270
        }
    );
    assert_eq!(
        endgame.profiles[2].phase,
        ProgressionPhase::Endgame {
            target_paragon: 342
        }
    );
    assert_eq!(
        endgame.profiles[3].phase,
        ProgressionPhase::Endgame {
            target_paragon: 342
        }
    );

    // Companion merge: 5 leveling + 4 endgame = 9 profiles; wb6xyg0u Starter replaces pp1us908 Starter wholesale
    let merged = merge_companion_build_pack(&leveling, &endgame).expect("merge paladin");
    assert_eq!(merged.profiles.len(), 9);
    assert!(!merged.is_endgame_only);
    assert_eq!(merged.profiles[0].display_name, "Lv 1–15");
    assert_eq!(merged.profiles[5].display_name, "Endgame · Starter (Lv 70)");
    assert_eq!(
        merged.profiles[5].paragon_steps.len(),
        1,
        "companion wb6xyg0u Starter (1 paragon step) replaces pp1us908 Starter (3 paragon steps) wholesale"
    );
    assert_eq!(merged.profiles[5].phase.paragon_budget(), 223);
    assert_eq!(merged.loot_filters.len(), 3);
}

#[test]
fn warlock_2y75om0g_and_4n7nlo0u_native_multistep_monotonic_fallback_and_merge() {
    let cat = load_embedded_catalog();
    let leveling = parse_maxroll_d4_planner_json(
        &load_fixture_str("2y75om0g"),
        Some("https://maxroll.gg/d4/planner/2y75om0g"),
        cat,
    )
    .expect("parse 2y75om0g");
    assert_eq!(leveling.class, ClassId::Warlock);
    assert!(!leveling.is_endgame_only);

    let lev_stages: Vec<_> = leveling
        .profiles
        .iter()
        .filter(|p| p.phase.is_leveling())
        .collect();
    assert_eq!(lev_stages.len(), 4);
    assert_eq!(
        lev_stages
            .iter()
            .map(|p| match p.phase {
                ProgressionPhase::Leveling {
                    min_level,
                    max_level,
                } => (min_level, max_level),
                _ => unreachable!(),
            })
            .collect::<Vec<_>>(),
        vec![(1, 16), (17, 30), (31, 32), (33, 70)]
    );
    for stage in &lev_stages {
        assert!(stage.paragon_steps.is_empty());
        assert!(!stage.codex_aspect_priorities.is_empty());
    }

    let endgame = parse_maxroll_d4_planner_json(
        &load_fixture_str("4n7nlo0u"),
        Some("https://maxroll.gg/d4/planner/4n7nlo0u"),
        cat,
    )
    .expect("parse 4n7nlo0u");
    assert!(endgame.is_endgame_only);
    assert_eq!(endgame.profiles.len(), 3);
    assert_eq!(endgame.profiles[0].phase.paragon_budget(), 231);
    assert_eq!(endgame.profiles[1].phase.paragon_budget(), 275);
    assert_eq!(endgame.profiles[2].phase.paragon_budget(), 342);

    let merged = merge_companion_build_pack(&leveling, &endgame).expect("merge warlock");
    assert_eq!(merged.profiles.len(), 7);
    assert_eq!(
        merged.profiles[0].phase,
        ProgressionPhase::Leveling {
            min_level: 1,
            max_level: 16
        }
    );
    assert!(merged.profiles[0].display_name.starts_with("Lv 1–16"));
    assert_eq!(merged.loot_filters.len(), 3);
}

#[test]
fn spiritborn_vl3qsg08_skips_duplicate_skills_profile_and_routes_season_journey() {
    let cat = load_embedded_catalog();
    let pack = parse_maxroll_d4_planner_json(
        &load_fixture_str("vl3qsg08"),
        Some("https://maxroll.gg/d4/planner/vl3qsg08"),
        cat,
    )
    .expect("parse vl3qsg08");

    assert_eq!(pack.class, ClassId::Spiritborn);
    assert!(!pack.is_endgame_only);
    assert!(pack.loot_filters.is_empty(), "vl3qsg08 ships 0 filters");
    assert_eq!(
        pack.profiles.len(),
        6,
        "4 native leveling + Starter + Endgame"
    );

    let lev_ranges: Vec<(u8, u8)> = pack.profiles[0..4]
        .iter()
        .map(|p| match &p.phase {
            ProgressionPhase::Leveling {
                min_level,
                max_level,
            } => (*min_level, *max_level),
            other => panic!("expected Leveling, got {other:?}"),
        })
        .collect();
    assert_eq!(lev_ranges, vec![(1, 14), (15, 29), (30, 40), (41, 70)]);
    assert!(pack.profiles[0].display_name.starts_with("Lv 1–14"));
    for p in &pack.profiles[0..4] {
        assert!(p.paragon_steps.is_empty());
        assert!(!p.codex_aspect_priorities.is_empty());
    }

    assert_eq!(pack.profiles[4].display_name, "Endgame · Starter (Lv 70)");
    assert_eq!(pack.profiles[4].phase.paragon_budget(), 220);
    assert_eq!(
        pack.profiles[4]
            .paragon_steps
            .last()
            .unwrap()
            .boards
            .iter()
            .map(|b| b.unrotated_cells.len())
            .sum::<usize>(),
        224
    );

    assert_eq!(pack.profiles[5].display_name, "Endgame · Endgame");
    assert_eq!(pack.profiles[5].paragon_steps.len(), 7);
    assert_eq!(pack.profiles[5].paragon_steps[0].planned_point_count(), 28);
    assert_eq!(pack.profiles[5].phase.paragon_budget(), 342);
}

#[test]
fn rogue_7r1qs708_and_rv9qn50g_trims_trailing_spaces_and_merges_nine_profiles() {
    let cat = load_embedded_catalog();
    let leveling = parse_maxroll_d4_planner_json(
        &load_fixture_str("7r1qs708"),
        Some("https://maxroll.gg/d4/planner/7r1qs708"),
        cat,
    )
    .expect("parse 7r1qs708");
    let endgame = parse_maxroll_d4_planner_json(
        &load_fixture_str("rv9qn50g"),
        Some("https://maxroll.gg/d4/planner/rv9qn50g"),
        cat,
    )
    .expect("parse rv9qn50g");

    assert_eq!(endgame.profiles.len(), 4);
    assert_eq!(
        endgame.profiles[0].display_name,
        "Endgame · Starter (Lv 70)"
    );
    assert_eq!(endgame.profiles[1].display_name, "Endgame · Midgame");
    assert_eq!(endgame.profiles[2].display_name, "Endgame · Endgame");
    assert_eq!(endgame.profiles[3].display_name, "Endgame · Tower Push");
    assert_eq!(endgame.profiles[0].phase.paragon_budget(), 213);
    assert_eq!(endgame.profiles[1].phase.paragon_budget(), 291);
    assert_eq!(endgame.profiles[2].phase.paragon_budget(), 342);
    assert_eq!(endgame.profiles[3].phase.paragon_budget(), 342);

    let merged = merge_companion_build_pack(&leveling, &endgame).expect("merge rogue");
    assert_eq!(merged.profiles.len(), 9);
    assert_eq!(merged.profiles[0].display_name, "Lv 1–15");
    assert!(!merged.is_endgame_only);
    assert_eq!(merged.loot_filters.len(), 3);
}

#[test]
fn all_eight_classes_resolve_mechanics_weapons_sockets_affixes_and_talisman_sets() {
    let cat = load_embedded_catalog();
    let fixtures = [
        ("4v2jkg03", ClassId::Sorcerer),
        ("lr9lut0g", ClassId::Druid),
        ("335u603u", ClassId::Barbarian),
        ("rv9qn50g", ClassId::Rogue),
        ("qpna100p", ClassId::Necromancer),
        ("vl3qsg08", ClassId::Spiritborn),
        ("wb6xyg0u", ClassId::Paladin),
        ("4n7nlo0u", ClassId::Warlock),
    ];

    let mut saw_gem = false;
    let mut saw_ritual = false;
    let mut saw_invocation = false;
    let mut saw_talisman_set = false;

    for (pid, expected_class) in fixtures {
        let pack = parse_maxroll_d4_planner_json(&load_fixture_str(pid), None, cat)
            .unwrap_or_else(|e| panic!("failed parsing {pid}: {e}"));
        assert_eq!(pack.class, expected_class);
        assert!(!pack.profiles.is_empty());

        let endgame_prof = pack
            .profiles
            .iter()
            .find(|p| !p.phase.is_leveling())
            .expect("has endgame profile");

        match (expected_class, &endgame_prof.class_mechanic) {
            (ClassId::Sorcerer, Some(ClassMechanic::SorcererEnchantments { slots })) => {
                assert!(!slots.is_empty())
            }
            (ClassId::Druid, Some(ClassMechanic::DruidSpiritBoons { boons, .. })) => {
                assert!(!boons.is_empty())
            }
            (ClassId::Barbarian, Some(ClassMechanic::BarbarianArsenal { technique, .. })) => {
                assert!(technique.is_some())
            }
            (ClassId::Rogue, Some(ClassMechanic::RogueSpecialization { specialization })) => {
                assert!(!specialization.is_empty())
            }
            (
                ClassId::Necromancer,
                Some(ClassMechanic::NecromancerBookOfTheDead { upgrades, .. }),
            ) => {
                assert!(!upgrades.is_empty())
            }
            (
                ClassId::Spiritborn,
                Some(ClassMechanic::SpiritbornSpiritHall { primary_spirit, .. }),
            ) => {
                assert!(!primary_spirit.is_empty())
            }
            (ClassId::Paladin, Some(ClassMechanic::PaladinOath { oath })) => {
                assert!(!oath.is_empty())
            }
            (ClassId::Warlock, Some(ClassMechanic::WarlockShardFragment { shard, .. })) => {
                assert!(shard.is_some())
            }
            other => panic!("unexpected mechanic for {pid}: {other:?}"),
        }

        if expected_class == ClassId::Barbarian {
            for slot in [
                GearSlotId::TwoHandBludgeoning,
                GearSlotId::TwoHandSlashing,
                GearSlotId::DualWieldMain,
                GearSlotId::DualWieldOff,
            ] {
                assert!(
                    endgame_prof
                        .target_items
                        .contains_key(&PaperDollSlotId::Gear(slot)),
                    "Barbarian missing weapon slot {slot:?}"
                );
            }
        }
        if expected_class == ClassId::Rogue {
            for slot in [
                GearSlotId::Ranged,
                GearSlotId::DualWieldMain,
                GearSlotId::DualWieldOff,
            ] {
                assert!(
                    endgame_prof
                        .target_items
                        .contains_key(&PaperDollSlotId::Gear(slot)),
                    "Rogue missing weapon slot {slot:?}"
                );
            }
        }

        for prof in &pack.profiles {
            for item in prof.target_items.values() {
                for sock in &item.sockets {
                    match sock.kind {
                        SocketKind::Gem => saw_gem = true,
                        SocketKind::RunewordRitual => saw_ritual = true,
                        SocketKind::RunewordInvocation => saw_invocation = true,
                        SocketKind::Unknown => {}
                    }
                }
                if let Some(set_id) = item.talisman_set_id.as_deref() {
                    assert!(
                        cat.resolve_item_set(set_id).is_some(),
                        "talisman_set_id '{set_id}' must resolve in catalog"
                    );
                    saw_talisman_set = true;
                }
            }
        }
    }

    assert!(saw_gem, "must classify at least one Gem socket");
    assert!(
        saw_ritual,
        "must classify at least one RunewordRitual socket"
    );
    assert!(
        saw_invocation,
        "must classify at least one RunewordInvocation socket"
    );
    assert!(
        saw_talisman_set,
        "must resolve at least one Talisman Charm set ID"
    );
}

#[test]
fn remix_ssr_inline_profile_prose_codex_fallback_and_unsafe_html_planner_id_rejection() {
    let cat = load_embedded_catalog();

    // 1. Inline plannerProfile (already-parsed object `data`, NOT double-encoded string)
    // with 0 item aspects -> harvests Codex Aspects from SSR guide prose!
    let mut raw_planner: serde_json::Value =
        serde_json::from_str(&load_fixture_str("pp1us908")).expect("json");
    let mut inner: serde_json::Value =
        serde_json::from_str(raw_planner["data"].as_str().unwrap()).expect("inner data");
    // Strip Starter profile so ONLY leveling profile exists with 0 item aspects
    inner["profiles"].as_array_mut().unwrap().truncate(1);
    raw_planner["data"] = inner;

    let remix_html = format!(
        r#"<html><body><p>Priority leveling aspects: Aspect of Might and Bulwark's Aspect.</p>
        <script>window.__remixContext = {{"state":{{"loaderData":{{"branch-posts":{{"post":{{"gutenbergBlock":[{{"blockName":"maxroll/planner-page","attributes":{{"link":"https://maxroll.gg/d4/planner/pp1us908#1"}},"plannerProfile":{}}}]}}}}}}}}}};</script>
        </body></html>"#,
        serde_json::to_string(&raw_planner).unwrap()
    );

    let pack = parse_maxroll_d4_guide_html(
        &remix_html,
        Some("https://maxroll.gg/d4/build-guides/blessed-hammer-paladin-leveling-guide"),
        cat,
    )
    .expect("parse inline Remix SSR");
    // Flat 83-pt leveling without Starter synthesizes Endgame · Starter (Lv 70) carrying 83 pts
    assert_eq!(pack.profiles.len(), 6);
    assert_eq!(pack.profiles[5].display_name, "Endgame · Starter (Lv 70)");
    assert_eq!(pack.profiles[5].skill_steps[0].allocations.len(), 83);
    let aspect_names: Vec<&str> = pack.profiles[0]
        .codex_aspect_priorities
        .iter()
        .map(|a| a.display_name.as_str())
        .collect();
    assert!(
        aspect_names.contains(&"Aspect of Might"),
        "expected Aspect of Might from SSR prose, got {aspect_names:?}"
    );
    assert!(
        aspect_names.contains(&"Bulwark's Aspect"),
        "expected Bulwark's Aspect from SSR prose, got {aspect_names:?}"
    );

    // 2. Guide HTML without inline plannerProfile containing UNSAFE planner ID must be rejected
    let tmp = tempfile::tempdir().expect("tempdir");
    let clock = FakeClock::new(20_000);
    let hostile_html = r#"<html><body><a href="https://maxroll.gg/d4/planner/../../etc/passwd">Planner</a></body></html>"#;
    let transport = FakeMaxrollTransport::new().with_route(
        "https://maxroll.gg/d4/build-guides/hostile-guide",
        ok_response(hostile_html.as_bytes().to_vec(), None),
    );
    let err = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/build-guides/hostile-guide",
        tmp.path(),
        cat,
        &transport,
        &clock,
    )
    .expect_err("unsafe extracted planner ID must be rejected");
    assert!(matches!(err, MaxrollError::InvalidUrl(_)));
    assert_eq!(
        transport.call_count(),
        1,
        "must not fetch hostile planner ID"
    );
}

#[test]
fn validation_guards_reject_bad_paragon_zero_profiles_class_mismatch_and_allow_zero_paragon_endgame()
 {
    let cat = load_embedded_catalog();

    // 1. rotation > 3 rejected
    let bad_rot = r#"{
        "id": "badrot", "name": "Bad Rot", "class": "Paladin", "season": "16",
        "data": "{\"profiles\":[{\"name\":\"Endgame\",\"level\":70,\"class\":6,\"items\":{},\"skillTree\":{\"steps\":[{\"name\":\"S\",\"data\":[1679]}]},\"paragon\":{\"steps\":[{\"name\":\"P1\",\"data\":{\"boards\":[{\"id\":\"Paragon_Paladin_00\",\"rotation\":4,\"position\":{\"x\":0,\"y\":0},\"nodes\":{\"10\":1}}]}}]}}],\"items\":{}}"
    }"#;
    assert!(matches!(
        parse_maxroll_d4_planner_json(bad_rot, None, cat),
        Err(MaxrollError::InvalidParagonRotation { raw: 4, .. })
    ));

    // 2. cell >= 441 rejected
    let bad_cell = r#"{
        "id": "badcell", "name": "Bad Cell", "class": "Paladin", "season": "16",
        "data": "{\"profiles\":[{\"name\":\"Endgame\",\"level\":70,\"class\":6,\"items\":{},\"skillTree\":{\"steps\":[{\"name\":\"S\",\"data\":[1679]}]},\"paragon\":{\"steps\":[{\"name\":\"P1\",\"data\":{\"boards\":[{\"id\":\"Paragon_Paladin_00\",\"rotation\":0,\"position\":{\"x\":0,\"y\":0},\"nodes\":{\"441\":1}}]}}]}}],\"items\":{}}"
    }"#;
    assert!(matches!(
        parse_maxroll_d4_planner_json(bad_cell, None, cat),
        Err(MaxrollError::InvalidParagonCell { .. })
    ));

    // 3. zero-profile import rejected
    let zero_prof = r#"{"id":"empty","name":"Empty","class":"Paladin","data":"{\"profiles\":[],\"items\":{}}"}"#;
    assert!(matches!(
        parse_maxroll_d4_planner_json(zero_prof, None, cat),
        Err(MaxrollError::EmptyProfile(_))
    ));

    // 4. Endgame profile with empty paragon_steps derives target_paragon == 0 and is_leveling() == false
    let zero_pg = r#"{
        "id": "zeropg", "name": "No Paragon Endgame", "class": "Paladin", "season": "16",
        "data": "{\"profiles\":[{\"name\":\"Endgame\",\"level\":70,\"class\":6,\"items\":{},\"skillTree\":{\"steps\":[{\"name\":\"S\",\"data\":[1679]}]},\"paragon\":{\"steps\":[]}}],\"items\":{}}"
    }"#;
    let pack = parse_maxroll_d4_planner_json(zero_pg, None, cat).expect("zero paragon endgame");
    assert!(pack.is_endgame_only);
    assert_eq!(pack.profiles.len(), 1);
    assert!(!pack.profiles[0].phase.is_leveling());
    assert_eq!(pack.profiles[0].phase.paragon_budget(), 0);
    assert_eq!(
        pack.profiles[0].phase,
        ProgressionPhase::Endgame { target_paragon: 0 }
    );

    // 5. Companion merge rejects class mismatch
    let pal = parse_maxroll_d4_planner_json(&load_fixture_str("pp1us908"), None, cat).unwrap();
    let war = parse_maxroll_d4_planner_json(&load_fixture_str("4n7nlo0u"), None, cat).unwrap();
    assert!(matches!(
        merge_companion_build_pack(&pal, &war),
        Err(MaxrollError::ClassMismatch {
            base: ClassId::Paladin,
            companion: ClassId::Warlock
        })
    ));
}

#[test]
fn guide_html_fallback_link_fetches_valid_planner_and_reverse_merge_rewrites_colliding_ids() {
    let cat = load_embedded_catalog();
    let tmp = tempfile::tempdir().expect("tempdir");
    let clock = FakeClock::new(30_000);

    // 1. Guide HTML without inline plannerProfile containing a valid planner link
    let guide_html = r#"<html><body><p>Follow this build: <a href="https://maxroll.gg/d4/planner/pp1us908#1">Planner</a></p></body></html>"#;
    let transport = FakeMaxrollTransport::new()
        .with_route(
            "https://maxroll.gg/d4/build-guides/paladin-link-only",
            ok_response(guide_html.as_bytes().to_vec(), Some("s-maxage=400")),
        )
        .with_route(
            "https://planners.maxroll.gg/profiles/load/d4/pp1us908",
            ok_response(load_fixture_bytes("pp1us908"), Some("s-maxage=400")),
        );

    let receipt = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/build-guides/paladin-link-only",
        tmp.path(),
        cat,
        &transport,
        &clock,
    )
    .expect("valid HTML fallback planner link");
    assert_eq!(receipt.pack.class, ClassId::Paladin);
    assert_eq!(receipt.pack.profiles.len(), 6);
    assert_eq!(transport.call_count(), 2);

    // Fresh repeat hit uses cache with zero transport calls
    let cached = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/build-guides/paladin-link-only",
        tmp.path(),
        cat,
        &transport,
        &clock,
    )
    .expect("cached HTML guide hit");
    assert!(cached.from_cache);
    assert_eq!(transport.call_count(), 2);

    // 2. Reverse-direction merge (Endgame-only base + Leveling companion) + colliding profile IDs
    let mut endgame =
        parse_maxroll_d4_planner_json(&load_fixture_str("wb6xyg0u"), None, cat).expect("wb6xyg0u");
    let leveling =
        parse_maxroll_d4_planner_json(&load_fixture_str("pp1us908"), None, cat).expect("pp1us908");
    // Force an intentional ID collision between a leveling stage and an endgame profile
    endgame.profiles[1].id = leveling.profiles[0].id.clone();

    let merged = merge_companion_build_pack(&endgame, &leveling).expect("reverse merge");
    assert!(!merged.is_endgame_only);
    assert_eq!(merged.profiles.len(), 9);
    assert_eq!(merged.profiles[0].display_name, "Lv 1–15");
    assert_eq!(merged.profiles[5].display_name, "Endgame · Starter (Lv 70)");
    assert_eq!(merged.profiles[5].phase.paragon_budget(), 223);
    let unique_ids: std::collections::HashSet<&str> =
        merged.profiles.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        unique_ids.len(),
        merged.profiles.len(),
        "colliding profile IDs must be rewritten uniquely"
    );
}

#[test]
fn sp7_sp9_sp11_cache_after_parse_ttl_cap_endgame_merge_flag_and_starter_suffix_routing() {
    let cat = load_embedded_catalog();
    let tmp = tempfile::tempdir().expect("tempdir");
    let clock = FakeClock::new(100_000);

    // SP7a: TTL header is capped at MAXROLL_MAX_CACHE_TTL_SECS (86_400s).
    assert_eq!(
        parse_cache_control_ttl_secs(Some("public, max-age=31536000")),
        nem_diablo4_core::MAXROLL_MAX_CACHE_TTL_SECS
    );

    // SP7b: A 200 OK HTML error page fails parsing and MUST NOT be written to disk cache.
    let bad_transport = FakeMaxrollTransport::new().with_route(
        "https://planners.maxroll.gg/profiles/load/d4/pp1us908",
        ok_response(
            b"<html><body>Cloudflare maintenance</body></html>".to_vec(),
            Some("max-age=31536000"),
        ),
    );
    let err = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/planner/pp1us908",
        tmp.path(),
        cat,
        &bad_transport,
        &clock,
    );
    assert!(err.is_err(), "HTML error page must fail planner parse");
    assert_eq!(
        nem_diablo4_core::count_maxroll_cache_entries(tmp.path()),
        0,
        "failed parse must NOT poison the disk cache"
    );

    // Subsequent valid fetch succeeds immediately without needing Clear Cache.
    let good_transport = FakeMaxrollTransport::new().with_route(
        "https://planners.maxroll.gg/profiles/load/d4/pp1us908",
        ok_response(load_fixture_bytes("pp1us908"), Some("max-age=31536000")),
    );
    let receipt = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/planner/pp1us908",
        tmp.path(),
        cat,
        &good_transport,
        &clock,
    )
    .expect("valid response after prior parse failure");
    assert!(!receipt.from_cache);
    assert_eq!(
        receipt.cache_ttl_secs,
        nem_diablo4_core::MAXROLL_MAX_CACHE_TTL_SECS
    );
    assert_eq!(nem_diablo4_core::count_maxroll_cache_entries(tmp.path()), 1);

    // Advancing past 86_400s expires the capped cache even though server sent 1 year.
    clock.advance(nem_diablo4_core::MAXROLL_MAX_CACHE_TTL_SECS + 1);
    let refreshed = import_maxroll_d4_url_with(
        "https://maxroll.gg/d4/planner/pp1us908",
        tmp.path(),
        cat,
        &good_transport,
        &clock,
    )
    .expect("refetch after capped TTL expiry");
    assert!(!refreshed.from_cache);
    assert_eq!(good_transport.call_count(), 2);

    // SP9: Merging an Endgame-only companion onto an Endgame-only base keeps `is_endgame_only == true`.
    let eg1 =
        parse_maxroll_d4_planner_json(&load_fixture_str("wb6xyg0u"), None, cat).expect("wb6xyg0u");
    let eg2 =
        parse_maxroll_d4_planner_json(&load_fixture_str("wb6xyg0u"), None, cat).expect("wb6xyg0u");
    assert!(eg1.is_endgame_only);
    let merged_eg = merge_companion_build_pack(&eg1, &eg2).expect("endgame + endgame merge");
    assert!(
        merged_eg.is_endgame_only,
        "merging two endgame-only packs with zero leveling profiles must keep is_endgame_only=true"
    );

    // SP11: Post-cap (>70) points must NOT be dropped when Endgame Starter name has a suffix/prefix.
    let mut raw_val: serde_json::Value =
        serde_json::from_str(&load_fixture_str("pp1us908")).expect("parse pp1us908");
    let inner_str = raw_val["data"].as_str().expect("double-encoded data");
    let mut inner: serde_json::Value = serde_json::from_str(inner_str).expect("inner json");
    let profiles = inner["profiles"].as_array_mut().expect("profiles array");
    // Add an endgame profile named "Starter (Torment 1)" with empty skill steps so routed >70 pts must attach to it!
    let mut suffixed_starter = profiles[0].clone();
    suffixed_starter["name"] = serde_json::json!("Starter (Torment 1)");
    suffixed_starter["skills"] = serde_json::json!({});
    profiles.push(suffixed_starter);
    raw_val["data"] = serde_json::Value::String(serde_json::to_string(&inner).unwrap());

    let parsed =
        parse_maxroll_d4_planner_json(&serde_json::to_string(&raw_val).unwrap(), None, cat)
            .expect("parse suffixed starter");
    let starter_eg = parsed
        .profiles
        .iter()
        .find(|p| !p.phase.is_leveling() && p.display_name.to_ascii_lowercase().contains("starter"))
        .expect("suffixed starter endgame profile present");
    assert!(
        starter_eg
            .skill_steps
            .iter()
            .any(|s| s.allocations.len() > 70),
        "points past 70 must be routed into suffixed Endgame Starter profile, got {:?}",
        starter_eg
            .skill_steps
            .iter()
            .map(|s| s.allocations.len())
            .collect::<Vec<_>>()
    );
}
