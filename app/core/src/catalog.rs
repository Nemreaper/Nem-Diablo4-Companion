use std::collections::BTreeMap;
use std::io::Read;
use std::sync::OnceLock;

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::model::{ClassId, SocketEntry, SocketKind};

pub const CATALOG_SCHEMA_VERSION: u32 = 1;

const EMBEDDED_CATALOG_GZ: &[u8] = include_bytes!("../assets/d4_catalog_s16.json.gz");

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("failed to decompress compiled catalog: {0}")]
    Decompress(#[from] std::io::Error),
    #[error("failed to deserialize compiled catalog JSON: {0}")]
    Deserialize(#[from] serde_json::Error),
    #[error("unsupported catalog schema version {found} (supported: {supported})")]
    UnsupportedSchema { found: u32, supported: u32 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledD4Catalog {
    pub catalog_schema_version: u32,
    pub game_data_version: String,
    pub classes: BTreeMap<String, CatalogClass>,
    pub skill_trees: BTreeMap<String, CatalogSkillTree>,
    pub paragon_boards: BTreeMap<String, CatalogParagonBoard>,
    pub paragon_nodes: BTreeMap<String, CatalogParagonNode>,
    pub paragon_glyphs: BTreeMap<String, CatalogGlyph>,
    pub items: BTreeMap<String, CatalogItem>,
    pub affixes_by_nid: BTreeMap<u32, CatalogAffix>,
    pub tempering_recipes: Vec<CatalogTemperingRecipe>,
    pub item_sets: BTreeMap<String, CatalogItemSet>,
    pub mercenaries: BTreeMap<String, CatalogMercenary>,
    pub war_plans: Vec<CatalogWarPlan>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogClass {
    pub id: u8,
    pub name: String,
    pub skill_tree_key: String,
    pub source_tree_key: String,
    pub paragon_boards: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogSkillTree {
    pub id: String,
    pub source_id: String,
    pub nodes: Vec<CatalogSkillNode>,
    pub connections: Vec<CatalogSkillConnection>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogSkillNode {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub reward_id: Option<String>,
    #[serde(default)]
    pub power_id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub max_ranks: u8,
    pub required_level: u8,
    pub is_root: bool,
    #[serde(default)]
    pub group: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogSkillConnection {
    pub from_index: usize,
    pub to_index: usize,
    #[serde(default)]
    pub corners: Vec<(f32, f32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogParagonBoard {
    pub id: String,
    pub name: String,
    pub width: u8,
    pub cells: BTreeMap<u16, String>,
}

impl CatalogParagonBoard {
    pub fn node_at(&self, row: u8, col: u8) -> Option<&str> {
        let width = usize::from(self.width);
        if usize::from(row) >= width || usize::from(col) >= width {
            return None;
        }
        let idx = u16::try_from(usize::from(row) * width + usize::from(col)).ok()?;
        self.cells.get(&idx).map(String::as_str)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogParagonNode {
    pub id: String,
    pub name: String,
    pub rarity: u8,
    pub is_start: bool,
    pub is_gate: bool,
    pub is_socket: bool,
    #[serde(default)]
    pub description: String,
}

impl CatalogParagonNode {
    /// Returns a clean human-readable display name, humanizing raw internal
    /// catalog IDs such as `Generic_Normal_Str` -> `Strength`.
    pub fn display_name(&self) -> String {
        humanize_paragon_node_name(&self.name)
    }
}

/// Converts raw internal Paragon node identifiers (e.g., `Generic_Normal_Str`,
/// `Generic_Magic_CriticalChance`) into clean human-readable labels while
/// preserving already-human catalog names verbatim.
pub fn humanize_paragon_node_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Paragon Node".to_string();
    }
    if !trimmed.contains('_') {
        return trimmed.to_string();
    }

    const PREFIXES: &[&str] = &[
        "Generic_Normal_",
        "Generic_Magic_",
        "Generic_Rare_",
        "Generic_Legendary_",
        "Barbarian_Normal_",
        "Barbarian_Magic_",
        "Barbarian_Rare_",
        "Barbarian_Legendary_",
        "Druid_Normal_",
        "Druid_Magic_",
        "Druid_Rare_",
        "Druid_Legendary_",
        "Necromancer_Normal_",
        "Necromancer_Magic_",
        "Necromancer_Rare_",
        "Necromancer_Legendary_",
        "Paladin_Normal_",
        "Paladin_Magic_",
        "Paladin_Rare_",
        "Paladin_Legendary_",
        "Rogue_Normal_",
        "Rogue_Magic_",
        "Rogue_Rare_",
        "Rogue_Legendary_",
        "Sorcerer_Normal_",
        "Sorcerer_Magic_",
        "Sorcerer_Rare_",
        "Sorcerer_Legendary_",
        "Spiritborn_Normal_",
        "Spiritborn_Magic_",
        "Spiritborn_Rare_",
        "Spiritborn_Legendary_",
        "Warlock_Normal_",
        "Warlock_Magic_",
        "Warlock_Rare_",
        "Warlock_Legendary_",
    ];

    let mut core = trimmed;
    for prefix in PREFIXES {
        if let Some(rest) = core.strip_prefix(prefix) {
            core = rest;
            break;
        }
    }
    if let Some(without_glyph) = core.strip_suffix("_Glyph") {
        core = without_glyph;
    }

    match core {
        "Str" => return "Strength".to_string(),
        "Dex" => return "Dexterity".to_string(),
        "Int" => return "Intelligence".to_string(),
        "Will" | "Wil" => return "Willpower".to_string(),
        "AllStat" | "AllStats" => return "All Stats".to_string(),
        "CDR" => return "Cooldown Reduction".to_string(),
        "MaxLife" => return "Maximum Life".to_string(),
        "CritChance" | "CriticalChance" => return "Critical Strike Chance".to_string(),
        "CritDamage" | "CriticalDamage" => return "Critical Strike Damage".to_string(),
        _ => {}
    }

    let chars: Vec<char> = core.chars().collect();
    let mut out = String::with_capacity(core.len() + 6);
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '_' || ch == '-' {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
            continue;
        }
        let prev = i.checked_sub(1).map(|p| chars[p]);
        let next = chars.get(i + 1).copied();
        let needs_space = if let Some(p) = prev {
            (p.is_ascii_lowercase() && ch.is_ascii_uppercase())
                || (p.is_ascii_uppercase()
                    && ch.is_ascii_uppercase()
                    && next.is_some_and(|n| n.is_ascii_lowercase()))
        } else {
            false
        };
        if needs_space && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push(ch);
    }
    let clean = out.trim();
    if clean.is_empty() {
        "Paragon Node".to_string()
    } else {
        clean.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogGlyph {
    pub id: String,
    pub name: String,
    pub rarity: u8,
    #[serde(default)]
    pub affix_descriptions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogItem {
    pub id: String,
    pub name: String,
    pub item_type: String,
    pub magic_type: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogAffix {
    pub nid: u32,
    pub key: String,
    #[serde(default)]
    pub attribute_name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub aspect_prefix: Option<String>,
    #[serde(default)]
    pub aspect_suffix: Option<String>,
    #[serde(default)]
    pub aspect_desc: Option<String>,
    pub is_aspect: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogTemperingRecipe {
    pub name: String,
    pub group: String,
    pub tiers: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogItemSet {
    pub id: String,
    pub name: String,
    pub bonuses: Vec<CatalogItemSetBonus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogItemSetBonus {
    pub required: u8,
    pub affix_key: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogMercenary {
    pub id: String,
    pub name: String,
    pub tree_id: String,
    pub skills: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogWarPlan {
    pub id: String,
    pub name: String,
    pub tree_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedAffix {
    pub nid: u32,
    pub key: Option<String>,
    pub label: String,
    pub is_fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedAspect {
    pub nid: u32,
    pub key: String,
    pub display_name: String,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub desc: Option<String>,
}

pub fn load_embedded_catalog() -> &'static CompiledD4Catalog {
    static CATALOG: OnceLock<CompiledD4Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        CompiledD4Catalog::from_gzip_bytes(EMBEDDED_CATALOG_GZ)
            .expect("embedded Season 16 catalog asset must be valid")
    })
}

impl CompiledD4Catalog {
    pub fn from_gzip_bytes(bytes: &[u8]) -> Result<Self, CatalogError> {
        let mut decoder = GzDecoder::new(bytes);
        let mut json = Vec::new();
        decoder.read_to_end(&mut json)?;
        let catalog: Self = serde_json::from_slice(&json)?;
        if catalog.catalog_schema_version != CATALOG_SCHEMA_VERSION {
            return Err(CatalogError::UnsupportedSchema {
                found: catalog.catalog_schema_version,
                supported: CATALOG_SCHEMA_VERSION,
            });
        }
        Ok(catalog)
    }

    pub fn game_data_version(&self) -> &str {
        &self.game_data_version
    }

    pub fn class_skill_tree(&self, class: ClassId) -> Option<&CatalogSkillTree> {
        self.skill_trees.get(class.skill_tree_key())
    }

    pub fn mercenary_tree(&self, merc_id: &str) -> Option<&CatalogSkillTree> {
        if let Some(tree) = self.skill_trees.get(merc_id) {
            return Some(tree);
        }
        self.mercenaries
            .get(merc_id)
            .and_then(|merc| self.skill_trees.get(&merc.tree_id))
    }

    pub fn war_plan_tree(&self, plan_id: &str) -> Option<&CatalogSkillTree> {
        if let Some(tree) = self.skill_trees.get(plan_id) {
            return Some(tree);
        }
        self.war_plans
            .iter()
            .find(|wp| wp.id == plan_id || wp.name.eq_ignore_ascii_case(plan_id))
            .and_then(|wp| self.skill_trees.get(&wp.tree_id))
    }

    pub fn paragon_board(&self, board_id: &str) -> Option<&CatalogParagonBoard> {
        self.paragon_boards.get(board_id)
    }

    pub fn paragon_node(&self, node_id: &str) -> Option<&CatalogParagonNode> {
        self.paragon_nodes.get(node_id)
    }

    pub fn paragon_glyph(&self, glyph_id: &str) -> Option<&CatalogGlyph> {
        self.paragon_glyphs.get(glyph_id)
    }

    pub fn resolve_item(&self, item_id: &str) -> Option<&CatalogItem> {
        self.items.get(item_id)
    }

    pub fn resolve_affix(&self, nid: u32, values: &[f64]) -> ResolvedAffix {
        let Some(affix) = self.affixes_by_nid.get(&nid) else {
            return ResolvedAffix {
                nid,
                key: None,
                label: format!("Affix #{nid}"),
                is_fallback: true,
            };
        };

        let raw_template = affix
            .description
            .as_deref()
            .or(affix.aspect_desc.as_deref())
            .or(affix.aspect_suffix.as_deref())
            .or(affix.aspect_prefix.as_deref())
            .or(affix.attribute_name.as_deref())
            .unwrap_or(&affix.key);

        let formatted = format_d4_template(raw_template, values, Some(&affix.key));
        let label = if formatted.is_empty() {
            affix
                .attribute_name
                .clone()
                .unwrap_or_else(|| affix.key.clone())
        } else {
            formatted
        };

        ResolvedAffix {
            nid,
            key: Some(affix.key.clone()),
            label,
            is_fallback: false,
        }
    }

    pub fn resolve_aspect(&self, nid: u32) -> Option<ResolvedAspect> {
        let affix = self.affixes_by_nid.get(&nid)?;
        if !affix.is_aspect
            && affix.aspect_prefix.is_none()
            && affix.aspect_suffix.is_none()
            && affix.aspect_desc.is_none()
        {
            return None;
        }

        let display_name = if let Some(suffix) = affix.aspect_suffix.as_deref() {
            if suffix.to_ascii_lowercase().starts_with("of ") {
                format!("Aspect {suffix}")
            } else {
                suffix.to_string()
            }
        } else if let Some(prefix) = affix.aspect_prefix.as_deref() {
            format!("{prefix} Aspect")
        } else {
            affix.key.clone()
        };

        let desc = affix.aspect_desc.as_deref().map(sanitize_d4_display_text);

        Some(ResolvedAspect {
            nid,
            key: affix.key.clone(),
            display_name,
            prefix: affix.aspect_prefix.clone(),
            suffix: affix.aspect_suffix.clone(),
            desc,
        })
    }

    pub fn resolve_item_set(&self, set_id: &str) -> Option<&CatalogItemSet> {
        self.item_sets.get(set_id)
    }

    pub fn classify_socket(&self, socket_id: &str) -> SocketEntry {
        let kind = if socket_id.starts_with("Gem_") {
            SocketKind::Gem
        } else if socket_id.starts_with("Rune_Condition_") {
            SocketKind::RunewordRitual
        } else if socket_id.starts_with("Rune_Effect_") {
            SocketKind::RunewordInvocation
        } else {
            SocketKind::Unknown
        };

        let display_name = self
            .items
            .get(socket_id)
            .map(|item| item.name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| socket_id.to_string());

        SocketEntry {
            socket_id: socket_id.to_string(),
            display_name,
            kind,
        }
    }
}

/// Strips Diablo IV UI markup tags (`{if:...}`, `{else}`, `{/if}`, `{c_important}`,
/// `{/c}`, `{u}`, `{/u}`, `{b}`, `{/b}`, `{icon:...}`) and unescapes `\[+\]` / `\[x\]`
/// while leaving `{valueN}` template tokens intact for [`format_d4_template`].
pub fn strip_d4_markup(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\'
            && let Some(&next) = chars.peek()
            && (next == '[' || next == ']')
        {
            out.push(next);
            chars.next();
            continue;
        }
        if ch == '{' {
            let mut tag = String::new();
            let mut closed = false;
            for next in chars.by_ref() {
                if next == '}' {
                    closed = true;
                    break;
                }
                tag.push(next);
            }
            if !closed {
                out.push('{');
                out.push_str(&tag);
            } else if !is_d4_markup_tag(&tag) {
                out.push('{');
                out.push_str(&tag);
                out.push('}');
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_d4_markup_tag(tag: &str) -> bool {
    let lower = tag.trim().to_ascii_lowercase();
    lower.starts_with("c_")
        || lower == "/c"
        || lower.starts_with("/c_")
        || lower.starts_with("c:")
        || lower.starts_with("if:")
        || lower == "else"
        || lower == "/if"
        || lower == "u"
        || lower == "/u"
        || lower == "b"
        || lower == "/b"
        || lower.starts_with("icon:")
}

/// Sanitizes any Diablo IV display text (aspect descriptions, unique powers, tooltips,
/// legacy persisted strings) by stripping all `{if:...}`, `{else}`, `{/if}`, `{c_...}`,
/// `{/c}` markup tags and resolving/cleaning `[Affix_Value...|...]` and `{valueN}` tokens.
pub fn sanitize_d4_display_text(input: &str) -> String {
    format_d4_template(input, &[], None)
}

fn split_camel_words(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 6);
    let chars: Vec<char> = raw.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if i > 0
            && ch.is_ascii_uppercase()
            && (chars[i - 1].is_ascii_lowercase()
                || (i + 1 < chars.len() && chars[i + 1].is_ascii_lowercase()))
        {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

fn infer_subject_from_affix_key(key: &str) -> Option<String> {
    let parts: Vec<&str> = key
        .split('_')
        .filter(|seg| !seg.is_empty())
        .filter(|seg| {
            let low = seg.to_ascii_lowercase();
            !(low.starts_with("tier") && low[4..].chars().all(|c| c.is_ascii_digit())
                || matches!(
                    low.as_str(),
                    "greater"
                        | "magiconly"
                        | "rareonly"
                        | "legacy"
                        | "new"
                        | "old"
                        | "x1"
                        | "x2"
                        | "x3"
                ))
        })
        .collect();
    let mut tail = (*parts.last()?).to_string();
    for suffix in [
        "SkillDamage",
        "SkillRanks",
        "Damage",
        "Stacks",
        "Ranks",
        "Bonus",
    ] {
        if let Some(prefix) = tail.strip_suffix(suffix)
            && prefix.len() >= 3
        {
            tail = prefix.to_string();
            break;
        }
    }
    if tail.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let spaced = split_camel_words(&tail);
    let trimmed = spaced.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn format_scaled_number(val: f64, fmt_spec: &str) -> String {
    let is_percent = fmt_spec.contains('%');
    let signed = fmt_spec.contains('~');
    let mult_tag = fmt_spec.contains('x');
    let add_tag = fmt_spec.contains('+') && !fmt_spec.starts_with("+%");
    let number = if (val.fract()).abs() < 1e-6 {
        format!("{:.0}", val)
    } else {
        format!("{:.1}", val)
    };
    let sign_prefix = if signed && val >= 0.0 && !number.starts_with('+') {
        "+"
    } else {
        ""
    };
    let pct_suffix = if is_percent { "%" } else { "" };
    let op_suffix = if mult_tag {
        "[x]"
    } else if add_tag {
        "[+]"
    } else {
        ""
    };
    format!("{sign_prefix}{number}{pct_suffix}{op_suffix}")
}

fn format_d4_template(template: &str, values: &[f64], affix_key: Option<&str>) -> String {
    let stripped = strip_d4_markup(template);
    // Detect templates like `+[{value2}*100|%|] {value1} Damage` or `+{value2} to {value1}`
    // where `{value1}` is a non-numeric subject name and `values` contains only the numeric `{value2}`.
    let bare_value1_subject = stripped.contains("{value1}")
        && !stripped.contains("[{value1}")
        && stripped.contains("{value2}");

    let mut out = String::with_capacity(stripped.len());
    let mut chars = stripped.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '[' {
            let mut token = String::new();
            let mut closed = false;
            for next in chars.by_ref() {
                if next == ']' {
                    closed = true;
                    break;
                }
                token.push(next);
            }
            if !closed {
                out.push('[');
                out.push_str(&token);
                continue;
            }
            if let Some(rendered) = render_value_placeholder(&token, values, bare_value1_subject) {
                out.push_str(&rendered);
            }
        } else {
            out.push(ch);
        }
    }

    // Resolve bare `{value2}` / `{value1}` / `{value}` placeholders outside `[...]`.
    if out.contains("{value") {
        if bare_value1_subject {
            if let Some(v) = values.get(1).or_else(|| values.first()) {
                let num = format_scaled_number(*v, "");
                out = out.replace("{value2}", &num);
            }
            let subject = affix_key
                .and_then(infer_subject_from_affix_key)
                .unwrap_or_default();
            out = out.replace("{value1}", &subject);
        } else {
            if let Some(v) = values.first() {
                let num = format_scaled_number(*v, "");
                out = out.replace("{value1}", &num).replace("{value}", &num);
            }
            if let Some(v) = values.get(1) {
                let num = format_scaled_number(*v, "");
                out = out.replace("{value2}", &num);
            }
            if let Some(v) = values.get(2) {
                let num = format_scaled_number(*v, "");
                out = out.replace("{value3}", &num);
            }
        }
        // Strip any remaining unresolved `{value*}` token cleanly.
        while let Some(start) = out.find("{value") {
            if let Some(end_rel) = out[start..].find('}') {
                out.replace_range(start..start + end_rel + 1, " ");
            } else {
                break;
            }
        }
    }

    // Resolve Blizzard pluralization tokens such as `|4Second:Seconds;`.
    while let Some(start) = out.find("|4") {
        let Some(end_rel) = out[start + 2..].find(';') else {
            break;
        };
        let end = start + 2 + end_rel + 1;
        let body = &out[start + 2..start + 2 + end_rel];
        let replacement = if let Some((singular, plural)) = body.split_once(':') {
            let prev_token = out[..start].split_whitespace().last().unwrap_or("");
            if prev_token == "1" || prev_token == "+1" || prev_token == "1.0" {
                singular.to_string()
            } else {
                plural.to_string()
            }
        } else {
            body.to_string()
        };
        out.replace_range(start..end, &replacement);
    }

    // Collapse repeated whitespace and tidy space before punctuation.
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .replace(" .", ".")
        .replace(" ,", ",")
        .replace(" ;", ";")
}

fn eval_affix_formula(expr: &str, values: &[f64]) -> Option<f64> {
    let clean = expr
        .trim()
        .strip_prefix("Floor(")
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(expr.trim());

    // Reject complex weapon/power formulas that cannot be evaluated from simple affix roll values.
    if clean.contains('+') || clean.contains('(') || clean.contains(')') {
        return None;
    }

    let mut factor = 1.0_f64;
    let mut val_idx: Option<usize> = None;

    for raw_part in clean.split('*') {
        let mut div_iter = raw_part.split('/');
        let num_part = div_iter.next()?.trim();
        if let Some(idx) = match num_part {
            "Affix_Value_1" | "Affix_Flat_Value_1" => Some(0usize),
            "Affix_Value_2" | "Affix_Flat_Value_2" => Some(1usize),
            "Affix_Value_3" | "Affix_Flat_Value_3" => Some(2usize),
            _ => None,
        } {
            val_idx = Some(idx);
        } else if let Ok(c) = num_part.parse::<f64>() {
            factor *= c;
        } else {
            return None;
        }

        for denom_str in div_iter {
            let d = denom_str.trim().parse::<f64>().ok()?;
            if d.abs() < f64::EPSILON {
                return None;
            }
            factor /= d;
        }
    }

    let raw_val = *values.get(val_idx?)?;
    let mut result = raw_val * factor;
    if expr.trim().starts_with("Floor(") {
        result = result.floor();
    }
    Some(result)
}

fn render_value_placeholder(
    token: &str,
    values: &[f64],
    bare_value1_subject: bool,
) -> Option<String> {
    if token == "+" || token == "x" {
        return Some(format!("[{token}]"));
    }

    let mut parts = token.split('|');
    let expr = parts.next()?.trim();
    let fmt_spec_opt = parts.next();

    // Non-formula literal bracket text without `|`: keep as-is unless it's an Affix_ token.
    let Some(fmt_spec) = fmt_spec_opt else {
        if expr.contains("Affix_") || expr.contains("{value") {
            return None;
        }
        return Some(format!("[{token}]"));
    };

    if expr.contains("{value") {
        let raw_val = if expr.contains("{value3}") {
            *values.get(2)?
        } else if expr.contains("{value2}") {
            if bare_value1_subject {
                *values.get(1).or_else(|| values.first())?
            } else {
                *values.get(1)?
            }
        } else {
            *values.first()?
        };

        let scaled = if expr.contains("*100") {
            raw_val * 100.0
        } else {
            raw_val
        };
        return Some(format_scaled_number(scaled, fmt_spec));
    }

    // D4 prose/unique/aspect bracketed formula token `[Affix_Value_1*100|1%x|]` / `[...|...|]`.
    if let Some(val) = eval_affix_formula(expr, values) {
        return Some(format_scaled_number(val, fmt_spec));
    }

    // No roll value available (e.g. Codex Aspect catalog description): emit a clean
    // non-markup placeholder (`#%`, `#%[x]`, or `#`) so prose stays grammatical with zero
    // raw `[Affix_Value...]` or `X ` artifacts.
    let is_percent = fmt_spec.contains('%');
    let mult_tag = fmt_spec.contains('x');
    let add_tag = fmt_spec.contains('+') && !fmt_spec.starts_with("+%");
    let suffix = if mult_tag {
        "[x]"
    } else if add_tag {
        "[+]"
    } else {
        ""
    };
    if is_percent {
        Some(format!("#%{suffix}"))
    } else {
        Some(format!("#{suffix}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_catalog_meets_all_minimum_season16_entity_counts_and_caches_once() {
        let cat_a = load_embedded_catalog();
        let cat_b = load_embedded_catalog();
        assert!(
            std::ptr::eq(cat_a, cat_b),
            "OnceLock must return same instance"
        );

        assert_eq!(cat_a.catalog_schema_version, CATALOG_SCHEMA_VERSION);
        assert_eq!(cat_a.game_data_version(), "3.2.1.73552");
        assert!(cat_a.classes.len() >= 8);
        assert!(cat_a.skill_trees.len() >= 19);
        assert!(cat_a.paragon_boards.len() >= 80);
        assert!(cat_a.paragon_nodes.len() >= 566);
        assert!(cat_a.paragon_glyphs.len() >= 161);
        assert!(cat_a.items.len() >= 12_195);
        assert!(cat_a.affixes_by_nid.len() >= 6_380);
        assert!(cat_a.tempering_recipes.len() >= 187);
        assert!(cat_a.item_sets.len() >= 45);
        assert!(cat_a.mercenaries.len() >= 4);
        assert!(cat_a.war_plans.len() >= 7);

        for board in cat_a.paragon_boards.values() {
            assert_eq!(board.width, 21, "board {} must be 21x21", board.id);
        }
    }

    #[test]
    fn resolves_all_eight_classes_including_paladin_new_and_warlock_skill_trees() {
        let cat = load_embedded_catalog();
        for class in ClassId::ALL {
            let tree = cat
                .class_skill_tree(class)
                .unwrap_or_else(|| panic!("missing tree for {class:?}"));
            assert!(!tree.nodes.is_empty());
        }

        let paladin = cat
            .class_skill_tree(ClassId::Paladin)
            .expect("paladin tree");
        assert_eq!(paladin.source_id, "Paladin_NEW");
        let advance = paladin
            .nodes
            .iter()
            .find(|n| n.reward_id.as_deref() == Some("Paladin_Unlock_Advance"))
            .expect("Paladin_Unlock_Advance node");
        assert_eq!(advance.name, "Advance");

        let warlock = cat
            .class_skill_tree(ClassId::Warlock)
            .expect("warlock tree");
        let sigil = warlock
            .nodes
            .iter()
            .find(|n| n.reward_id.as_deref() == Some("Warlock_Sigil_Abyss_Upgrade1"))
            .expect("Warlock_Sigil_Abyss_Upgrade1 node");
        assert_eq!(sigil.name, "Sigil of Subversion");

        let rogue = cat.class_skill_tree(ClassId::Rogue).expect("rogue tree");
        let flurry = rogue
            .nodes
            .iter()
            .find(|n| n.reward_id.as_deref() == Some("Rogue_Unlock_Flurry"))
            .expect("Rogue_Unlock_Flurry node");
        assert_eq!(flurry.name, "Flurry");

        assert!(cat.mercenary_tree("MercenaryClass_ShieldBearer").is_some());
        assert!(cat.mercenary_tree("Mercenary_ShieldBearer").is_some());
        assert!(cat.war_plan_tree("Warplans_Whispers").is_some());
    }

    #[test]
    fn resolves_affixes_aspects_paragon_items_sets_and_unknown_fallbacks() {
        let cat = load_embedded_catalog();

        // S04_CooldownReductionCDR (nid 1829560)
        let cdr = cat.resolve_affix(1_829_560, &[0.08]);
        assert!(!cdr.is_fallback);
        assert_eq!(cdr.key.as_deref(), Some("S04_CooldownReductionCDR"));
        assert_eq!(cdr.label, "8% Cooldown Reduction");

        let cdr_no_val = cat.resolve_affix(1_829_560, &[]);
        assert!(!cdr_no_val.is_fallback);
        assert_eq!(cdr_no_val.label, "Cooldown Reduction");

        // S04_CoreStat_Strength (nid 1829570)
        let str_affix = cat.resolve_affix(1_829_570, &[90.0]);
        assert!(!str_affix.is_fallback);
        assert_eq!(str_affix.label, "+90 Strength");

        // Aspects: legendary_paladin_008_x2 (nid 2617264) and legendary_generic_009 (nid 578708)
        let bulwark = cat.resolve_aspect(2_617_264).expect("paladin aspect");
        assert_eq!(bulwark.prefix.as_deref(), Some("Bulwark's"));
        assert_eq!(bulwark.display_name, "Bulwark's Aspect");
        assert!(bulwark.desc.as_deref().unwrap_or("").contains("Block"));

        let might = cat.resolve_aspect(578_708).expect("generic might aspect");
        assert_eq!(might.suffix.as_deref(), Some("of Might"));
        assert_eq!(might.display_name, "Aspect of Might");
        assert!(
            might
                .desc
                .as_deref()
                .unwrap_or("")
                .contains("Damage Reduction")
        );

        // Paragon node, glyph, and Talisman item set
        assert_eq!(
            cat.paragon_node("Barbarian_Rare_005")
                .map(|n| n.name.as_str()),
            Some("Butcher")
        );
        assert_eq!(
            cat.paragon_glyph("Rare_001_Intelligence_Main")
                .map(|g| g.name.as_str()),
            Some("Enchanter")
        );
        assert_eq!(
            cat.resolve_item_set("Talisman_Sorc_02")
                .map(|s| s.name.as_str()),
            Some("Breath of the Frozen Sea")
        );

        // Graceful fallbacks on unknown IDs (never panics)
        let unknown_affix = cat.resolve_affix(999_999_999, &[]);
        assert!(unknown_affix.is_fallback);
        assert_eq!(unknown_affix.label, "Affix #999999999");
        assert!(cat.resolve_aspect(999_999_999).is_none());
        assert!(cat.resolve_item("DoesNotExist_Item").is_none());
        assert!(cat.paragon_board("DoesNotExist_Board").is_none());
        assert!(cat.paragon_node("DoesNotExist_Node").is_none());
        assert!(cat.paragon_glyph("DoesNotExist_Glyph").is_none());
        assert!(cat.resolve_item_set("DoesNotExist_Set").is_none());
    }

    #[test]
    fn classifies_gems_runeword_rituals_invocations_and_unknown_sockets() {
        let cat = load_embedded_catalog();

        let gem = cat.classify_socket("Gem_Ruby_07");
        assert_eq!(gem.kind, SocketKind::Gem);
        assert!(!gem.display_name.is_empty());

        let ritual = cat.classify_socket("Rune_Condition_OnEvade");
        assert_eq!(ritual.kind, SocketKind::RunewordRitual);
        assert_eq!(ritual.display_name, "Cem");

        let invocation = cat.classify_socket("Rune_Effect_GainResource");
        assert_eq!(invocation.kind, SocketKind::RunewordInvocation);
        assert_eq!(invocation.display_name, "Lum");

        let unknown = cat.classify_socket("Mystery_Socket_999");
        assert_eq!(unknown.kind, SocketKind::Unknown);
        assert_eq!(unknown.display_name, "Mystery_Socket_999");
    }

    #[test]
    fn humanizes_generic_normal_and_magic_paragon_node_ids() {
        assert_eq!(humanize_paragon_node_name("Generic_Normal_Str"), "Strength");
        assert_eq!(
            humanize_paragon_node_name("Generic_Normal_Dex"),
            "Dexterity"
        );
        assert_eq!(
            humanize_paragon_node_name("Generic_Normal_Int"),
            "Intelligence"
        );
        assert_eq!(
            humanize_paragon_node_name("Generic_Normal_Will"),
            "Willpower"
        );
        assert_eq!(
            humanize_paragon_node_name("Generic_Normal_AllStat"),
            "All Stats"
        );
        assert_eq!(
            humanize_paragon_node_name("Generic_Magic_CriticalChance"),
            "Critical Strike Chance"
        );
        assert_eq!(
            humanize_paragon_node_name("Generic_Magic_CCDurationReduction"),
            "CC Duration Reduction"
        );
        assert_eq!(humanize_paragon_node_name("Butcher"), "Butcher");

        let cat = load_embedded_catalog();
        for node in cat.paragon_nodes.values() {
            let display = node.display_name();
            assert!(
                !display.contains("Generic_Normal_") && !display.contains("Generic_Magic_"),
                "catalog node '{}' failed to humanize: '{}'",
                node.id,
                display
            );
        }
    }

    #[test]
    fn sp4_sanitizes_d4_conditional_and_bracketed_affix_markup_and_resolves_subject_affixes() {
        let cat = load_embedded_catalog();

        // Mythic conditional + bracketed Affix_Value formulas with values
        let blessed = cat.resolve_affix(2_420_789, &[1.0, 0.2]);
        assert!(!blessed.label.contains("{if:"));
        assert!(!blessed.label.contains("{else}"));
        assert!(!blessed.label.contains("{/if}"));
        assert!(!blessed.label.contains("{c_"));
        assert!(!blessed.label.contains("[Affix_Value"));
        assert!(
            blessed.label.contains("100%[x]") && blessed.label.contains("20%"),
            "unexpected resolved mythic power: {}",
            blessed.label
        );

        // Unvalued aspect description resolves without raw markup tokens
        let aspect = cat.resolve_aspect(2_617_264).expect("bulwark aspect");
        let desc = aspect.desc.expect("aspect desc");
        assert!(!desc.contains("[Affix_Value"));
        assert!(!desc.contains("{if:"));
        assert!(!desc.contains("{c_"));
        assert!(!desc.contains("\\["));

        // Tempered affix with `{value1}` subject + `{value2}` numeric roll
        let holy_dmg = cat.resolve_affix(2_634_630, &[0.4]);
        assert_eq!(holy_dmg.label, "+40% Holy Damage");

        // Skill rank bonus with bare `{value2}` + `{value1}` subject
        let fanat = cat.resolve_affix(2_497_211, &[2.0]);
        assert_eq!(fanat.label, "+2 to Fanaticism Aura");

        // Standalone sanitizer handles raw D4 strings cleanly
        let cleaned = sanitize_d4_display_text(
            "{if:IsMythic}{/if}Deal {if:IsMythic}{else}{/if}[Affix_Value_1|%x|] increased damage.{if:IsMythic}{/if}",
        );
        assert!(!cleaned.contains("{if:"));
        assert!(!cleaned.contains("{else}"));
        assert!(!cleaned.contains("{/if}"));
        assert!(!cleaned.contains("[Affix_Value"));
        assert!(!cleaned.contains("  "));
    }
}
