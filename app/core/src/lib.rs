//! Headless core library for Nem Diablo 4 Companion.
//!
//! Strictly zero GUI, HTTP, clipboard, or browser dependencies.

pub mod catalog;
pub mod geometry;
pub mod loot_filter;
pub mod maxroll;
pub mod model;
pub mod paths;
pub mod session;
pub mod starters;
pub mod storage;
pub mod trade;

pub use catalog::{
    CATALOG_SCHEMA_VERSION, CatalogAffix, CatalogClass, CatalogError, CatalogGlyph, CatalogItem,
    CatalogItemSet, CatalogItemSetBonus, CatalogMercenary, CatalogParagonBoard, CatalogParagonNode,
    CatalogSkillConnection, CatalogSkillNode, CatalogSkillTree, CatalogTemperingRecipe,
    CatalogWarPlan, CompiledD4Catalog, ResolvedAffix, ResolvedAspect, humanize_paragon_node_name,
    load_embedded_catalog, sanitize_d4_display_text,
};
pub use geometry::{
    GeometryError, MAX_PARAGON_WORLD_COORD, NextParagonTarget, NextSkillTarget, PARAGON_BOARD_GAP,
    PARAGON_BOARD_SIZE, PARAGON_CELL_STEP, compute_paragon_world_layout, count_skill_refund_ranks,
    glyph_radius_cells, hit_test_paragon_cell, hit_test_skill_node, inverse_rotate_paragon_cell,
    paragon_cell_world_center, resolve_next_paragon_target, resolve_next_skill_node,
    rotate_paragon_cell, slice_flat_leveling_tree,
};
pub use loot_filter::{
    LootFilterError, MAX_LOOT_FILTER_BYTES, add_custom_loot_filter, delete_custom_loot_filter,
    find_loot_filter, update_custom_loot_filter, validate_loot_filter,
};
pub use maxroll::{
    Clock, LEVELING_SLICE_BUDGETS, MAXROLL_ALLOWED_HOSTS, MAXROLL_GUIDE_SLUG_MAX_LEN,
    MAXROLL_MAX_CACHE_TTL_SECS, MAXROLL_MAX_PROFILE_BYTES, MAXROLL_MAX_REDIRECTS,
    MAXROLL_MIN_CACHE_TTL_SECS, MAXROLL_PLANNER_ID_MAX_LEN, MaxrollD4Url, MaxrollError,
    MaxrollHttpResponse, MaxrollImportReceipt, MaxrollTransport, SystemClock, clear_maxroll_cache,
    count_maxroll_cache_entries, import_maxroll_d4_url_with, is_safe_slug,
    merge_companion_build_pack, parse_cache_control_ttl_secs, parse_maxroll_d4_guide_html,
    parse_maxroll_d4_planner_json, slice_flat_leveling_allocations, validate_maxroll_d4_url,
    validate_maxroll_fetch_url,
};
pub use model::{
    BUILD_EXPORT_FORMAT, BuildExportEnvelope, BuildPack, BuildProgress, ClassId, ClassMechanic,
    CodexAspectPriority, DIABLO_TRADE_BASE_URL, GearSlotId, ItemRarity, LootFilterPreset,
    LootFilterSource, MercenaryPairing, PaperDollSlotId, ParagonBoardConnector,
    ParagonBoardPlacement, ParagonStep, ParagonWorldLayout, PersistedState, PlacedParagonBoard,
    ProgressionPhase, ProgressionProfile, STATE_SCHEMA_VERSION, SkillBarEntry, SkillTreeStep,
    SlotChecklist, SlotIdParseError, SocketEntry, SocketKind, TalismanSlotId, TargetAffix,
    TargetAspect, TargetItem, TradeFilterTemplate, TradeMode, TradeRealm, TradeSettings,
    WarPlanEntry, WeaponLayout,
};
pub use paths::{AppPaths, DEFAULT_APP_DIR_NAME};
pub use session::{
    AppTab, ChecklistFlag, CompanionSession, MAX_EXPORT_JSON_BYTES, SessionCommand, SessionEffect,
    SessionError, SessionOutcome,
};
pub use starters::{
    STARTER_BUILD_IDS, default_initial_progress, is_reserved_starter_id, load_starter_presets,
    starter_preset_by_id,
};
pub use storage::{
    LoadOutcome, STATE_BACKUP_FILENAME, STATE_CORRUPT_FILENAME, STATE_FILENAME, StateStore,
    StorageError,
};
pub use trade::{
    BuiltTradeLink, TradeTemplateError, build_trade_deep_link, calibrate_template_from_browser_url,
    normalize_copy_chip_text, validate_diablo_trade_base_url,
};
