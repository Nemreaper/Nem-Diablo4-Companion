use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current persisted `state.json` and export envelope schema version.
pub const STATE_SCHEMA_VERSION: u32 = 1;

/// Canonical format discriminator for JSON Build Pack exports (`BuildExportEnvelope`).
pub const BUILD_EXPORT_FORMAT: &str = "nem-diablo4-build-pack";

/// Canonical `diablo.trade` base URL used as the default in `TradeFilterTemplate`.
pub const DIABLO_TRADE_BASE_URL: &str = "https://diablo.trade/listings/items";

fn default_schema_version() -> u32 {
    STATE_SCHEMA_VERSION
}

fn default_level() -> u8 {
    1
}

fn default_glyph_radius() -> u8 {
    3
}

fn default_trade_base_url() -> String {
    DIABLO_TRADE_BASE_URL.to_string()
}

fn default_export_format() -> String {
    BUILD_EXPORT_FORMAT.to_string()
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SlotIdParseError {
    #[error("unknown PaperDollSlotId string: {0}")]
    UnknownSlot(String),
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub enum ClassId {
    Sorcerer,
    Druid,
    Barbarian,
    Rogue,
    Necromancer,
    Spiritborn,
    #[default]
    Paladin,
    Warlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponLayout {
    /// Sorcerer, Druid, Necromancer, Spiritborn, Paladin, Warlock (slots 7, 6).
    Standard2,
    /// Rogue (slots 10 Ranged, 11 DW Main, 12 DW Off).
    Rogue3,
    /// Barbarian (slots 8 2H Bludgeon, 9 2H Slash, 11 DW Main, 12 DW Off).
    Barbarian4,
}

const STANDARD_GEAR_SLOTS: &[GearSlotId] = &[
    GearSlotId::Helm,
    GearSlotId::Chest,
    GearSlotId::Gloves,
    GearSlotId::Pants,
    GearSlotId::Boots,
    GearSlotId::Amulet,
    GearSlotId::Ring1,
    GearSlotId::Ring2,
    GearSlotId::MainHand,
    GearSlotId::OffHand,
];

const ROGUE_GEAR_SLOTS: &[GearSlotId] = &[
    GearSlotId::Helm,
    GearSlotId::Chest,
    GearSlotId::Gloves,
    GearSlotId::Pants,
    GearSlotId::Boots,
    GearSlotId::Amulet,
    GearSlotId::Ring1,
    GearSlotId::Ring2,
    GearSlotId::Ranged,
    GearSlotId::DualWieldMain,
    GearSlotId::DualWieldOff,
];

const BARBARIAN_GEAR_SLOTS: &[GearSlotId] = &[
    GearSlotId::Helm,
    GearSlotId::Chest,
    GearSlotId::Gloves,
    GearSlotId::Pants,
    GearSlotId::Boots,
    GearSlotId::Amulet,
    GearSlotId::Ring1,
    GearSlotId::Ring2,
    GearSlotId::TwoHandBludgeoning,
    GearSlotId::TwoHandSlashing,
    GearSlotId::DualWieldMain,
    GearSlotId::DualWieldOff,
];

impl ClassId {
    pub const ALL: [ClassId; 8] = [
        ClassId::Sorcerer,
        ClassId::Druid,
        ClassId::Barbarian,
        ClassId::Rogue,
        ClassId::Necromancer,
        ClassId::Spiritborn,
        ClassId::Paladin,
        ClassId::Warlock,
    ];

    pub const fn weapon_layout(self) -> WeaponLayout {
        match self {
            ClassId::Barbarian => WeaponLayout::Barbarian4,
            ClassId::Rogue => WeaponLayout::Rogue3,
            ClassId::Sorcerer
            | ClassId::Druid
            | ClassId::Necromancer
            | ClassId::Spiritborn
            | ClassId::Paladin
            | ClassId::Warlock => WeaponLayout::Standard2,
        }
    }

    pub const fn gear_slots(self) -> &'static [GearSlotId] {
        match self.weapon_layout() {
            WeaponLayout::Standard2 => STANDARD_GEAR_SLOTS,
            WeaponLayout::Rogue3 => ROGUE_GEAR_SLOTS,
            WeaponLayout::Barbarian4 => BARBARIAN_GEAR_SLOTS,
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            ClassId::Sorcerer => "Sorcerer",
            ClassId::Druid => "Druid",
            ClassId::Barbarian => "Barbarian",
            ClassId::Rogue => "Rogue",
            ClassId::Necromancer => "Necromancer",
            ClassId::Spiritborn => "Spiritborn",
            ClassId::Paladin => "Paladin",
            ClassId::Warlock => "Warlock",
        }
    }

    /// Canonical key inside `CompiledD4Catalog::skill_trees` (`Paladin_NEW` is mapped to `Paladin`).
    pub const fn skill_tree_key(self) -> &'static str {
        self.display_name()
    }

    /// Maps Maxroll numeric class indices (`0..=7`) to `ClassId`.
    pub const fn from_maxroll_index(index: u8) -> Option<Self> {
        match index {
            0 => Some(ClassId::Sorcerer),
            1 => Some(ClassId::Druid),
            2 => Some(ClassId::Barbarian),
            3 => Some(ClassId::Rogue),
            4 => Some(ClassId::Necromancer),
            5 => Some(ClassId::Spiritborn),
            6 => Some(ClassId::Paladin),
            7 => Some(ClassId::Warlock),
            _ => None,
        }
    }

    /// Maps Maxroll class/tree names (including `Paladin_NEW`) to `ClassId`.
    pub fn from_maxroll_name(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sorcerer" => Some(ClassId::Sorcerer),
            "druid" => Some(ClassId::Druid),
            "barbarian" => Some(ClassId::Barbarian),
            "rogue" => Some(ClassId::Rogue),
            "necromancer" => Some(ClassId::Necromancer),
            "spiritborn" => Some(ClassId::Spiritborn),
            "paladin" | "paladin_new" => Some(ClassId::Paladin),
            "warlock" => Some(ClassId::Warlock),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GearSlotId {
    // Shared 8 armor & jewelry slots (Maxroll IDs: 4, 5, 13, 14, 15, 16, 17, 18)
    Helm,
    Chest,
    Gloves,
    Pants,
    Boots,
    Ring1,
    Ring2,
    Amulet,
    // Class-adaptive weapons (Maxroll IDs: 7, 6, 8, 9, 10, 11, 12)
    MainHand,
    OffHand,
    TwoHandBludgeoning,
    TwoHandSlashing,
    Ranged,
    DualWieldMain,
    DualWieldOff,
}

impl GearSlotId {
    pub const fn as_canonical_str(self) -> &'static str {
        match self {
            GearSlotId::Helm => "gear:helm",
            GearSlotId::Chest => "gear:chest",
            GearSlotId::Gloves => "gear:gloves",
            GearSlotId::Pants => "gear:pants",
            GearSlotId::Boots => "gear:boots",
            GearSlotId::Ring1 => "gear:ring1",
            GearSlotId::Ring2 => "gear:ring2",
            GearSlotId::Amulet => "gear:amulet",
            GearSlotId::MainHand => "gear:main_hand",
            GearSlotId::OffHand => "gear:off_hand",
            GearSlotId::TwoHandBludgeoning => "gear:two_hand_bludgeoning",
            GearSlotId::TwoHandSlashing => "gear:two_hand_slashing",
            GearSlotId::Ranged => "gear:ranged",
            GearSlotId::DualWieldMain => "gear:dual_wield_main",
            GearSlotId::DualWieldOff => "gear:dual_wield_off",
        }
    }

    pub fn from_canonical_str(raw: &str) -> Option<Self> {
        match raw {
            "gear:helm" => Some(GearSlotId::Helm),
            "gear:chest" => Some(GearSlotId::Chest),
            "gear:gloves" => Some(GearSlotId::Gloves),
            "gear:pants" => Some(GearSlotId::Pants),
            "gear:boots" => Some(GearSlotId::Boots),
            "gear:ring1" => Some(GearSlotId::Ring1),
            "gear:ring2" => Some(GearSlotId::Ring2),
            "gear:amulet" => Some(GearSlotId::Amulet),
            "gear:main_hand" => Some(GearSlotId::MainHand),
            "gear:off_hand" => Some(GearSlotId::OffHand),
            "gear:two_hand_bludgeoning" => Some(GearSlotId::TwoHandBludgeoning),
            "gear:two_hand_slashing" => Some(GearSlotId::TwoHandSlashing),
            "gear:ranged" => Some(GearSlotId::Ranged),
            "gear:dual_wield_main" => Some(GearSlotId::DualWieldMain),
            "gear:dual_wield_off" => Some(GearSlotId::DualWieldOff),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TalismanSlotId {
    /// Maxroll ID 20.
    HoradricSeal,
    /// Maxroll IDs 21..=26.
    Charm1,
    Charm2,
    Charm3,
    Charm4,
    Charm5,
    Charm6,
}

impl TalismanSlotId {
    pub const ALL: [TalismanSlotId; 7] = [
        TalismanSlotId::HoradricSeal,
        TalismanSlotId::Charm1,
        TalismanSlotId::Charm2,
        TalismanSlotId::Charm3,
        TalismanSlotId::Charm4,
        TalismanSlotId::Charm5,
        TalismanSlotId::Charm6,
    ];

    pub const fn as_canonical_str(self) -> &'static str {
        match self {
            TalismanSlotId::HoradricSeal => "talisman:horadric_seal",
            TalismanSlotId::Charm1 => "talisman:charm1",
            TalismanSlotId::Charm2 => "talisman:charm2",
            TalismanSlotId::Charm3 => "talisman:charm3",
            TalismanSlotId::Charm4 => "talisman:charm4",
            TalismanSlotId::Charm5 => "talisman:charm5",
            TalismanSlotId::Charm6 => "talisman:charm6",
        }
    }

    pub fn from_canonical_str(raw: &str) -> Option<Self> {
        match raw {
            "talisman:horadric_seal" => Some(TalismanSlotId::HoradricSeal),
            "talisman:charm1" => Some(TalismanSlotId::Charm1),
            "talisman:charm2" => Some(TalismanSlotId::Charm2),
            "talisman:charm3" => Some(TalismanSlotId::Charm3),
            "talisman:charm4" => Some(TalismanSlotId::Charm4),
            "talisman:charm5" => Some(TalismanSlotId::Charm5),
            "talisman:charm6" => Some(TalismanSlotId::Charm6),
            _ => None,
        }
    }
}

/// Canonical string serialization avoids `serde_json` `key_must_be_a_string` errors
/// when used as keys in `BTreeMap<PaperDollSlotId, _>`:
/// - `Gear(Helm..DualWieldOff)` -> `"gear:helm"` .. `"gear:dual_wield_off"`
/// - `Talisman(HoradricSeal..Charm6)` -> `"talisman:horadric_seal"`, `"talisman:charm1"` .. `"talisman:charm6"`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum PaperDollSlotId {
    Gear(GearSlotId),
    Talisman(TalismanSlotId),
}

impl PaperDollSlotId {
    pub const fn as_canonical_str(self) -> &'static str {
        match self {
            PaperDollSlotId::Gear(g) => g.as_canonical_str(),
            PaperDollSlotId::Talisman(t) => t.as_canonical_str(),
        }
    }

    pub const fn is_talisman(self) -> bool {
        matches!(self, PaperDollSlotId::Talisman(_))
    }
}

impl Default for PaperDollSlotId {
    fn default() -> Self {
        PaperDollSlotId::Gear(GearSlotId::Helm)
    }
}

impl fmt::Display for PaperDollSlotId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_canonical_str())
    }
}

