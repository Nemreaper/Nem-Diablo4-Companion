//! Deterministic class-adaptive Paper Doll geometry (`Standard2`, `Rogue3`,
//! `Barbarian4`, 8 armor/jewelry slots with zero filler cells, inline 7-slot
//! Talisman tray), socket display grouping (Gems vs Runeword Ritual +
//! Invocation), and active Talisman Charm set bonus summary.

use std::collections::BTreeMap;

use nem_diablo4_core::{
    ClassId, CompiledD4Catalog, GearSlotId, PaperDollSlotId, ProgressionProfile, SocketEntry,
    SocketKind, TalismanSlotId, WeaponLayout,
};

use crate::command_rail::humanize_d4_token;

/// Canonical 3-column × 3-row spatial armor & jewelry layout matching the
/// locked Click 2 `Hybrid B+A` prototype (`8` slots, strictly zero filler cell
/// in `[2][2]`).
pub const ARMOR_JEWELRY_ROWS: [[Option<GearSlotId>; 3]; 3] = [
    [
        Some(GearSlotId::Gloves),
        Some(GearSlotId::Helm),
        Some(GearSlotId::Amulet),
    ],
    [
        Some(GearSlotId::Ring1),
        Some(GearSlotId::Chest),
        Some(GearSlotId::Ring2),
    ],
    [Some(GearSlotId::Boots), Some(GearSlotId::Pants), None],
];

const WEAPONS_STANDARD_ROW: &[GearSlotId] = &[GearSlotId::MainHand, GearSlotId::OffHand];
const WEAPONS_ROGUE_ROW: &[GearSlotId] = &[
    GearSlotId::Ranged,
    GearSlotId::DualWieldMain,
    GearSlotId::DualWieldOff,
];
const WEAPONS_BARB_ROW_0: &[GearSlotId] =
    &[GearSlotId::TwoHandBludgeoning, GearSlotId::TwoHandSlashing];
const WEAPONS_BARB_ROW_1: &[GearSlotId] = &[GearSlotId::DualWieldMain, GearSlotId::DualWieldOff];

/// Returns class-adaptive weapon rows with zero filler cells:
/// - `Standard2`: 1 row × 2 weapons
/// - `Rogue3`: 1 row × 3 weapons
/// - `Barbarian4`: 2 rows × 2 weapons
pub fn weapon_slot_rows(class: ClassId) -> Vec<&'static [GearSlotId]> {
    match class.weapon_layout() {
        WeaponLayout::Standard2 => vec![WEAPONS_STANDARD_ROW],
        WeaponLayout::Rogue3 => vec![WEAPONS_ROGUE_ROW],
        WeaponLayout::Barbarian4 => vec![WEAPONS_BARB_ROW_0, WEAPONS_BARB_ROW_1],
    }
}

/// Canonical section header for the class weapon strip.
pub const fn weapon_section_label(class: ClassId) -> &'static str {
    match class.weapon_layout() {
        WeaponLayout::Standard2 => "CLASS ARSENAL (2 WEAPONS)",
        WeaponLayout::Rogue3 => "CLASS ARSENAL (3 WEAPONS)",
        WeaponLayout::Barbarian4 => "CLASS ARSENAL (4 WEAPONS)",
    }
}

/// Returns `true` when `slot` belongs to `class`'s equipment slots or the 7 Talisman slots.
pub fn is_valid_slot_for_class(class: ClassId, slot: PaperDollSlotId) -> bool {
    match slot {
        PaperDollSlotId::Gear(g) => class.gear_slots().contains(&g),
        PaperDollSlotId::Talisman(_) => true,
    }
}

/// Compact short label for the 7-slot Talisman ribbon (`Seal`, `C1`..`C6`).
pub const fn talisman_short_label(slot: TalismanSlotId) -> &'static str {
    match slot {
        TalismanSlotId::HoradricSeal => "Seal",
        TalismanSlotId::Charm1 => "C1",
        TalismanSlotId::Charm2 => "C2",
        TalismanSlotId::Charm3 => "C3",
        TalismanSlotId::Charm4 => "C4",
        TalismanSlotId::Charm5 => "C5",
        TalismanSlotId::Charm6 => "C6",
    }
}

