//! Bundled offline Season 16 dual-phase Starter Presets and reserved ID guards.
//!
//! Every bundled starter launches at `Level 1 · 0 Paragon` on its earliest Leveling Stage
//! (`Lv 1–15` Paladin and Rogue, `Lv 1–16` Warlock, `Lv 1–14` Spiritborn) and spans
//! continuously through Endgame (`ADR-0007`).

use std::sync::OnceLock;

use crate::model::{BuildPack, BuildProgress};

/// Canonical reserved IDs for the four bundled Season 16 Starter Presets.
pub const STARTER_BUILD_IDS: &[&str] = &[
    "starter_paladin_blessed_hammer",
    "starter_warlock_apocalypse",
    "starter_spiritborn_crushing_hand",
    "starter_rogue_barrage",
];

const STARTER_PALADIN_JSON: &str =
    include_str!("../assets/starters/starter_paladin_blessed_hammer.json");
const STARTER_WARLOCK_JSON: &str =
    include_str!("../assets/starters/starter_warlock_apocalypse.json");
const STARTER_SPIRITBORN_JSON: &str =
    include_str!("../assets/starters/starter_spiritborn_crushing_hand.json");
const STARTER_ROGUE_JSON: &str = include_str!("../assets/starters/starter_rogue_barrage.json");

fn cached_starters() -> &'static [BuildPack] {
    static STARTERS: OnceLock<Vec<BuildPack>> = OnceLock::new();
    STARTERS.get_or_init(|| {
        [
            STARTER_PALADIN_JSON,
            STARTER_WARLOCK_JSON,
            STARTER_SPIRITBORN_JSON,
            STARTER_ROGUE_JSON,
        ]
        .into_iter()
        .map(|raw| {
            serde_json::from_str::<BuildPack>(raw)
                .expect("bundled Season 16 starter preset JSON must be valid")
        })
        .collect()
    })
}

/// Returns `true` if `id` is one of the canonical reserved Starter Preset identifiers.
pub fn is_reserved_starter_id(id: &str) -> bool {
    STARTER_BUILD_IDS.contains(&id)
}

/// Returns cloned copies of all four offline Season 16 Starter Presets in canonical order
/// (Paladin, Warlock, Spiritborn, Rogue).
pub fn load_starter_presets() -> Vec<BuildPack> {
    cached_starters().to_vec()
}

/// Returns a cloned copy of a specific bundled Starter Preset by canonical ID.
pub fn starter_preset_by_id(id: &str) -> Option<BuildPack> {
    cached_starters().iter().find(|p| p.id == id).cloned()
}

/// Constructs the initial [`BuildProgress`] for any [`BuildPack`], anchoring on its
/// earliest Leveling Stage at `Level 1 · 0 Paragon` (or `profiles[0]` for Endgame-only packs).
pub fn default_initial_progress(pack: &BuildPack) -> BuildProgress {
    let initial_profile = pack
        .profiles
        .iter()
        .find(|p| p.phase.is_leveling())
        .or_else(|| pack.profiles.first());

    let (active_profile_id, level) = match initial_profile {
        Some(prof) => {
            let lv = if prof.phase.is_leveling() { 1 } else { 70 };
            (prof.id.clone(), lv)
        }
        None => (String::new(), 1),
    };

    BuildProgress {
        active_profile_id,
        level,
        paragon_points: 0,
        ..BuildProgress::default()
    }
}