impl From<PaperDollSlotId> for String {
    fn from(value: PaperDollSlotId) -> Self {
        value.as_canonical_str().to_string()
    }
}

impl FromStr for PaperDollSlotId {
    type Err = SlotIdParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        if let Some(gear) = GearSlotId::from_canonical_str(raw) {
            return Ok(PaperDollSlotId::Gear(gear));
        }
        if let Some(talisman) = TalismanSlotId::from_canonical_str(raw) {
            return Ok(PaperDollSlotId::Talisman(talisman));
        }
        Err(SlotIdParseError::UnknownSlot(raw.to_string()))
    }
}

impl TryFrom<String> for PaperDollSlotId {
    type Error = SlotIdParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillBarEntry {
    pub slot_index: u8,
    pub skill_id: String,
    pub display_name: String,
}

/// Full ordered point-allocation snapshot for a Skill Tree Step (`ADR-0007`, B3).
/// Each entry is one skill-point spend (not a delta from prior steps).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillTreeStep {
    pub id: String,
    pub display_name: String,
    pub allocations: Vec<String>,
    pub target_ranks: BTreeMap<String, u8>,
}

/// Single board placement inside a Paragon Step.
/// All cell coordinates are stored **unrotated** in `0..21`; `rotation_deg` is `0 | 90 | 180 | 270`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParagonBoardPlacement {
    pub board_id: String,
    pub rotation_deg: u16,
    pub world_x: i32,
    pub world_y: i32,
    pub glyph_id: Option<String>,
    #[serde(default = "default_glyph_radius")]
    pub glyph_radius: u8,
    pub unrotated_cells: BTreeSet<(u8, u8)>,
}