/// Grouped socket display separating Gems (`Gem_*`) from Runeword Ritual + Invocation pairs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SocketDisplaySummary {
    pub gems: Vec<String>,
    pub runewords: Vec<String>,
    pub other: Vec<String>,
}

/// Classifies and groups [`SocketEntry`] items into Gems, paired Runewords
/// (`Ritual + Invocation`), and any remaining unknown socket entries.
pub fn summarize_sockets(sockets: &[SocketEntry]) -> SocketDisplaySummary {
    let mut gem_counts: Vec<(String, usize)> = Vec::new();
    let mut rituals: Vec<String> = Vec::new();
    let mut invocations: Vec<String> = Vec::new();
    let mut other: Vec<String> = Vec::new();

    for entry in sockets {
        let label = if !entry.display_name.trim().is_empty() {
            entry.display_name.trim().to_string()
        } else {
            humanize_d4_token(&entry.socket_id)
        };
        if label.is_empty() {
            continue;
        }
        match entry.kind {
            SocketKind::Gem => {
                if let Some((_, count)) = gem_counts.iter_mut().find(|(n, _)| n == &label) {
                    *count += 1;
                } else {
                    gem_counts.push((label, 1));
                }
            }
            SocketKind::RunewordRitual => rituals.push(label),
            SocketKind::RunewordInvocation => invocations.push(label),
            SocketKind::Unknown => other.push(label),
        }
    }

    let gems = gem_counts
        .into_iter()
        .map(|(name, count)| {
            if count > 1 {
                format!("{name} x{count}")
            } else {
                name
            }
        })
        .collect();

    let mut runewords = Vec::new();
    let pair_count = rituals.len().min(invocations.len());
    for i in 0..pair_count {
        runewords.push(format!("{} + {}", rituals[i], invocations[i]));
    }
    for extra_r in rituals.into_iter().skip(pair_count) {
        runewords.push(format!("Ritual: {extra_r}"));
    }
    for extra_i in invocations.into_iter().skip(pair_count) {
        runewords.push(format!("Invocation: {extra_i}"));
    }

    SocketDisplaySummary {
        gems,
        runewords,
        other,
    }
}

/// Aggregated Talisman Charm set bonus readout for the inline 7-slot tray.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveTalismanSetSummary {
    pub set_id: String,
    pub set_name: String,
    pub equipped_count: usize,
    pub highest_active_threshold: Option<u8>,
    pub max_threshold: Option<u8>,
    pub active_bonus_desc: Option<String>,
}

/// Aggregates active Talisman set counts across `TalismanSlotId::ALL` and
/// resolves set names and bonus thresholds from [`CompiledD4Catalog`].
pub fn summarize_talisman_sets(
    profile: &ProgressionProfile,
    catalog: &CompiledD4Catalog,
) -> Vec<ActiveTalismanSetSummary> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for tid in TalismanSlotId::ALL {
        let slot = PaperDollSlotId::Talisman(tid);
        if let Some(item) = profile.target_items.get(&slot)
            && let Some(set_id) = item
                .talisman_set_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            *counts.entry(set_id.to_string()).or_insert(0) += 1;
        }
    }

    let mut out: Vec<ActiveTalismanSetSummary> = counts
        .into_iter()
        .map(|(set_id, equipped_count)| {
            let resolved = catalog.resolve_item_set(&set_id);
            let set_name = resolved
                .map(|s| s.name.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| humanize_d4_token(&set_id));
            let max_threshold = resolved.and_then(|s| s.bonuses.iter().map(|b| b.required).max());
            let best_bonus = resolved.and_then(|s| {
                s.bonuses
                    .iter()
                    .filter(|b| usize::from(b.required) <= equipped_count)
                    .max_by_key(|b| b.required)
            });
            ActiveTalismanSetSummary {
                set_id,
                set_name,
                equipped_count,
                highest_active_threshold: best_bonus.map(|b| b.required),
                max_threshold,
                active_bonus_desc: best_bonus
                    .map(|b| b.description.trim().to_string())
                    .filter(|s| !s.is_empty()),
            }
        })
        .collect();

    out.sort_by(|a, b| {
        b.equipped_count
            .cmp(&a.equipped_count)
            .then_with(|| a.set_name.cmp(&b.set_name))
    });
    out
}
