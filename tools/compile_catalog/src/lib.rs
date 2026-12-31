use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;

use flate2::{Compression, GzBuilder};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

pub const CATALOG_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum CompileError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse/serialize error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid Maxroll dataset: {0}")]
    InvalidInput(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileReport {
    pub game_data_version: String,
    pub gzip_bytes: usize,
    pub class_count: usize,
    pub skill_tree_count: usize,
    pub paragon_board_count: usize,
    pub paragon_node_count: usize,
    pub paragon_glyph_count: usize,
    pub item_count: usize,
    pub affix_count: usize,
    pub tempering_recipe_count: usize,
    pub item_set_count: usize,
    pub mercenary_count: usize,
    pub war_plan_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputCatalog {
    catalog_schema_version: u32,
    game_data_version: String,
    classes: BTreeMap<String, OutputClass>,
    skill_trees: BTreeMap<String, OutputSkillTree>,
    paragon_boards: BTreeMap<String, OutputParagonBoard>,
    paragon_nodes: BTreeMap<String, OutputParagonNode>,
    paragon_glyphs: BTreeMap<String, OutputGlyph>,
    items: BTreeMap<String, OutputItem>,
    affixes_by_nid: BTreeMap<u32, OutputAffix>,
    tempering_recipes: Vec<OutputTemperingRecipe>,
    item_sets: BTreeMap<String, OutputItemSet>,
    mercenaries: BTreeMap<String, OutputMercenary>,
    war_plans: Vec<OutputWarPlan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputClass {
    id: u8,
    name: String,
    skill_tree_key: String,
    source_tree_key: String,
    paragon_boards: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputSkillTree {
    id: String,
    source_id: String,
    nodes: Vec<OutputSkillNode>,
    connections: Vec<OutputSkillConnection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputSkillNode {
    id: u32,
    x: f32,
    y: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    reward_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    power_id: Option<String>,
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    description: String,
    max_ranks: u8,
    required_level: u8,
    is_root: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    group: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputSkillConnection {
    from_index: usize,
    to_index: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    corners: Vec<(f32, f32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputParagonBoard {
    id: String,
    name: String,
    width: u8,
    cells: BTreeMap<u16, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputParagonNode {
    id: String,
    name: String,
    rarity: u8,
    is_start: bool,
    is_gate: bool,
    is_socket: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputGlyph {
    id: String,
    name: String,
    rarity: u8,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    affix_descriptions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputItem {
    id: String,
    name: String,
    item_type: String,
    magic_type: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputAffix {
    nid: u32,
    key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    attribute_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    aspect_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    aspect_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    aspect_desc: Option<String>,
    is_aspect: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputTemperingRecipe {
    name: String,
    group: String,
    tiers: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputItemSet {
    id: String,
    name: String,
    bonuses: Vec<OutputItemSetBonus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputItemSetBonus {
    required: u8,
    affix_key: String,
    description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputMercenary {
    id: String,
    name: String,
    tree_id: String,
    skills: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutputWarPlan {
    id: String,
    name: String,
    tree_id: String,
}

fn canonical_tree_key(raw: &str) -> String {
    if raw == "Paladin_NEW" {
        "Paladin".to_string()
    } else {
        raw.to_string()
    }
}

fn get_obj<'a>(value: &'a Value, key: &str) -> Option<&'a serde_json::Map<String, Value>> {
    value.get(key).and_then(Value::as_object)
}

fn get_arr<'a>(value: &'a Value, key: &str) -> Option<&'a Vec<Value>> {
    value.get(key).and_then(Value::as_array)
}

fn get_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn resolve_attr_description(
    attr_id: i64,
    attributes_min: &serde_json::Map<String, Value>,
    attr_descs_enus: &serde_json::Map<String, Value>,
) -> (Option<String>, Option<String>) {
    let key = attr_id.to_string();
    let attr_name = attributes_min
        .get(&key)
        .and_then(|a| get_str(a, "name"))
        .map(str::to_string);
    let desc = attr_name
        .as_deref()
        .and_then(|name| attr_descs_enus.get(name))
        .and_then(Value::as_str)
        .map(str::to_string);
    (attr_name, desc)
}

/// Compiles Maxroll `data.min.json` and `data.enus.json` bytes into a deterministic,
/// byte-identical gzipped Season 16 catalog.
pub fn compile_to_gzip_bytes(
    min_json: &[u8],
    enus_json: &[u8],
) -> Result<(Vec<u8>, CompileReport), CompileError> {
    let min_val: Value = serde_json::from_slice(min_json)?;
    let enus_val: Value = serde_json::from_slice(enus_json)?;

    let game_data_version = get_str(&min_val, "version")
        .unwrap_or("unknown")
        .to_string();

    let empty_map = serde_json::Map::new();
    let empty_vec = Vec::new();

    let classes_min = get_obj(&min_val, "classes")
        .ok_or_else(|| CompileError::InvalidInput("missing classes object".into()))?;
    let classes_enus = get_obj(&enus_val, "classes").unwrap_or(&empty_map);
    let skill_trees_min = get_obj(&min_val, "skillTrees")
        .ok_or_else(|| CompileError::InvalidInput("missing skillTrees object".into()))?;
    let rewards_min = get_obj(&min_val, "skillTreeRewards").unwrap_or(&empty_map);
    let skills_enus = get_obj(&enus_val, "skills").unwrap_or(&empty_map);
    let attributes_min = get_obj(&min_val, "attributes").unwrap_or(&empty_map);
    let attr_descs_enus = get_obj(&enus_val, "attributeDescriptions").unwrap_or(&empty_map);

    // 1. Classes
    let mut classes = BTreeMap::new();
    for (id_str, c_val) in classes_min {
        let id = id_str.parse::<u8>().map_err(|_| {
            CompileError::InvalidInput(format!("non-numeric class index: {id_str}"))
        })?;
        let name = get_str(c_val, "name")
            .or_else(|| {
                classes_enus
                    .get(id_str)
                    .and_then(|v| get_str(v, "nameMale"))
            })
            .ok_or_else(|| CompileError::InvalidInput(format!("missing class name for {id_str}")))?
            .to_string();
        let source_tree_key = get_str(c_val, "tree").unwrap_or(&name).to_string();
        let skill_tree_key = canonical_tree_key(&source_tree_key);
        let paragon_boards = get_arr(c_val, "paragonBoards")
            .unwrap_or(&empty_vec)
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();

        classes.insert(
            name.clone(),
            OutputClass {
                id,
                name,
                skill_tree_key,
                source_tree_key,
                paragon_boards,
            },
        );
    }

    // 2. Skill Trees (8 classes + 4 mercenaries + 7 war plans = 19)
    let mut skill_trees = BTreeMap::new();
    for (raw_tree_key, t_val) in skill_trees_min {
        let canonical_key = canonical_tree_key(raw_tree_key);
        let raw_nodes = get_arr(t_val, "nodes").unwrap_or(&empty_vec);
        let mut nodes = Vec::with_capacity(raw_nodes.len());

        for n_val in raw_nodes {
            let id = n_val
                .get("id")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0);
            let pos = n_val.get("pos");
            let x = pos
                .and_then(|p| p.get("x"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32;
            let y = pos
                .and_then(|p| p.get("y"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32;
            let reward_id = get_str(n_val, "rewardId").map(str::to_string);
            let is_root = n_val.get("root").is_some();
            let required_level = n_val
                .get("requiredLevel")
                .and_then(Value::as_u64)
                .and_then(|v| u8::try_from(v).ok())
                .unwrap_or(1);
            let group = n_val
                .get("group")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok());

            let reward_obj = reward_id.as_deref().and_then(|rid| rewards_min.get(rid));
            let power_id = reward_obj
                .and_then(|r| get_str(r, "power"))
                .map(str::to_string);
            let max_ranks = reward_obj
                .and_then(|r| r.get("ranks"))
                .and_then(Value::as_u64)
                .and_then(|v| u8::try_from(v).ok())
                .unwrap_or(if reward_id.is_some() { 1 } else { 0 });

            let skill_obj = power_id.as_deref().and_then(|pid| skills_enus.get(pid));
            let name = skill_obj
                .and_then(|s| get_str(s, "name"))
                .or(reward_id.as_deref())
                .or(power_id.as_deref())
                .unwrap_or(if is_root { "Hub" } else { "Node" })
                .to_string();
            let description = skill_obj
                .and_then(|s| get_str(s, "desc"))
                .unwrap_or("")
                .to_string();

            nodes.push(OutputSkillNode {
                id,
                x,
                y,
                reward_id,
                power_id,
                name,
                description,
                max_ranks,
                required_level,
                is_root,
                group,
            });
        }

        let raw_conns = get_arr(t_val, "connections").unwrap_or(&empty_vec);
        let mut connections = Vec::with_capacity(raw_conns.len());
        for c_val in raw_conns {
            let from_index = c_val
                .get("node1")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(0);
            let to_index = c_val
                .get("node2")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(0);
            let corners = get_arr(c_val, "corners")
                .unwrap_or(&empty_vec)
                .iter()
                .filter_map(|pt| {
                    let cx = pt.get("x").and_then(Value::as_f64)? as f32;
                    let cy = pt.get("y").and_then(Value::as_f64)? as f32;
                    Some((cx, cy))
                })
                .collect();
            connections.push(OutputSkillConnection {
                from_index,
                to_index,
                corners,
            });
        }

        skill_trees.insert(
            canonical_key.clone(),
            OutputSkillTree {
                id: canonical_key,
                source_id: raw_tree_key.clone(),
                nodes,
                connections,
            },
        );
    }

    // 3. Paragon Boards (80 x 21x21)
    let boards_min = get_obj(&min_val, "paragonBoards")
        .ok_or_else(|| CompileError::InvalidInput("missing paragonBoards object".into()))?;
    let boards_enus = get_obj(&enus_val, "paragonBoards").unwrap_or(&empty_map);
    let mut paragon_boards = BTreeMap::new();
    for (board_id, b_val) in boards_min {
        let width = b_val
            .get("width")
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(21);
        let name = boards_enus
            .get(board_id)
            .and_then(|v| get_str(v, "name"))
            .unwrap_or(board_id)
            .to_string();
        let mut cells = BTreeMap::new();
        if let Some(arr) = get_arr(b_val, "nodes") {
            for (idx, cell) in arr.iter().enumerate() {
                if let Some(node_id) = cell.as_str()
                    && let Ok(cell_idx) = u16::try_from(idx)
                {
                    cells.insert(cell_idx, node_id.to_string());
                }
            }
        }
        paragon_boards.insert(
            board_id.clone(),
            OutputParagonBoard {
                id: board_id.clone(),
                name,
                width,
                cells,
            },
        );
    }

    // 4. Paragon Nodes (566)
    let pnodes_min = get_obj(&min_val, "paragonNodes")
        .ok_or_else(|| CompileError::InvalidInput("missing paragonNodes object".into()))?;
    let pnodes_enus = get_obj(&enus_val, "paragonNodes").unwrap_or(&empty_map);
    let mut paragon_nodes = BTreeMap::new();
    for (node_id, n_val) in pnodes_min {
        let rarity = n_val
            .get("rarity")
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(0);
        let is_start = n_val.get("start").and_then(Value::as_bool).unwrap_or(false);
        let is_gate = n_val.get("gate").and_then(Value::as_bool).unwrap_or(false);
        let is_socket = n_val
            .get("socket")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let name = pnodes_enus
            .get(node_id)
            .and_then(|v| get_str(v, "name"))
            .map(str::to_string)
            .unwrap_or_else(|| {
                if is_start {
                    "Start".to_string()
                } else if is_gate {
                    "Board Attachment Gate".to_string()
                } else if is_socket {
                    "Glyph Socket".to_string()
                } else {
                    node_id.clone()
                }
            });

        let description = if let Some(power) = get_str(n_val, "power") {
            skills_enus
                .get(power)
                .and_then(|s| get_str(s, "desc"))
                .unwrap_or("")
                .to_string()
        } else {
            let mut attr_lines = Vec::new();
            for attr in get_arr(n_val, "attributes").unwrap_or(&empty_vec) {
                if let Some(aid) = attr.get("id").and_then(Value::as_i64) {
                    let (aname, adesc) =
                        resolve_attr_description(aid, attributes_min, attr_descs_enus);
                    if let Some(d) = adesc.or(aname) {
                        attr_lines.push(d);
                    }
                }
            }
            attr_lines.join("; ")
        };

        paragon_nodes.insert(
            node_id.clone(),
            OutputParagonNode {
                id: node_id.clone(),
                name,
                rarity,
                is_start,
                is_gate,
                is_socket,
                description,
            },
        );
    }

    // 5. Paragon Glyphs (161)
    let glyphs_min = get_obj(&min_val, "paragonGlyphs")
        .ok_or_else(|| CompileError::InvalidInput("missing paragonGlyphs object".into()))?;
    let glyphs_enus = get_obj(&enus_val, "paragonGlyphs").unwrap_or(&empty_map);
    let glyph_affixes_min = get_obj(&min_val, "paragonGlyphAffixes").unwrap_or(&empty_map);
    let glyph_affixes_enus = get_obj(&enus_val, "paragonGlyphAffixes").unwrap_or(&empty_map);
    let mut paragon_glyphs = BTreeMap::new();
    for (glyph_id, g_val) in glyphs_min {
        let name = glyphs_enus
            .get(glyph_id)
            .and_then(|v| get_str(v, "name"))
            .unwrap_or(glyph_id)
            .to_string();
        let rarity = g_val
            .get("rarity")
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(0);
        let mut affix_descriptions = Vec::new();
        for aff in get_arr(g_val, "affixes").unwrap_or(&empty_vec) {
            if let Some(aff_key) = aff.as_str() {
                let desc = glyph_affixes_enus
                    .get(aff_key)
                    .and_then(|v| get_str(v, "desc"))
                    .or_else(|| {
                        glyph_affixes_min
                            .get(aff_key)
                            .and_then(|v| get_str(v, "power"))
                            .and_then(|p| skills_enus.get(p))
                            .and_then(|s| get_str(s, "desc"))
                    });
                if let Some(text) = desc {
                    affix_descriptions.push(text.to_string());
                }
            }
        }
        paragon_glyphs.insert(
            glyph_id.clone(),
            OutputGlyph {
                id: glyph_id.clone(),
                name,
                rarity,
                affix_descriptions,
            },
        );
    }

    // 6. Items (12,195)
    let items_min = get_obj(&min_val, "items")
        .ok_or_else(|| CompileError::InvalidInput("missing items object".into()))?;
    let items_enus = get_obj(&enus_val, "items").unwrap_or(&empty_map);
    let mut items = BTreeMap::new();
    for (item_id, i_val) in items_min {
        let name = items_enus
            .get(item_id)
            .and_then(|v| get_str(v, "name"))
            .unwrap_or(item_id)
            .to_string();
        let item_type = get_str(i_val, "type").unwrap_or("").to_string();
        let magic_type = i_val
            .get("magicType")
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(0);
        items.insert(
            item_id.clone(),
            OutputItem {
                id: item_id.clone(),
                name,
                item_type,
                magic_type,
            },
        );
    }

    // 7. Affixes indexed by numeric nid (6,380)
    let affixes_min = get_obj(&min_val, "affixes")
        .ok_or_else(|| CompileError::InvalidInput("missing affixes object".into()))?;
    let affixes_enus = get_obj(&enus_val, "affixes").unwrap_or(&empty_map);
    let mut affixes_by_nid = BTreeMap::new();
    for (affix_key, a_val) in affixes_min {
        let nid = a_val
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| {
                CompileError::InvalidInput(format!("affix {affix_key} missing numeric id"))
            })?;

        let mut attribute_name = None;
        let mut description = None;
        for attr in get_arr(a_val, "attributes").unwrap_or(&empty_vec) {
            if let Some(aid) = attr.get("id").and_then(Value::as_i64) {
                let (aname, adesc) = resolve_attr_description(aid, attributes_min, attr_descs_enus);
                if attribute_name.is_none() {
                    attribute_name = aname;
                }
                if adesc.is_some() {
                    description = adesc;
                    break;
                }
            }
        }

        let enus_obj = affixes_enus.get(affix_key);
        let aspect_prefix = enus_obj
            .and_then(|v| get_str(v, "prefix"))
            .map(str::to_string);
        let aspect_suffix = enus_obj
            .and_then(|v| get_str(v, "suffix"))
            .map(str::to_string);
        let aspect_desc = enus_obj
            .and_then(|v| get_str(v, "desc"))
            .map(str::to_string);
        let is_aspect =
            a_val.get("magicType").and_then(Value::as_u64) == Some(1) || aspect_desc.is_some();

        affixes_by_nid.insert(
            nid,
            OutputAffix {
                nid,
                key: affix_key.clone(),
                attribute_name,
                description,
                aspect_prefix,
                aspect_suffix,
                aspect_desc,
                is_aspect,
            },
        );
    }

    // 8. Tempering Recipes (187)
    let tempering_min = get_arr(&min_val, "temperingRecipes")
        .ok_or_else(|| CompileError::InvalidInput("missing temperingRecipes array".into()))?;
    let tempering_enus = get_arr(&enus_val, "temperingRecipes").unwrap_or(&empty_vec);
    let mut tempering_recipes = Vec::with_capacity(tempering_min.len());
    for (idx, t_val) in tempering_min.iter().enumerate() {
        let name = tempering_enus
            .get(idx)
            .and_then(|v| get_str(v, "name"))
            .map(str::to_string)
            .unwrap_or_else(|| format!("Tempering Recipe #{idx}"));
        let group = get_str(t_val, "group").unwrap_or("").to_string();
        let tiers = get_arr(t_val, "tiers")
            .unwrap_or(&empty_vec)
            .iter()
            .map(|tier| {
                tier.as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect();
        tempering_recipes.push(OutputTemperingRecipe { name, group, tiers });
    }

    // 9. Talisman Item Sets (45)
    let sets_min = get_obj(&min_val, "itemSets")
        .ok_or_else(|| CompileError::InvalidInput("missing itemSets object".into()))?;
    let sets_enus = get_obj(&enus_val, "itemSets").unwrap_or(&empty_map);
    let mut item_sets = BTreeMap::new();
    for (set_id, s_val) in sets_min {
        let name = sets_enus
            .get(set_id)
            .and_then(|v| get_str(v, "name"))
            .unwrap_or(set_id)
            .to_string();
        let bonuses = get_arr(s_val, "bonuses")
            .unwrap_or(&empty_vec)
            .iter()
            .filter_map(|b| {
                let required = b.get("required").and_then(Value::as_u64)?;
                let required = u8::try_from(required).ok()?;
                let affix_key = get_str(b, "affix")?.to_string();
                let description = affixes_enus
                    .get(&affix_key)
                    .and_then(|v| get_str(v, "desc"))
                    .unwrap_or("")
                    .to_string();
                Some(OutputItemSetBonus {
                    required,
                    affix_key,
                    description,
                })
            })
            .collect();
        item_sets.insert(
            set_id.clone(),
            OutputItemSet {
                id: set_id.clone(),
                name,
                bonuses,
            },
        );
    }

    // 10. Mercenaries (4)
    let mercs_min = get_obj(&min_val, "mercenaries")
        .ok_or_else(|| CompileError::InvalidInput("missing mercenaries object".into()))?;
    let mercs_enus = get_obj(&enus_val, "mercenaries").unwrap_or(&empty_map);
    let mut mercenaries = BTreeMap::new();
    for (merc_id, m_val) in mercs_min {
        let name = mercs_enus
            .get(merc_id)
            .and_then(|v| get_str(v, "name"))
            .unwrap_or(merc_id)
            .to_string();
        let tree_id = get_str(m_val, "tree").unwrap_or("").to_string();
        let skills = get_arr(m_val, "skills")
            .unwrap_or(&empty_vec)
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        mercenaries.insert(
            merc_id.clone(),
            OutputMercenary {
                id: merc_id.clone(),
                name,
                tree_id,
                skills,
            },
        );
    }

    // 11. War Plans (7)
    let wp_min = get_arr(&min_val, "warPlans")
        .ok_or_else(|| CompileError::InvalidInput("missing warPlans array".into()))?;
    let wp_enus = get_arr(&enus_val, "warPlans").unwrap_or(&empty_vec);
    let mut war_plans = Vec::with_capacity(wp_min.len());
    for (idx, w_val) in wp_min.iter().enumerate() {
        let tree_id = get_str(w_val, "tree")
            .map(str::to_string)
            .unwrap_or_else(|| format!("Warplans_{idx}"));
        let name = wp_enus
            .get(idx)
            .and_then(|v| get_str(v, "name"))
            .map(str::to_string)
            .unwrap_or_else(|| tree_id.clone());
        war_plans.push(OutputWarPlan {
            id: tree_id.clone(),
            name,
            tree_id,
        });
    }

    let catalog = OutputCatalog {
        catalog_schema_version: CATALOG_SCHEMA_VERSION,
        game_data_version: game_data_version.clone(),
        classes,
        skill_trees,
        paragon_boards,
        paragon_nodes,
        paragon_glyphs,
        items,
        affixes_by_nid,
        tempering_recipes,
        item_sets,
        mercenaries,
        war_plans,
    };

    let json_bytes = serde_json::to_vec(&catalog)?;
    // Deterministic gzip header: zero mtime, fixed Unix OS byte (3), no filename.
    let mut encoder = GzBuilder::new()
        .mtime(0)
        .operating_system(3)
        .write(Vec::new(), Compression::best());
    encoder.write_all(&json_bytes)?;
    let gzip_bytes = encoder.finish()?;

    let report = CompileReport {
        game_data_version,
        gzip_bytes: gzip_bytes.len(),
        class_count: catalog.classes.len(),
        skill_tree_count: catalog.skill_trees.len(),
        paragon_board_count: catalog.paragon_boards.len(),
        paragon_node_count: catalog.paragon_nodes.len(),
        paragon_glyph_count: catalog.paragon_glyphs.len(),
        item_count: catalog.items.len(),
        affix_count: catalog.affixes_by_nid.len(),
        tempering_recipe_count: catalog.tempering_recipes.len(),
        item_set_count: catalog.item_sets.len(),
        mercenary_count: catalog.mercenaries.len(),
        war_plan_count: catalog.war_plans.len(),
    };

    Ok((gzip_bytes, report))
}

pub fn compile_files(
    min_path: &Path,
    enus_path: &Path,
    out_path: &Path,
) -> Result<CompileReport, CompileError> {
    let min_bytes = fs::read(min_path)?;
    let enus_bytes = fs::read(enus_path)?;
    let (gzip_bytes, report) = compile_to_gzip_bytes(&min_bytes, &enus_bytes)?;
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_path, &gzip_bytes)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;
    use std::io::Read;

    fn sample_min_json() -> &'static [u8] {
        br#"{
            "version": "3.2.1.73552",
            "classes": {
                "6": { "name": "Paladin", "tree": "Paladin_NEW", "paragonBoards": ["Paragon_Paladin_00"] },
                "7": { "name": "Warlock", "tree": "Warlock", "paragonBoards": ["Paragon_Warlock_00"] }
            },
            "skillTrees": {
                "Paladin_NEW": {
                    "nodes": [
                        { "id": 100, "pos": { "x": 10.5, "y": -20.25 }, "rewardId": "Paladin_Unlock_Advance", "group": 1, "requiredLevel": 1 },
                        { "id": 101, "pos": { "x": 0.0, "y": 0.0 }, "root": 1, "requiredLevel": 1 }
                    ],
                    "connections": [
                        { "node1": 1, "node2": 0, "corners": [{ "x": 5.0, "y": -10.0 }] }
                    ]
                },
                "Warlock": {
                    "nodes": [
                        { "id": 200, "pos": { "x": 1.0, "y": 2.0 }, "rewardId": "Warlock_Sigil_Abyss_Upgrade1", "requiredLevel": 2 }
                    ],
                    "connections": []
                },
                "Mercenary_ShieldBearer": { "nodes": [], "connections": [] },
                "Warplans_Whispers": { "nodes": [], "connections": [] }
            },
            "skillTreeRewards": {
                "Paladin_Unlock_Advance": { "type": 0, "power": "Paladin_Advance_lunge", "ranks": 15 },
                "Warlock_Sigil_Abyss_Upgrade1": { "type": 1, "power": "Warlock_SigilOfShadows", "ranks": 5 }
            },
            "paragonBoards": {
                "Paragon_Paladin_00": { "width": 21, "nodes": ["Generic_Gate", null, "StartNodePaladin"] }
            },
            "paragonNodes": {
                "StartNodePaladin": { "id": 1, "rarity": 0, "start": true, "attributes": [] },
                "Generic_Gate": { "id": 2, "rarity": 0, "gate": true, "attributes": [] }
            },
            "paragonGlyphs": {
                "Rare_001_Intelligence_Main": { "id": 1023184, "rarity": 1, "affixes": ["DamageBonus_Intelligence_Generic"] }
            },
            "paragonGlyphAffixes": {
                "DamageBonus_Intelligence_Generic": { "id": 1025587 }
            },
            "items": {
                "Gem_Ruby_07": { "id": 10, "type": "Gem", "magicType": 0 },
                "Rune_Condition_OnEvade": { "id": 11, "type": "ConditionRune", "magicType": 0 },
                "Rune_Effect_GainResource": { "id": 12, "type": "EffectRune", "magicType": 0 }
            },
            "affixes": {
                "S04_CooldownReductionCDR": { "id": 1829560, "magicType": 0, "attributes": [{ "id": 237 }] },
                "legendary_paladin_008_x2": { "id": 2617264, "magicType": 1, "attributes": [{ "id": 1174 }] }
            },
            "attributes": {
                "237": { "name": "Power_Cooldown_Reduction_Percent_All" },
                "1174": { "name": "Affix_Value_1" }
            },
            "temperingRecipes": [
                { "group": "Utility", "tiers": [["S04_CooldownReductionCDR"]] }
            ],
            "itemSets": {
                "Talisman_Sorc_02": { "id": 2245344, "bonuses": [{ "required": 2, "affix": "Talisman_SetPower_Sorc02_01" }] }
            },
            "mercenaries": {
                "MercenaryClass_ShieldBearer": { "id": 1454142, "skills": ["NPC_Mercenary_ShieldBearer_Provoke"], "tree": "Mercenary_ShieldBearer" }
            },
            "warPlans": [
                { "tree": "Warplans_Whispers" }
            ]
        }"#
    }

    fn sample_enus_json() -> &'static [u8] {
        br#"{
            "classes": {
                "6": { "nameMale": "Paladin" },
                "7": { "nameMale": "Warlock" }
            },
            "skills": {
                "Paladin_Advance_lunge": { "name": "Advance", "desc": "Advance forward." },
                "Warlock_SigilOfShadows": { "name": "Sigil of Subversion", "desc": "Create a ritual." }
            },
            "paragonBoards": {
                "Paragon_Paladin_00": { "name": "Start" }
            },
            "paragonNodes": {
                "StartNodePaladin": { "name": "Start" }
            },
            "paragonGlyphs": {
                "Rare_001_Intelligence_Main": { "name": "Enchanter" }
            },
            "paragonGlyphAffixes": {
                "DamageBonus_Intelligence_Generic": { "desc": "For every 5 Intelligence purchased within range." }
            },
            "items": {
                "Gem_Ruby_07": { "name": "Grand Ruby" },
                "Rune_Condition_OnEvade": { "name": "Cem" },
                "Rune_Effect_GainResource": { "name": "Lum" }
            },
            "affixes": {
                "S04_CooldownReductionCDR": { "prefix": "Swift", "suffix": "of Swiftness" },
                "legendary_paladin_008_x2": { "prefix": "Bulwark's", "desc": "You no longer Dodge." },
                "Talisman_SetPower_Sorc02_01": { "desc": "Frost Skills deal bonus Frostbite." }
            },
            "attributeDescriptions": {
                "Power_Cooldown_Reduction_Percent_All": "[{value1}*100|1%|] Cooldown Reduction"
            },
            "temperingRecipes": [
                { "name": "Barbarian Control" }
            ],
            "itemSets": {
                "Talisman_Sorc_02": { "name": "Breath of the Frozen Sea" }
            },
            "mercenaries": {
                "MercenaryClass_ShieldBearer": { "name": "Raheir" }
            },
            "warPlans": [
                { "name": "Tree of Whispers" }
            ]
        }"#
    }

    #[test]
    fn repeated_compilation_produces_byte_identical_gzip_output_and_resolves_entities() {
        let (bytes1, report1) =
            compile_to_gzip_bytes(sample_min_json(), sample_enus_json()).expect("first compile");
        let (bytes2, report2) =
            compile_to_gzip_bytes(sample_min_json(), sample_enus_json()).expect("second compile");

        assert_eq!(bytes1, bytes2, "repeated compiles must be byte-identical");
        assert_eq!(report1, report2);
        assert_eq!(report1.game_data_version, "3.2.1.73552");
        assert_eq!(report1.class_count, 2);
        assert_eq!(report1.skill_tree_count, 4);
        assert_eq!(report1.affix_count, 2);

        let mut decoder = GzDecoder::new(bytes1.as_slice());
        let mut json_text = String::new();
        decoder.read_to_string(&mut json_text).expect("gunzip");
        let value: serde_json::Value = serde_json::from_str(&json_text).expect("valid json");

        assert_eq!(value["catalog_schema_version"], 1);
        assert_eq!(value["skill_trees"]["Paladin"]["source_id"], "Paladin_NEW");
        assert_eq!(
            value["skill_trees"]["Paladin"]["nodes"][0]["name"],
            "Advance"
        );
        assert_eq!(
            value["affixes_by_nid"]["1829560"]["description"],
            "[{value1}*100|1%|] Cooldown Reduction"
        );
        assert_eq!(
            value["affixes_by_nid"]["2617264"]["aspect_prefix"],
            "Bulwark's"
        );
        assert_eq!(
            value["item_sets"]["Talisman_Sorc_02"]["bonuses"][0]["description"],
            "Frost Skills deal bonus Frostbite."
        );
    }

    #[test]
    fn compile_files_writes_byte_identical_outputs_in_isolated_temp_dir() {
        let dir = tempfile::tempdir().expect("tempdir");
        let min_path = dir.path().join("data.min.json");
        let enus_path = dir.path().join("data.enus.json");
        let out_a = dir.path().join("out_a.json.gz");
        let out_b = dir.path().join("out_b.json.gz");

        fs::write(&min_path, sample_min_json()).expect("write min");
        fs::write(&enus_path, sample_enus_json()).expect("write enus");

        let report_a = compile_files(&min_path, &enus_path, &out_a).expect("compile a");
        let report_b = compile_files(&min_path, &enus_path, &out_b).expect("compile b");

        assert_eq!(report_a, report_b);
        assert_eq!(
            fs::read(&out_a).expect("read a"),
            fs::read(&out_b).expect("read b"),
            "file outputs must be byte-identical"
        );
    }
}