impl Default for ParagonBoardPlacement {
    fn default() -> Self {
        Self {
            board_id: String::new(),
            rotation_deg: 0,
            world_x: 0,
            world_y: 0,
            glyph_id: None,
            glyph_radius: default_glyph_radius(),
            unrotated_cells: BTreeSet::new(),
        }
    }
}

/// Named snapshot of linked Paragon Boards, unrotated cells, rotations, positions, and Glyphs.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ParagonStep {
    pub id: String,
    pub display_name: String,
    pub boards: Vec<ParagonBoardPlacement>,
}

impl ParagonStep {
    /// Unclamped planned point count: `total_entries.saturating_sub(boards.len().saturating_sub(1))`,
    /// returning `0` when `boards` is empty (`ADR-0007`, B2).
    pub fn planned_point_count(&self) -> u16 {
        if self.boards.is_empty() {
            return 0;
        }
        let total_entries: usize = self.boards.iter().map(|b| b.unrotated_cells.len()).sum();
        let attachment_gates = self.boards.len().saturating_sub(1);
        let planned = total_entries.saturating_sub(attachment_gates);
        u16::try_from(planned).unwrap_or(u16::MAX)
    }
}

/// Facing-gate connector between two grid-adjacent Paragon boards (`B13`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParagonBoardConnector {
    pub from_board: String,
    pub from_cell: (u8, u8),
    pub to_board: String,
    pub to_cell: (u8, u8),
}

/// Placed Paragon board with world-space bounding box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacedParagonBoard {
    pub board_id: String,
    pub step_index: usize,
    pub rotation_deg: u16,
    pub world_x: i32,
    pub world_y: i32,
    pub bounds: (f32, f32, f32, f32),
    pub glyph_id: Option<String>,
    pub glyph_radius: u8,
}

/// Stitched world-space layout for a `ParagonStep`.
/// `Option` fields are `None` when `step.boards.is_empty()` (`B15`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ParagonWorldLayout {
    pub boards: Vec<PlacedParagonBoard>,
    pub connectors: Vec<ParagonBoardConnector>,
    pub start_board_id: Option<String>,
    pub start_cell: Option<(u8, u8)>,
    pub world_bounds: Option<(f32, f32, f32, f32)>,
}

/// Class-specific power configuration active in a `ProgressionProfile` across all 8 classes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClassMechanic {
    SorcererEnchantments {
        slots: Vec<String>,
    },
    DruidSpiritBoons {
        boons: BTreeMap<String, Vec<String>>,
        bonded_spirit: Option<String>,
    },
    BarbarianArsenal {
        technique: Option<String>,
        weapon_assignments: BTreeMap<String, String>,
    },
    RogueSpecialization {
        specialization: String,
    },
    NecromancerBookOfTheDead {
        minion_spec: BTreeMap<String, String>,
        upgrades: Vec<String>,
    },
    SpiritbornSpiritHall {
        primary_spirit: String,
        secondary_spirit: Option<String>,
    },
    PaladinOath {
        oath: String,
    },
    WarlockShardFragment {
        shard: Option<String>,
        fragment: Option<String>,
    },
}

/// Lifecycle phase inside a `BuildPack` (`ADR-0007`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgressionPhase {
    /// True Level 1–70 leveling stage: strictly `paragon_budget() == 0`.
    Leveling { min_level: u8, max_level: u8 },
    /// Endgame milestone (`Lv 70+`). `target_paragon = 0` is legal when `paragon_steps` is empty.
    Endgame { target_paragon: u16 },
}

impl ProgressionPhase {
    pub const fn is_leveling(&self) -> bool {
        matches!(self, ProgressionPhase::Leveling { .. })
    }

    pub const fn paragon_budget(&self) -> u16 {
        match self {
            ProgressionPhase::Leveling { .. } => 0,
            ProgressionPhase::Endgame { target_paragon } => *target_paragon,
        }
    }
}

impl Default for ProgressionPhase {
    fn default() -> Self {
        ProgressionPhase::Leveling {
            min_level: 1,
            max_level: 15,
        }
    }
}

/// Dungeon-unlockable or early-imprint Legendary Aspect prioritized during Leveling Stages (`ADR-0007`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CodexAspectPriority {
    pub aspect_id: String,
    pub display_name: String,
    pub slot_hint: Option<GearSlotId>,
    pub dungeon_source: Option<String>,
    pub effect_summary: String,
    pub priority_rank: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MercenaryPairing {
    pub primary_mercenary_id: String,
    pub primary_display_name: String,
    pub selected_nodes: Vec<String>,
    pub reinforcement_mercenary_id: Option<String>,
    pub reinforcement_display_name: Option<String>,
    pub reinforcement_skill: Option<String>,
    pub trigger_skill: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WarPlanEntry {
    pub plan_id: String,
    pub display_name: String,
    pub selected_nodes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ItemRarity {
    Normal,
    Magic,
    #[default]
    Rare,
    Legendary,
    Unique,
    Mythic,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TargetAffix {
    pub nid: Option<u32>,
    pub display_text: String,
    pub values: Vec<f64>,
    pub is_greater_affix: bool,
    pub masterwork_crits: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TargetAspect {
    pub nid: Option<u32>,
    pub aspect_key: String,
    pub display_name: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SocketKind {
    Gem,
    RunewordRitual,
    RunewordInvocation,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SocketEntry {
    pub socket_id: String,
    pub display_name: String,
    pub kind: SocketKind,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TargetItem {
    pub slot: PaperDollSlotId,
    pub item_id: String,
    pub display_name: String,
    pub base_type: String,
    pub rarity: ItemRarity,
    pub item_power: u16,
    pub target_masterwork: u8,
    pub explicits: Vec<TargetAffix>,
    pub tempered: Vec<TargetAffix>,
    pub aspect: Option<TargetAspect>,
    pub horadric_affix: Option<TargetAffix>,
    pub sockets: Vec<SocketEntry>,
    pub talisman_set_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SlotChecklist {
    pub found: bool,
    pub aspect: bool,
    pub tempered: bool,
    pub masterwork_rank: u8,
    pub notes: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LootFilterSource {
    Maxroll,
    #[default]
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LootFilterPreset {
    pub id: String,
    pub name: String,
    pub code: String,
    pub source: LootFilterSource,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProgressionProfile {
    pub id: String,
    pub display_name: String,
    pub phase: ProgressionPhase,
    pub skill_point_budget: u8,
    pub skill_bar: Vec<SkillBarEntry>,
    pub skill_steps: Vec<SkillTreeStep>,
    pub paragon_steps: Vec<ParagonStep>,
    pub class_mechanic: Option<ClassMechanic>,
    pub class_mechanic_unlock_level: u8,
    pub mercenary: Option<MercenaryPairing>,
    pub war_plan: Vec<WarPlanEntry>,
    pub codex_aspect_priorities: Vec<CodexAspectPriority>,
    pub target_items: BTreeMap<PaperDollSlotId, TargetItem>,
    pub elixirs: Vec<String>,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BuildPack {
    pub id: String,
    pub name: String,
    pub class: ClassId,
    pub season: u16,
    pub source_url: Option<String>,
    pub companion_source_url: Option<String>,
    pub is_endgame_only: bool,
    pub user_modified: bool,
    pub profiles: Vec<ProgressionProfile>,
    pub loot_filters: Vec<LootFilterPreset>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TradeRealm {
    #[default]
    Seasonal,
    Eternal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TradeMode {
    #[default]
    Softcore,
    Hardcore,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TradeFilterTemplate {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_trade_base_url")]
    pub base_url: String,
    pub param_mode: String,
    pub param_slot: String,
    pub param_item: String,
    pub param_affix: String,
    pub mode_values: BTreeMap<String, String>,
    pub slot_values: BTreeMap<GearSlotId, String>,
    pub affix_key_overrides: BTreeMap<u32, String>,
}

impl Default for TradeFilterTemplate {
    fn default() -> Self {
        let mut mode_values = BTreeMap::new();
        mode_values.insert(
            "seasonal_softcore".to_string(),
            "season softcore".to_string(),
        );
        mode_values.insert(
            "seasonal_hardcore".to_string(),
            "season hardcore".to_string(),
        );
        mode_values.insert(
            "eternal_softcore".to_string(),
            "eternal softcore".to_string(),
        );
        mode_values.insert(
            "eternal_hardcore".to_string(),
            "eternal hardcore".to_string(),
        );

        let mut slot_values = BTreeMap::new();
        slot_values.insert(GearSlotId::Helm, "helm".to_string());
        slot_values.insert(GearSlotId::Chest, "chest armor".to_string());
        slot_values.insert(GearSlotId::Gloves, "gloves".to_string());
        slot_values.insert(GearSlotId::Pants, "pants".to_string());
        slot_values.insert(GearSlotId::Boots, "boots".to_string());
        slot_values.insert(GearSlotId::Amulet, "amulet".to_string());
        slot_values.insert(GearSlotId::Ring1, "ring".to_string());
        slot_values.insert(GearSlotId::Ring2, "ring".to_string());
        slot_values.insert(GearSlotId::MainHand, "weapon".to_string());
        slot_values.insert(GearSlotId::OffHand, "offhand".to_string());
        slot_values.insert(GearSlotId::TwoHandBludgeoning, "two-handed".to_string());
        slot_values.insert(GearSlotId::TwoHandSlashing, "two-handed".to_string());
        slot_values.insert(GearSlotId::Ranged, "ranged".to_string());
        slot_values.insert(GearSlotId::DualWieldMain, "one-handed".to_string());
        slot_values.insert(GearSlotId::DualWieldOff, "one-handed".to_string());

        Self {
            schema_version: STATE_SCHEMA_VERSION,
            base_url: default_trade_base_url(),
            param_mode: "mode".to_string(),
            param_slot: "equipment".to_string(),
            param_item: "item".to_string(),
            param_affix: "affix".to_string(),
            mode_values,
            slot_values,
            affix_key_overrides: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TradeSettings {
    pub realm: TradeRealm,
    pub mode: TradeMode,
    pub template: TradeFilterTemplate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuildProgress {
    pub active_profile_id: String,
    #[serde(default = "default_level")]
    pub level: u8,
    pub paragon_points: u16,
    pub skill_step_cursor: usize,
    pub allocated_skill_nodes: BTreeMap<String, u8>,
    pub paragon_step_cursor: usize,
    pub allocated_paragon_nodes: BTreeSet<(String, u8, u8)>,
    pub leveling_checklists: BTreeMap<PaperDollSlotId, SlotChecklist>,
    pub endgame_checklists: BTreeMap<PaperDollSlotId, SlotChecklist>,
    #[serde(skip)]
    pub preview_endgame_paragon: bool,
    #[serde(skip)]
    pub preview_endgame_gear: bool,
}

impl Default for BuildProgress {
    fn default() -> Self {
        Self {
            active_profile_id: String::new(),
            level: default_level(),
            paragon_points: 0,
            skill_step_cursor: 0,
            allocated_skill_nodes: BTreeMap::new(),
            paragon_step_cursor: 0,
            allocated_paragon_nodes: BTreeSet::new(),
            leveling_checklists: BTreeMap::new(),
            endgame_checklists: BTreeMap::new(),
            preview_endgame_paragon: false,
            preview_endgame_gear: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedState {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub active_build_id: String,
    pub builds: Vec<BuildPack>,
    pub progress_by_build: BTreeMap<String, BuildProgress>,
    pub custom_loot_filters: Vec<LootFilterPreset>,
    pub trade_settings: TradeSettings,
    pub rail_collapsed: bool,
    pub check_updates_on_startup: bool,
}

impl Default for PersistedState {
    fn default() -> Self {
        Self {
            schema_version: STATE_SCHEMA_VERSION,
            active_build_id: String::new(),
            builds: Vec::new(),
            progress_by_build: BTreeMap::new(),
            custom_loot_filters: Vec::new(),
            trade_settings: TradeSettings::default(),
            rail_collapsed: false,
            check_updates_on_startup: false,
        }
    }
}

/// JSON backup envelope for Build Pack export/import (`<= 2 MiB` raw cap, B9).
/// Global `custom_loot_filters` stay app-level and are excluded from per-build exports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuildExportEnvelope {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_export_format")]
    pub format: String,
    pub exported_at_ms: u64,
    pub pack: BuildPack,
    pub progress: Option<BuildProgress>,
}

impl Default for BuildExportEnvelope {
    fn default() -> Self {
        Self {
            schema_version: STATE_SCHEMA_VERSION,
            format: default_export_format(),
            exported_at_ms: 0,
            pack: BuildPack::default(),
            progress: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_doll_slot_id_btreemap_round_trips_both_gear_and_talisman_keys() {
        let mut items: BTreeMap<PaperDollSlotId, TargetItem> = BTreeMap::new();
        items.insert(
            PaperDollSlotId::Gear(GearSlotId::Helm),
            TargetItem {
                slot: PaperDollSlotId::Gear(GearSlotId::Helm),
                item_id: "Helm_Unique_01".into(),
                display_name: "Heir of Perdition".into(),
                base_type: "Helm".into(),
                rarity: ItemRarity::Mythic,
                item_power: 800,
                target_masterwork: 25,
                ..TargetItem::default()
            },
        );
        items.insert(
            PaperDollSlotId::Gear(GearSlotId::DualWieldOff),
            TargetItem {
                slot: PaperDollSlotId::Gear(GearSlotId::DualWieldOff),
                item_id: "Sword_1H".into(),
                display_name: "Ramaladni's Magnum Opus".into(),
                rarity: ItemRarity::Unique,
                ..TargetItem::default()
            },
        );
        items.insert(
            PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal),
            TargetItem {
                slot: PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal),
                item_id: "Horadric_Seal_01".into(),
                display_name: "Horadric Seal".into(),
                rarity: ItemRarity::Unique,
                ..TargetItem::default()
            },
        );
        items.insert(
            PaperDollSlotId::Talisman(TalismanSlotId::Charm6),
            TargetItem {
                slot: PaperDollSlotId::Talisman(TalismanSlotId::Charm6),
                item_id: "Charm_Sorc_02".into(),
                display_name: "Frozen Sea Charm".into(),
                rarity: ItemRarity::Legendary,
                talisman_set_id: Some("Talisman_Sorc_02".into()),
                ..TargetItem::default()
            },
        );

        let json = serde_json::to_string(&items).expect("serialize slot map");
        assert!(json.contains("\"gear:helm\""));
        assert!(json.contains("\"gear:dual_wield_off\""));
        assert!(json.contains("\"talisman:horadric_seal\""));
        assert!(json.contains("\"talisman:charm6\""));

        let decoded: BTreeMap<PaperDollSlotId, TargetItem> =
            serde_json::from_str(&json).expect("deserialize slot map");
        assert_eq!(decoded, items);
    }

    #[test]
    fn paper_doll_slot_id_rejects_unknown_canonical_key() {
        let err = serde_json::from_str::<PaperDollSlotId>("\"gear:unknown_slot\"")
            .expect_err("unknown slot must fail");
        assert!(err.to_string().contains("unknown PaperDollSlotId"));
    }

    #[test]
    fn progression_phase_enforces_leveling_vs_endgame_paragon_budget_and_zero_endgame_is_legal() {
        let leveling = ProgressionPhase::Leveling {
            min_level: 1,
            max_level: 15,
        };
        assert!(leveling.is_leveling());
        assert_eq!(leveling.paragon_budget(), 0);

        let endgame_zero = ProgressionPhase::Endgame { target_paragon: 0 };
        assert!(!endgame_zero.is_leveling());
        assert_eq!(endgame_zero.paragon_budget(), 0);

        let endgame_push = ProgressionPhase::Endgame {
            target_paragon: 342,
        };
        assert!(!endgame_push.is_leveling());
        assert_eq!(endgame_push.paragon_budget(), 342);
    }

    #[test]
    fn class_weapon_layouts_and_paladin_new_mapping_match_spec() {
        assert_eq!(ClassId::Barbarian.weapon_layout(), WeaponLayout::Barbarian4);
        assert_eq!(ClassId::Barbarian.gear_slots().len(), 12);
        assert_eq!(ClassId::Rogue.weapon_layout(), WeaponLayout::Rogue3);
        assert_eq!(ClassId::Rogue.gear_slots().len(), 11);

        for cls in [
            ClassId::Sorcerer,
            ClassId::Druid,
            ClassId::Necromancer,
            ClassId::Spiritborn,
            ClassId::Paladin,
            ClassId::Warlock,
        ] {
            assert_eq!(cls.weapon_layout(), WeaponLayout::Standard2);
            assert_eq!(cls.gear_slots().len(), 10);
        }

        assert_eq!(
            ClassId::from_maxroll_name("Paladin_NEW"),
            Some(ClassId::Paladin)
        );
        assert_eq!(
            ClassId::from_maxroll_name("Warlock"),
            Some(ClassId::Warlock)
        );
        assert_eq!(ClassId::from_maxroll_index(6), Some(ClassId::Paladin));
        assert_eq!(ClassId::from_maxroll_index(7), Some(ClassId::Warlock));
    }

    #[test]
    fn all_eight_class_mechanics_and_export_envelope_round_trip() {
        let mechanics = vec![
            ClassMechanic::SorcererEnchantments {
                slots: vec!["Firebolt".into(), "Teleport".into()],
            },
            ClassMechanic::DruidSpiritBoons {
                boons: BTreeMap::from([("Deer".into(), vec!["Wariness".into()])]),
                bonded_spirit: Some("Eagle".into()),
            },
            ClassMechanic::BarbarianArsenal {
                technique: Some("Two-Handed Axe".into()),
                weapon_assignments: BTreeMap::from([("Whirlwind".into(), "2H Slashing".into())]),
            },
            ClassMechanic::RogueSpecialization {
                specialization: "Combo Points".into(),
            },
            ClassMechanic::NecromancerBookOfTheDead {
                minion_spec: BTreeMap::from([("Warriors".into(), "Sacrifice".into())]),
                upgrades: vec!["Reapers".into()],
            },
            ClassMechanic::SpiritbornSpiritHall {
                primary_spirit: "Gorilla".into(),
                secondary_spirit: Some("Jaguar".into()),
            },
            ClassMechanic::PaladinOath {
                oath: "Judicator".into(),
            },
            ClassMechanic::WarlockShardFragment {
                shard: Some("Abyssal Shard".into()),
                fragment: Some("Rift Fragment".into()),
            },
        ];

        for mech in mechanics {
            let s = serde_json::to_string(&mech).expect("serialize mechanic");
            let back: ClassMechanic = serde_json::from_str(&s).expect("deserialize mechanic");
            assert_eq!(back, mech);
        }

        let mut progress = BuildProgress {
            active_profile_id: "lv_1_15".into(),
            level: 12,
            paragon_points: 0,
            preview_endgame_paragon: true,
            preview_endgame_gear: true,
            ..BuildProgress::default()
        };
        progress.leveling_checklists.insert(
            PaperDollSlotId::Gear(GearSlotId::Helm),
            SlotChecklist {
                found: true,
                aspect: true,
                tempered: false,
                masterwork_rank: 0,
                notes: "Upgrade at Lv 20".into(),
            },
        );
        progress.endgame_checklists.insert(
            PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal),
            SlotChecklist {
                found: true,
                aspect: false,
                tempered: false,
                masterwork_rank: 12,
                notes: "Set bonus active".into(),
            },
        );

        let envelope = BuildExportEnvelope {
            schema_version: STATE_SCHEMA_VERSION,
            format: BUILD_EXPORT_FORMAT.into(),
            exported_at_ms: 1_767_115_200_000,
            pack: BuildPack {
                id: "starter_paladin_blessed_hammer".into(),
                name: "Blessed Hammer Paladin".into(),
                class: ClassId::Paladin,
                season: 16,
                ..BuildPack::default()
            },
            progress: Some(progress),
        };

        let json = serde_json::to_string(&envelope).expect("serialize envelope");
        let decoded: BuildExportEnvelope =
            serde_json::from_str(&json).expect("deserialize envelope");
        assert_eq!(decoded.schema_version, 1);
        assert_eq!(decoded.format, BUILD_EXPORT_FORMAT);
        assert_eq!(decoded.exported_at_ms, 1_767_115_200_000);
        // Ephemeral preview flags must never persist across serialization.
        let decoded_progress = decoded.progress.expect("progress present");
        assert!(!decoded_progress.preview_endgame_paragon);
        assert!(!decoded_progress.preview_endgame_gear);
        assert!(
            decoded_progress
                .leveling_checklists
                .contains_key(&PaperDollSlotId::Gear(GearSlotId::Helm))
        );
        assert!(
            decoded_progress
                .endgame_checklists
                .contains_key(&PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal))
        );
    }

    #[test]
    fn paragon_step_planned_point_count_and_empty_world_layout_invariants() {
        let empty_step = ParagonStep::default();
        assert_eq!(empty_step.planned_point_count(), 0);

        let empty_layout = ParagonWorldLayout::default();
        assert!(empty_layout.boards.is_empty());
        assert!(empty_layout.connectors.is_empty());
        assert_eq!(empty_layout.start_board_id, None);
        assert_eq!(empty_layout.start_cell, None);
        assert_eq!(empty_layout.world_bounds, None);

        let mut b0 = BTreeSet::new();
        b0.insert((14, 10));
        b0.insert((0, 10));
        let mut b1 = BTreeSet::new();
        b1.insert((20, 10));
        b1.insert((19, 10));

        let step = ParagonStep {
            id: "step_1".into(),
            display_name: "Starter".into(),
            boards: vec![
                ParagonBoardPlacement {
                    board_id: "Paragon_Paladin_00".into(),
                    rotation_deg: 0,
                    world_x: 0,
                    world_y: 0,
                    glyph_id: None,
                    glyph_radius: 3,
                    unrotated_cells: b0,
                },
                ParagonBoardPlacement {
                    board_id: "Paragon_Paladin_01".into(),
                    rotation_deg: 90,
                    world_x: 0,
                    world_y: -1,
                    glyph_id: Some("Rare_001_Intelligence_Main".into()),
                    glyph_radius: 4,
                    unrotated_cells: b1,
                },
            ],
        };
        // 4 total entries across 2 boards -> 4 - (2 - 1) = 3 planned points
        assert_eq!(step.planned_point_count(), 3);
    }
}
