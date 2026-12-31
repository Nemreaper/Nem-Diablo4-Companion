//! Pure single-entry [`CompanionSession`] command reducer.
//!
//! Zero direct disk, network, clipboard, or browser I/O: all side effects are emitted
//! as typed [`SessionEffect`] values for `nem-diablo4-window` to execute.

use std::collections::{BTreeMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::catalog::CompiledD4Catalog;
use crate::geometry::{
    MAX_PARAGON_WORLD_COORD, NextParagonTarget, NextSkillTarget, PARAGON_BOARD_SIZE,
    compute_paragon_world_layout, count_skill_refund_ranks, resolve_next_paragon_target,
    resolve_next_skill_node,
};
use crate::loot_filter::{
    LootFilterError, add_custom_loot_filter, delete_custom_loot_filter, find_loot_filter,
    update_custom_loot_filter, validate_loot_filter,
};
use crate::maxroll::{
    LEVELING_SLICE_BUDGETS, MaxrollError, merge_companion_build_pack,
    slice_flat_leveling_allocations,
};
use crate::model::{
    BUILD_EXPORT_FORMAT, BuildExportEnvelope, BuildPack, BuildProgress, ClassId,
    CodexAspectPriority, GearSlotId, PaperDollSlotId, ParagonStep, ParagonWorldLayout,
    PersistedState, ProgressionPhase, ProgressionProfile, STATE_SCHEMA_VERSION, SkillTreeStep,
    TradeFilterTemplate, TradeMode, TradeRealm,
};
use crate::starters::{default_initial_progress, is_reserved_starter_id, load_starter_presets};
use crate::storage::LoadOutcome;
use crate::trade::{
    TradeTemplateError, build_trade_deep_link, calibrate_template_from_browser_url,
    validate_diablo_trade_base_url,
};

/// Maximum raw JSON byte size accepted by `ImportBuildJson` (`2 MiB`, matching `B9`).
pub const MAX_EXPORT_JSON_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppTab {
    #[default]
    BuildGuide = 1,
    SkillTree = 2,
    Paragon = 3,
    GearAndTrade = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChecklistFlag {
    Found,
    Aspect,
    Tempered,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SessionCommand {
    // Loadout Management (Stories 1–9)
    SelectBuild {
        build_id: String,
    },
    RenameBuild {
        build_id: String,
        new_name: String,
    },
    DuplicateBuild {
        build_id: String,
    },
    DeleteBuild {
        build_id: String,
    },
    ImportBuildPack {
        pack: BuildPack,
    },
    AttachCompanionGuide {
        build_id: String,
        companion_pack: BuildPack,
    },
    GenerateLevelingSlices {
        build_id: String,
    },
    ImportBuildJson {
        json: String,
    },
    RestoreStarters,

    // Command Rail & Progression Profile (Stories 10–14)
    SelectProfile {
        profile_id: String,
    },
    SetLevel {
        level: u8,
    },
    SetParagon {
        paragon: u16,
    },
    SetPreviewEndgameParagon {
        enabled: bool,
    },
    SetPreviewEndgameGear {
        enabled: bool,
    },
    ToggleCommandRail,
    SetActiveTab {
        tab: AppTab,
    },
    JumpToSlot {
        slot: PaperDollSlotId,
    },

    // Skill Tree Tracking (Stories 15–17)
    SetSkillStepCursor {
        step_idx: usize,
    },
    ToggleSkillNode {
        node_id: String,
    },
    MarkSkillStepTaken,
    ResetSkillAllocations,

    // Paragon Board Tracking (Stories 18–20)
    SetParagonStepCursor {
        step_idx: usize,
    },
    ToggleParagonNode {
        board_id: String,
        row: u8,
        col: u8,
    },
    MarkParagonBoardTaken {
        board_id: String,
    },
    MarkParagonStepTaken,
    ResetParagonAllocations,

    // Paper Doll & Slot Checklist (Stories 21–24)
    SelectSlot {
        slot: PaperDollSlotId,
    },
    SetChecklistFlag {
        slot: PaperDollSlotId,
        flag: ChecklistFlag,
        value: bool,
    },
    SetMasterworkRank {
        slot: PaperDollSlotId,
        rank: u8,
    },
    SetSlotNote {
        slot: PaperDollSlotId,
        note: String,
    },
    SetSlotNoteFor {
        build_id: String,
        is_leveling: bool,
        slot: PaperDollSlotId,
        note: String,
    },

    // Trade Deep-Links & Loot Filter Presets (Stories 25–28, 30)
    OpenTradeLink {
        slot: PaperDollSlotId,
    },
    CopyTradeLink {
        slot: PaperDollSlotId,
    },
    CopyAffixChip {
        text: String,
    },
    CopyLootFilter {
        preset_id: String,
    },
    AddCustomLootFilter {
        name: String,
        code: String,
    },
    UpdateCustomLootFilter {
        preset_id: String,
        name: String,
        code: String,
    },
    DeleteCustomLootFilter {
        preset_id: String,
    },
    SetTradeRealm {
        realm: TradeRealm,
    },
    SetTradeMode {
        mode: TradeMode,
    },
    UpdateTradeFilterTemplate {
        template: TradeFilterTemplate,
    },
    ApplyTradeTemplateFromBrowserUrl {
        raw_url: String,
    },
    ResetTradeFilterTemplate,
    SetStartupUpdateCheck {
        enabled: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEffect {
    PersistState,
    OpenBrowserUrl(String),
    CopyToClipboard { text: String, label: String },
    ShowToast(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOutcome {
    pub effects: Vec<SessionEffect>,
    pub active_tab: AppTab,
    pub selected_slot: PaperDollSlotId,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SessionError {
    #[error("persisted state schema version {found} is newer than supported {supported}")]
    IncompatibleNewerSchema { found: u32, supported: u32 },
    #[error("build '{0}' not found")]
    BuildNotFound(String),
    #[error("progression profile '{0}' not found in active build")]
    ProfileNotFound(String),
    #[error("cannot delete the last remaining build")]
    CannotDeleteLastBuild,
    #[error("build name cannot be empty or whitespace")]
    EmptyBuildName,
    #[error("invalid build pack: {0}")]
    InvalidBuildPack(String),
    #[error("invalid build export JSON: {0}")]
    InvalidExportJson(String),
    #[error("cannot attach companion guide: class mismatch ({base:?} vs {companion:?})")]
    ClassMismatch { base: ClassId, companion: ClassId },
    #[error("active build has no Endgame profile to preview")]
    NoEndgameProfile,
    #[error("read-only Endgame preview is active; switch to the Endgame profile to edit")]
    ReadOnlyPreviewActive,
    #[error("no target item defined for slot {0}")]
    SlotNotFound(PaperDollSlotId),
    #[error("Paragon cell ({row}, {col}) is out of 21x21 bounds (0..21)")]
    ParagonCellOutOfBounds { row: u8, col: u8 },
    #[error("Paragon board '{0}' not found in active step")]
    ParagonBoardNotFound(String),
    #[error("invalid loot filter: {0}")]
    InvalidLootFilter(#[from] LootFilterError),
    #[error("loot filter '{0}' not found")]
    LootFilterNotFound(String),
    #[error("invalid trade filter template: {0}")]
    InvalidTradeTemplate(#[from] TradeTemplateError),
    #[error("cannot generate leveling slices: {0}")]
    CannotGenerateLevelingSlices(String),
}

#[derive(Debug, Clone)]
pub struct CompanionSession {
    state: PersistedState,
    active_tab: AppTab,
    selected_slot: PaperDollSlotId,
}

const MAX_LEVEL: u8 = 70;
const MIN_LEVEL: u8 = 1;
const MAX_PARAGON_COUNTER: u16 = 400;
const MAX_MASTERWORK_RANK: u8 = 25;

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_sep = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "build".to_string()
    } else {
        trimmed.to_string()
    }
}

fn validate_build_pack(pack: &BuildPack) -> Result<(), SessionError> {
    if pack.profiles.is_empty() {
        return Err(SessionError::InvalidBuildPack(
            "build pack must contain at least one progression profile".into(),
        ));
    }
    for filter in &pack.loot_filters {
        validate_loot_filter(&filter.name, &filter.code)?;
    }
    for profile in &pack.profiles {
        for step in &profile.paragon_steps {
            for board in &step.boards {
                if !matches!(board.rotation_deg, 0 | 90 | 180 | 270) {
                    return Err(SessionError::InvalidBuildPack(format!(
                        "invalid Paragon rotation {} on board '{}'",
                        board.rotation_deg, board.board_id
                    )));
                }
                if !(-MAX_PARAGON_WORLD_COORD..=MAX_PARAGON_WORLD_COORD).contains(&board.world_x)
                    || !(-MAX_PARAGON_WORLD_COORD..=MAX_PARAGON_WORLD_COORD)
                        .contains(&board.world_y)
                {
                    return Err(SessionError::InvalidBuildPack(format!(
                        "out-of-range Paragon board coordinates ({}, {}) on board '{}' (allowed: -{}..={})",
                        board.world_x,
                        board.world_y,
                        board.board_id,
                        MAX_PARAGON_WORLD_COORD,
                        MAX_PARAGON_WORLD_COORD
                    )));
                }
                for &(row, col) in &board.unrotated_cells {
                    if row >= PARAGON_BOARD_SIZE || col >= PARAGON_BOARD_SIZE {
                        return Err(SessionError::InvalidBuildPack(format!(
                            "out-of-range Paragon cell ({row}, {col}) on board '{}'",
                            board.board_id
                        )));
                    }
                }
            }
        }
    }
    Ok(())
}

fn sanitize_progress_for_pack(progress: &mut BuildProgress, pack: &BuildPack) {
    progress.level = progress.level.clamp(MIN_LEVEL, MAX_LEVEL);
    progress.paragon_points = progress.paragon_points.min(MAX_PARAGON_COUNTER);
    progress.preview_endgame_paragon = false;
    progress.preview_endgame_gear = false;

    for checklist in progress.leveling_checklists.values_mut() {
        checklist.masterwork_rank = checklist.masterwork_rank.min(MAX_MASTERWORK_RANK);
    }
    for checklist in progress.endgame_checklists.values_mut() {
        checklist.masterwork_rank = checklist.masterwork_rank.min(MAX_MASTERWORK_RANK);
    }

    if !pack
        .profiles
        .iter()
        .any(|p| p.id == progress.active_profile_id)
        && let Some(first) = pack.profiles.first()
    {
        progress.active_profile_id = first.id.clone();
    }

    if let Some(profile) = pack
        .profiles
        .iter()
        .find(|p| p.id == progress.active_profile_id)
    {
        progress.skill_step_cursor = if profile.skill_steps.is_empty() {
            0
        } else {
            progress
                .skill_step_cursor
                .min(profile.skill_steps.len() - 1)
        };
        progress.paragon_step_cursor = if profile.paragon_steps.is_empty() {
            0
        } else {
            progress
                .paragon_step_cursor
                .min(profile.paragon_steps.len() - 1)
        };
    }
}

fn extract_codex_aspects_from_profile(profile: &ProgressionProfile) -> Vec<CodexAspectPriority> {
    if !profile.codex_aspect_priorities.is_empty() {
        return profile.codex_aspect_priorities.clone();
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for (slot_id, item) in &profile.target_items {
        let Some(aspect) = &item.aspect else {
            continue;
        };
        let norm = aspect.display_name.trim().to_ascii_lowercase();
        if norm.is_empty() || !seen.insert(norm) {
            continue;
        }
        let slot_hint = match slot_id {
            PaperDollSlotId::Gear(g) => Some(*g),
            PaperDollSlotId::Talisman(_) => None,
        };
        out.push(CodexAspectPriority {
            aspect_id: aspect.aspect_key.clone(),
            display_name: aspect.display_name.clone(),
            slot_hint,
            dungeon_source: None,
            effect_summary: aspect.description.clone(),
            priority_rank: u8::try_from(out.len() + 1).unwrap_or(u8::MAX),
        });
    }
    out
}

fn deduplicate_profile_ids(profiles: &mut [ProgressionProfile]) {
    let mut used: HashSet<String> = HashSet::new();
    for prof in profiles {
        let base = if prof.id.trim().is_empty() {
            sanitize_slug(&prof.display_name)
        } else {
            prof.id.clone()
        };
        if used.insert(base.clone()) {
            prof.id = base;
            continue;
        }
        let mut suffix = 2usize;
        loop {
            let candidate = format!("{base}_{suffix}");
            if used.insert(candidate.clone()) {
                prof.id = candidate;
                break;
            }
            suffix += 1;
        }
    }
}

impl CompanionSession {
    /// Pure startup constructor: filters out zero-profile packs, seeds all 4 Season 16
    /// Starter Presets on empty `builds`, repairs dangling `active_build_id` /
    /// `active_profile_id`, clamps counters, resets ephemeral preview flags, and emits no toasts.
    pub fn from_persisted(mut state: PersistedState) -> Self {
        state.schema_version = STATE_SCHEMA_VERSION;
        state.builds.retain(|pack| !pack.profiles.is_empty());

        if state.builds.is_empty() {
            state.builds = load_starter_presets();
        }

        let valid_ids: HashSet<String> = state.builds.iter().map(|b| b.id.clone()).collect();
        state
            .progress_by_build
            .retain(|build_id, _| valid_ids.contains(build_id));

        if !valid_ids.contains(&state.active_build_id)
            && let Some(first) = state.builds.first()
        {
            state.active_build_id = first.id.clone();
        }

        for pack in &state.builds {
            let progress = state
                .progress_by_build
                .entry(pack.id.clone())
                .or_insert_with(|| default_initial_progress(pack));
            sanitize_progress_for_pack(progress, pack);
        }

        Self {
            state,
            active_tab: AppTab::BuildGuide,
            selected_slot: PaperDollSlotId::Gear(GearSlotId::Helm),
        }
    }

    /// Maps all 5 [`LoadOutcome`] storage variants into `(CompanionSession, Option<warning_toast>)`
    /// or blocks startup on [`LoadOutcome::IncompatibleNewerSchema`].
    pub fn from_load_outcome(outcome: LoadOutcome) -> Result<(Self, Option<String>), SessionError> {
        match outcome {
            LoadOutcome::Loaded(state) => Ok((Self::from_persisted(state), None)),
            LoadOutcome::NotFound => Ok((Self::from_persisted(PersistedState::default()), None)),
            LoadOutcome::RecoveredFromBackup(state) => Ok((
                Self::from_persisted(state),
                Some(
                    "Recovered saved state from backup after state.json failed to parse."
                        .to_string(),
                ),
            )),
            LoadOutcome::DoubleCorrupt => Ok((
                Self::from_persisted(PersistedState::default()),
                Some(
                    "Saved state and backup were unreadable; reset to default Season 16 starters."
                        .to_string(),
                ),
            )),
            LoadOutcome::IncompatibleNewerSchema { found, supported } => {
                Err(SessionError::IncompatibleNewerSchema { found, supported })
            }
        }
    }

    fn resolve_unique_build_id(&self, raw_id: &str, fallback_name: &str) -> String {
        let trimmed = raw_id.trim();
        let needs_custom_prefix = trimmed.is_empty() || is_reserved_starter_id(trimmed);
        let base = if trimmed.is_empty() {
            format!("custom_{}", sanitize_slug(fallback_name))
        } else if needs_custom_prefix {
            format!("custom_{}", sanitize_slug(trimmed))
        } else {
            trimmed.to_string()
        };

        let is_taken = |candidate: &str| {
            is_reserved_starter_id(candidate) || self.state.builds.iter().any(|b| b.id == candidate)
        };

        if !is_taken(&base) {
            return base;
        }
        let mut suffix = 2usize;
        loop {
            let candidate = format!("{base}_{suffix}");
            if !is_taken(&candidate) {
                return candidate;
            }
            suffix += 1;
        }
    }

    fn outcome(&self, effects: Vec<SessionEffect>) -> SessionOutcome {
        SessionOutcome {
            effects,
            active_tab: self.active_tab,
            selected_slot: self.selected_slot,
        }
    }

    fn active_progress_mut(&mut self) -> &mut BuildProgress {
        let build_id = self.state.active_build_id.clone();
        if !self.state.progress_by_build.contains_key(&build_id) {
            let init = default_initial_progress(self.active_build());
            self.state.progress_by_build.insert(build_id.clone(), init);
        }
        self.state
            .progress_by_build
            .get_mut(&build_id)
            .expect("active build progress exists")
    }

    fn effective_paragon_profile(&self) -> &ProgressionProfile {
        let active = self.active_profile();
        if active.phase.is_leveling()
            && self.active_progress().preview_endgame_paragon
            && let Some(eg) = self.preview_endgame_profile()
        {
            return eg;
        }
        active
    }

    fn effective_gear_profile(&self) -> &ProgressionProfile {
        let active = self.active_profile();
        if active.phase.is_leveling()
            && self.active_progress().preview_endgame_gear
            && let Some(eg) = self.preview_endgame_profile()
        {
            return eg;
        }
        active
    }

    fn active_skill_step(&self) -> Option<&SkillTreeStep> {
        let profile = self.active_profile();
        let cursor = self.active_progress().skill_step_cursor;
        profile
            .skill_steps
            .get(cursor)
            .or_else(|| profile.skill_steps.first())
    }

    fn active_paragon_step(&self) -> Option<&ParagonStep> {
        let profile = self.effective_paragon_profile();
        let cursor = self.active_progress().paragon_step_cursor;
        profile
            .paragon_steps
            .get(cursor)
            .or_else(|| profile.paragon_steps.first())
    }

    fn guard_paragon_writable(&self) -> Result<(), SessionError> {
        if self.active_profile().phase.is_leveling()
            && self.active_progress().preview_endgame_paragon
        {
            return Err(SessionError::ReadOnlyPreviewActive);
        }
        Ok(())
    }

    fn guard_gear_writable(&self) -> Result<(), SessionError> {
        if self.active_profile().phase.is_leveling() && self.active_progress().preview_endgame_gear
        {
            return Err(SessionError::ReadOnlyPreviewActive);
        }
        Ok(())
    }

    pub fn apply(&mut self, cmd: SessionCommand) -> Result<SessionOutcome, SessionError> {
        match cmd {
            SessionCommand::SelectBuild { build_id } => {
                if !self.state.builds.iter().any(|b| b.id == build_id) {
                    return Err(SessionError::BuildNotFound(build_id));
                }
                self.state.active_build_id = build_id;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::RenameBuild { build_id, new_name } => {
                let clean = new_name.trim();
                if clean.is_empty() {
                    return Err(SessionError::EmptyBuildName);
                }
                let Some(build) = self.state.builds.iter_mut().find(|b| b.id == build_id) else {
                    return Err(SessionError::BuildNotFound(build_id));
                };
                build.name = clean.to_string();
                build.user_modified = true;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::DuplicateBuild { build_id } => {
                let Some(src) = self.state.builds.iter().find(|b| b.id == build_id).cloned() else {
                    return Err(SessionError::BuildNotFound(build_id));
                };
                let new_id = self.resolve_unique_build_id(&src.id, &src.name);
                let mut dup = src;
                dup.id = new_id.clone();
                dup.name = format!("{} (Copy)", dup.name);
                dup.user_modified = true;

                let mut progress = self
                    .state
                    .progress_by_build
                    .get(&build_id)
                    .cloned()
                    .unwrap_or_else(|| default_initial_progress(&dup));
                sanitize_progress_for_pack(&mut progress, &dup);

                let toast = format!("Duplicated build '{}'.", dup.name);
                self.state.builds.push(dup);
                self.state
                    .progress_by_build
                    .insert(new_id.clone(), progress);
                self.state.active_build_id = new_id;
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(toast),
                ]))
            }

            SessionCommand::DeleteBuild { build_id } => {
                if self.state.builds.len() <= 1 {
                    return Err(SessionError::CannotDeleteLastBuild);
                }
                let Some(idx) = self.state.builds.iter().position(|b| b.id == build_id) else {
                    return Err(SessionError::BuildNotFound(build_id));
                };
                let removed = self.state.builds.remove(idx);
                self.state.progress_by_build.remove(&removed.id);
                if self.state.active_build_id == removed.id
                    && let Some(first) = self.state.builds.first()
                {
                    self.state.active_build_id = first.id.clone();
                }
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(format!("Deleted build '{}'.", removed.name)),
                ]))
            }

            SessionCommand::ImportBuildPack { mut pack } => {
                validate_build_pack(&pack)?;
                let unique_id = self.resolve_unique_build_id(&pack.id, &pack.name);
                pack.id = unique_id.clone();
                let mut progress = default_initial_progress(&pack);
                sanitize_progress_for_pack(&mut progress, &pack);

                let toast = format!("Imported build '{}'.", pack.name);
                self.state.builds.push(pack);
                self.state
                    .progress_by_build
                    .insert(unique_id.clone(), progress);
                self.state.active_build_id = unique_id;
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(toast),
                ]))
            }

            SessionCommand::AttachCompanionGuide {
                build_id,
                companion_pack,
            } => {
                validate_build_pack(&companion_pack)?;
                let Some(idx) = self.state.builds.iter().position(|b| b.id == build_id) else {
                    return Err(SessionError::BuildNotFound(build_id));
                };
                let mut merged =
                    merge_companion_build_pack(&self.state.builds[idx], &companion_pack).map_err(
                        |err| match err {
                            MaxrollError::ClassMismatch { base, companion } => {
                                SessionError::ClassMismatch { base, companion }
                            }
                            other => SessionError::InvalidBuildPack(other.to_string()),
                        },
                    )?;
                merged.user_modified = true;

                let progress = self
                    .state
                    .progress_by_build
                    .entry(merged.id.clone())
                    .or_insert_with(|| default_initial_progress(&merged));
                sanitize_progress_for_pack(progress, &merged);

                let toast = format!("Attached companion guide to '{}'.", merged.name);
                self.state.builds[idx] = merged;
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(toast),
                ]))
            }

            SessionCommand::GenerateLevelingSlices { build_id } => {
                let Some(idx) = self.state.builds.iter().position(|b| b.id == build_id) else {
                    return Err(SessionError::BuildNotFound(build_id));
                };

                let build = &mut self.state.builds[idx];
                let template_profile = build
                    .profiles
                    .iter()
                    .find(|p| {
                        !p.phase.is_leveling()
                            && p.skill_steps.iter().any(|s| !s.allocations.is_empty())
                    })
                    .or_else(|| {
                        build
                            .profiles
                            .iter()
                            .find(|p| p.skill_steps.iter().any(|s| !s.allocations.is_empty()))
                    })
                    .cloned()
                    .ok_or_else(|| {
                        SessionError::CannotGenerateLevelingSlices(
                            "build has no skill tree allocations to slice".into(),
                        )
                    })?;

                let source_allocations = template_profile
                    .skill_steps
                    .iter()
                    .find(|s| !s.allocations.is_empty())
                    .map(|s| s.allocations.as_slice())
                    .unwrap_or(&[]);

                let codex_aspects = extract_codex_aspects_from_profile(&template_profile);
                let mut leveling_target_items = template_profile.target_items.clone();
                leveling_target_items.retain(|slot, _| !slot.is_talisman());

                let mut leveling_stages = Vec::with_capacity(LEVELING_SLICE_BUDGETS.len());
                for (stage_idx, sliced_step) in slice_flat_leveling_allocations(source_allocations)
                    .into_iter()
                    .enumerate()
                {
                    let (min_lv, max_lv, budget) = LEVELING_SLICE_BUDGETS[stage_idx];
                    leveling_stages.push(ProgressionProfile {
                        id: format!("lv_{min_lv}_{max_lv}"),
                        display_name: format!("Lv {min_lv}–{max_lv}"),
                        phase: ProgressionPhase::Leveling {
                            min_level: min_lv,
                            max_level: max_lv,
                        },
                        skill_point_budget: budget,
                        skill_bar: template_profile.skill_bar.clone(),
                        skill_steps: vec![sliced_step],
                        paragon_steps: Vec::new(),
                        class_mechanic: template_profile.class_mechanic.clone(),
                        class_mechanic_unlock_level: template_profile.class_mechanic_unlock_level,
                        mercenary: template_profile.mercenary.clone(),
                        war_plan: Vec::new(),
                        codex_aspect_priorities: codex_aspects.clone(),
                        target_items: leveling_target_items.clone(),
                        elixirs: template_profile.elixirs.clone(),
                        notes: template_profile.notes.clone(),
                    });
                }

                let endgame_profiles: Vec<ProgressionProfile> = build
                    .profiles
                    .iter()
                    .filter(|p| !p.phase.is_leveling())
                    .cloned()
                    .collect();

                let mut new_profiles = leveling_stages;
                new_profiles.extend(endgame_profiles);
                deduplicate_profile_ids(&mut new_profiles);

                build.profiles = new_profiles;
                build.is_endgame_only = false;
                build.user_modified = true;

                let build_snapshot = build.clone();
                let progress = self
                    .state
                    .progress_by_build
                    .entry(build_snapshot.id.clone())
                    .or_insert_with(|| default_initial_progress(&build_snapshot));
                sanitize_progress_for_pack(progress, &build_snapshot);

                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(format!(
                        "Generated 1–70 Leveling Stages for '{}'.",
                        build_snapshot.name
                    )),
                ]))
            }

            SessionCommand::ImportBuildJson { json } => {
                if json.len() > MAX_EXPORT_JSON_BYTES {
                    return Err(SessionError::InvalidExportJson(format!(
                        "JSON export exceeded {} byte cap",
                        MAX_EXPORT_JSON_BYTES
                    )));
                }
                let raw_val: serde_json::Value = serde_json::from_str(&json)
                    .map_err(|e| SessionError::InvalidExportJson(e.to_string()))?;

                let format = raw_val
                    .get("format")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                if format != BUILD_EXPORT_FORMAT {
                    return Err(SessionError::InvalidExportJson(format!(
                        "unexpected export format '{format}' (expected '{BUILD_EXPORT_FORMAT}')"
                    )));
                }

                let schema_version = raw_val
                    .get("schema_version")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or_else(|| {
                        SessionError::InvalidExportJson("missing or invalid schema_version".into())
                    })?;
                if schema_version == 0 || schema_version > STATE_SCHEMA_VERSION {
                    return Err(SessionError::InvalidExportJson(format!(
                        "unsupported export schema_version {schema_version} (supported: {STATE_SCHEMA_VERSION})"
                    )));
                }

                let envelope: BuildExportEnvelope = serde_json::from_value(raw_val)
                    .map_err(|e| SessionError::InvalidExportJson(e.to_string()))?;
                validate_build_pack(&envelope.pack)?;

                let mut pack = envelope.pack;
                let unique_id = self.resolve_unique_build_id(&pack.id, &pack.name);
                pack.id = unique_id.clone();

                let mut progress = envelope
                    .progress
                    .unwrap_or_else(|| default_initial_progress(&pack));
                sanitize_progress_for_pack(&mut progress, &pack);

                let toast = format!("Imported JSON build '{}'.", pack.name);
                self.state.builds.push(pack);
                self.state
                    .progress_by_build
                    .insert(unique_id.clone(), progress);
                self.state.active_build_id = unique_id;
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(toast),
                ]))
            }

            SessionCommand::RestoreStarters => {
                let mut restored_count = 0usize;
                for starter in load_starter_presets() {
                    if let Some(existing) =
                        self.state.builds.iter_mut().find(|b| b.id == starter.id)
                    {
                        if !existing.user_modified {
                            *existing = starter.clone();
                            let progress = self
                                .state
                                .progress_by_build
                                .entry(starter.id.clone())
                                .or_insert_with(|| default_initial_progress(&starter));
                            sanitize_progress_for_pack(progress, &starter);
                            restored_count += 1;
                        }
                    } else {
                        let progress = default_initial_progress(&starter);
                        self.state
                            .progress_by_build
                            .entry(starter.id.clone())
                            .or_insert(progress);
                        self.state.builds.push(starter);
                        restored_count += 1;
                    }
                }
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(format!(
                        "Restored {restored_count} Starter Preset(s); user-modified builds kept intact."
                    )),
                ]))
            }

            SessionCommand::SelectProfile { profile_id } => {
                let Some(profile) = self
                    .active_build()
                    .profiles
                    .iter()
                    .find(|p| p.id == profile_id)
                else {
                    return Err(SessionError::ProfileNotFound(profile_id));
                };
                let is_leveling = profile.phase.is_leveling();
                let progress = self.active_progress_mut();
                progress.active_profile_id = profile_id;
                progress.skill_step_cursor = 0;
                progress.paragon_step_cursor = 0;
                // Ephemeral preview flags always reset when switching profiles (including into Leveling).
                if is_leveling || progress.preview_endgame_paragon || progress.preview_endgame_gear
                {
                    progress.preview_endgame_paragon = false;
                    progress.preview_endgame_gear = false;
                }
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::SetLevel { level } => {
                let clamped = level.clamp(MIN_LEVEL, MAX_LEVEL);
                self.active_progress_mut().level = clamped;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::SetParagon { paragon } => {
                let clamped = paragon.min(MAX_PARAGON_COUNTER);
                self.active_progress_mut().paragon_points = clamped;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::SetPreviewEndgameParagon { enabled } => {
                if enabled && self.preview_endgame_profile().is_none() {
                    return Err(SessionError::NoEndgameProfile);
                }
                self.active_progress_mut().preview_endgame_paragon = enabled;
                Ok(self.outcome(Vec::new()))
            }

            SessionCommand::SetPreviewEndgameGear { enabled } => {
                if enabled && self.preview_endgame_profile().is_none() {
                    return Err(SessionError::NoEndgameProfile);
                }
                self.active_progress_mut().preview_endgame_gear = enabled;
                Ok(self.outcome(Vec::new()))
            }

            SessionCommand::ToggleCommandRail => {
                self.state.rail_collapsed = !self.state.rail_collapsed;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::SetActiveTab { tab } => {
                self.active_tab = tab;
                Ok(self.outcome(Vec::new()))
            }

            SessionCommand::JumpToSlot { slot } => {
                self.active_tab = AppTab::GearAndTrade;
                self.selected_slot = slot;
                Ok(self.outcome(Vec::new()))
            }

            SessionCommand::SetSkillStepCursor { step_idx } => {
                let step_count = self.active_profile().skill_steps.len();
                let clamped = if step_count == 0 {
                    0
                } else {
                    step_idx.min(step_count - 1)
                };
                self.active_progress_mut().skill_step_cursor = clamped;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::ToggleSkillNode { node_id } => {
                let max_rank = self
                    .active_skill_step()
                    .and_then(|s| s.target_ranks.get(&node_id).copied())
                    .unwrap_or(1)
                    .max(1);
                let progress = self.active_progress_mut();
                let current = progress
                    .allocated_skill_nodes
                    .get(&node_id)
                    .copied()
                    .unwrap_or(0);
                if current < max_rank {
                    progress
                        .allocated_skill_nodes
                        .insert(node_id, current.saturating_add(1));
                } else {
                    progress.allocated_skill_nodes.remove(&node_id);
                }
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::MarkSkillStepTaken => {
                let snapshot = if let Some(step) = self.active_skill_step() {
                    let budget = self.active_profile().skill_point_budget;
                    if step.allocations.is_empty() {
                        step.target_ranks.clone()
                    } else {
                        let limit = if budget == 0 {
                            step.allocations.len()
                        } else {
                            usize::from(budget)
                        };
                        let mut ranks = BTreeMap::new();
                        for node_id in step.allocations.iter().take(limit) {
                            let entry = ranks.entry(node_id.clone()).or_insert(0u8);
                            *entry = entry.saturating_add(1);
                        }
                        ranks
                    }
                } else {
                    BTreeMap::new()
                };
                self.active_progress_mut().allocated_skill_nodes = snapshot;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::ResetSkillAllocations => {
                self.active_progress_mut().allocated_skill_nodes.clear();
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::SetParagonStepCursor { step_idx } => {
                let step_count = self.effective_paragon_profile().paragon_steps.len();
                let clamped = if step_count == 0 {
                    0
                } else {
                    step_idx.min(step_count - 1)
                };
                self.active_progress_mut().paragon_step_cursor = clamped;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::ToggleParagonNode { board_id, row, col } => {
                self.guard_paragon_writable()?;
                if row >= PARAGON_BOARD_SIZE || col >= PARAGON_BOARD_SIZE {
                    return Err(SessionError::ParagonCellOutOfBounds { row, col });
                }
                let key = (board_id, row, col);
                let progress = self.active_progress_mut();
                if !progress.allocated_paragon_nodes.remove(&key) {
                    progress.allocated_paragon_nodes.insert(key);
                }
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::MarkParagonBoardTaken { board_id } => {
                self.guard_paragon_writable()?;
                let cells: Vec<(u8, u8)> = self
                    .active_paragon_step()
                    .and_then(|s| s.boards.iter().find(|b| b.board_id == board_id))
                    .map(|b| b.unrotated_cells.iter().copied().collect())
                    .ok_or_else(|| SessionError::ParagonBoardNotFound(board_id.clone()))?;
                let progress = self.active_progress_mut();
                for (r, c) in cells {
                    progress
                        .allocated_paragon_nodes
                        .insert((board_id.clone(), r, c));
                }
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::MarkParagonStepTaken => {
                self.guard_paragon_writable()?;
                let mut snapshot = std::collections::BTreeSet::new();
                if let Some(step) = self.active_paragon_step() {
                    for board in &step.boards {
                        for &(r, c) in &board.unrotated_cells {
                            snapshot.insert((board.board_id.clone(), r, c));
                        }
                    }
                }
                self.active_progress_mut().allocated_paragon_nodes = snapshot;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::ResetParagonAllocations => {
                self.guard_paragon_writable()?;
                self.active_progress_mut().allocated_paragon_nodes.clear();
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::SelectSlot { slot } => {
                self.selected_slot = slot;
                Ok(self.outcome(Vec::new()))
            }

            SessionCommand::SetChecklistFlag { slot, flag, value } => {
                self.guard_gear_writable()?;
                let is_leveling = self.active_profile().phase.is_leveling();
                let progress = self.active_progress_mut();
                let map = if is_leveling {
                    &mut progress.leveling_checklists
                } else {
                    &mut progress.endgame_checklists
                };
                let entry = map.entry(slot).or_default();
                match flag {
                    ChecklistFlag::Found => entry.found = value,
                    ChecklistFlag::Aspect => entry.aspect = value,
                    ChecklistFlag::Tempered => entry.tempered = value,
                }
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::SetMasterworkRank { slot, rank } => {
                self.guard_gear_writable()?;
                let clamped = rank.min(MAX_MASTERWORK_RANK);
                let is_leveling = self.active_profile().phase.is_leveling();
                let progress = self.active_progress_mut();
                let map = if is_leveling {
                    &mut progress.leveling_checklists
                } else {
                    &mut progress.endgame_checklists
                };
                map.entry(slot).or_default().masterwork_rank = clamped;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::SetSlotNote { slot, note } => {
                self.guard_gear_writable()?;
                let is_leveling = self.active_profile().phase.is_leveling();
                let progress = self.active_progress_mut();
                let map = if is_leveling {
                    &mut progress.leveling_checklists
                } else {
                    &mut progress.endgame_checklists
                };
                map.entry(slot).or_default().notes = note;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::SetSlotNoteFor {
                build_id,
                is_leveling,
                slot,
                note,
            } => {
                if !self.state.builds.iter().any(|b| b.id == build_id) {
                    return Err(SessionError::BuildNotFound(build_id));
                }
                let progress = self
                    .state
                    .progress_by_build
                    .entry(build_id.clone())
                    .or_insert_with(|| {
                        let pack = self
                            .state
                            .builds
                            .iter()
                            .find(|b| b.id == build_id)
                            .expect("verified build exists");
                        default_initial_progress(pack)
                    });
                let map = if is_leveling {
                    &mut progress.leveling_checklists
                } else {
                    &mut progress.endgame_checklists
                };
                map.entry(slot).or_default().notes = note;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::OpenTradeLink { slot } => {
                let item = self
                    .effective_gear_profile()
                    .target_items
                    .get(&slot)
                    .ok_or(SessionError::SlotNotFound(slot))?;
                let built = build_trade_deep_link(
                    item,
                    self.active_build().class,
                    &self.state.trade_settings,
                );
                Ok(self.outcome(vec![SessionEffect::OpenBrowserUrl(built.url)]))
            }

            SessionCommand::CopyTradeLink { slot } => {
                let item = self
                    .effective_gear_profile()
                    .target_items
                    .get(&slot)
                    .ok_or(SessionError::SlotNotFound(slot))?;
                let label = format!("{} trade link", item.display_name);
                let built = build_trade_deep_link(
                    item,
                    self.active_build().class,
                    &self.state.trade_settings,
                );
                Ok(self.outcome(vec![
                    SessionEffect::CopyToClipboard {
                        text: built.url,
                        label: label.clone(),
                    },
                    SessionEffect::ShowToast(format!("Copied {label}.")),
                ]))
            }

            SessionCommand::CopyAffixChip { text } => {
                let trimmed = text.trim().to_string();
                Ok(self.outcome(vec![
                    SessionEffect::CopyToClipboard {
                        text: trimmed.clone(),
                        label: "Affix chip".to_string(),
                    },
                    SessionEffect::ShowToast(format!("Copied '{trimmed}'.")),
                ]))
            }

            SessionCommand::CopyLootFilter { preset_id } => {
                let preset = find_loot_filter(
                    self.active_build(),
                    &self.state.custom_loot_filters,
                    &preset_id,
                )
                .ok_or(SessionError::LootFilterNotFound(preset_id))?;
                Ok(self.outcome(vec![
                    SessionEffect::CopyToClipboard {
                        text: preset.code.clone(),
                        label: preset.name.clone(),
                    },
                    SessionEffect::ShowToast(format!("Copied loot filter '{}'.", preset.name)),
                ]))
            }

            SessionCommand::AddCustomLootFilter { name, code } => {
                let preset =
                    add_custom_loot_filter(&mut self.state.custom_loot_filters, &name, &code)?;
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(format!("Saved custom filter '{}'.", preset.name)),
                ]))
            }

            SessionCommand::UpdateCustomLootFilter {
                preset_id,
                name,
                code,
            } => {
                let preset = update_custom_loot_filter(
                    &mut self.state.custom_loot_filters,
                    &preset_id,
                    &name,
                    &code,
                )?;
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(format!("Updated custom filter '{}'.", preset.name)),
                ]))
            }

            SessionCommand::DeleteCustomLootFilter { preset_id } => {
                let removed =
                    delete_custom_loot_filter(&mut self.state.custom_loot_filters, &preset_id)?;
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(format!("Deleted custom filter '{}'.", removed.name)),
                ]))
            }

            SessionCommand::SetTradeRealm { realm } => {
                self.state.trade_settings.realm = realm;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::SetTradeMode { mode } => {
                self.state.trade_settings.mode = mode;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }

            SessionCommand::UpdateTradeFilterTemplate { mut template } => {
                let validated = validate_diablo_trade_base_url(&template.base_url)?;
                let mut clean_base = validated;
                clean_base.set_query(None);
                clean_base.set_fragment(None);
                template.base_url = clean_base.into();
                template.schema_version = STATE_SCHEMA_VERSION;
                self.state.trade_settings.template = template;
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast("Updated diablo.trade filter template.".to_string()),
                ]))
            }

            SessionCommand::ApplyTradeTemplateFromBrowserUrl { raw_url } => {
                let updated = calibrate_template_from_browser_url(
                    &self.state.trade_settings.template,
                    &raw_url,
                )?;
                self.state.trade_settings.template = updated;
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(
                        "Calibrated diablo.trade template from browser URL.".to_string(),
                    ),
                ]))
            }

            SessionCommand::ResetTradeFilterTemplate => {
                self.state.trade_settings.template = TradeFilterTemplate::default();
                Ok(self.outcome(vec![
                    SessionEffect::PersistState,
                    SessionEffect::ShowToast(
                        "Reset diablo.trade template to defaults.".to_string(),
                    ),
                ]))
            }

            SessionCommand::SetStartupUpdateCheck { enabled } => {
                self.state.check_updates_on_startup = enabled;
                Ok(self.outcome(vec![SessionEffect::PersistState]))
            }
        }
    }

    pub fn export_build_json(&self, build_id: &str) -> Result<String, SessionError> {
        let Some(pack) = self.state.builds.iter().find(|b| b.id == build_id) else {
            return Err(SessionError::BuildNotFound(build_id.to_string()));
        };
        let progress = self.state.progress_by_build.get(build_id).cloned();
        let envelope = BuildExportEnvelope {
            schema_version: STATE_SCHEMA_VERSION,
            format: BUILD_EXPORT_FORMAT.to_string(),
            exported_at_ms: now_unix_ms(),
            pack: pack.clone(),
            progress,
        };
        serde_json::to_string_pretty(&envelope)
            .map_err(|e| SessionError::InvalidExportJson(e.to_string()))
    }

    pub fn persisted_state(&self) -> &PersistedState {
        &self.state
    }

    pub fn active_tab(&self) -> AppTab {
        self.active_tab
    }

    pub fn selected_slot(&self) -> PaperDollSlotId {
        self.selected_slot
    }

    pub fn active_build(&self) -> &BuildPack {
        self.state
            .builds
            .iter()
            .find(|b| b.id == self.state.active_build_id)
            .or_else(|| self.state.builds.first())
            .expect("CompanionSession invariant: builds is always non-empty")
    }

    pub fn active_profile(&self) -> &ProgressionProfile {
        let build = self.active_build();
        let active_profile_id = self
            .state
            .progress_by_build
            .get(&build.id)
            .map(|p| p.active_profile_id.as_str());
        active_profile_id
            .and_then(|pid| build.profiles.iter().find(|p| p.id == pid))
            .or_else(|| build.profiles.first())
            .expect("CompanionSession invariant: every build has at least one profile")
    }

    pub fn preview_endgame_profile(&self) -> Option<&ProgressionProfile> {
        self.active_build()
            .profiles
            .iter()
            .find(|p| !p.phase.is_leveling())
    }

    pub fn active_progress(&self) -> &BuildProgress {
        self.state
            .progress_by_build
            .get(&self.active_build().id)
            .expect("CompanionSession invariant: every build has a BuildProgress entry")
    }

    /// Returns `(found_count, active_target_slot_count)` scoped to the active phase,
    /// excluding Talisman slots during `Leveling` and unpopulated slots (e.g. empty Off-Hand on 2H builds).
    pub fn checklist_completion(&self) -> (usize, usize) {
        let profile = self.active_profile();
        let progress = self.active_progress();
        let is_leveling = profile.phase.is_leveling();
        let checklist_map = if is_leveling {
            &progress.leveling_checklists
        } else {
            &progress.endgame_checklists
        };

        let mut total = 0usize;
        let mut found = 0usize;
        for (slot, item) in &profile.target_items {
            if is_leveling && slot.is_talisman() {
                continue;
            }
            if item.item_id.trim().is_empty() && item.display_name.trim().is_empty() {
                continue;
            }
            total += 1;
            if checklist_map.get(slot).is_some_and(|c| c.found) {
                found += 1;
            }
        }
        (found, total)
    }

    pub fn skill_refund_count(&self) -> usize {
        let allocated = &self.active_progress().allocated_skill_nodes;
        match self.active_skill_step() {
            Some(step) => count_skill_refund_ranks(step, allocated),
            None => allocated.values().map(|&r| usize::from(r)).sum(),
        }
    }

    pub fn next_skill_node(&self) -> Option<NextSkillTarget> {
        let step = self.active_skill_step()?;
        let profile = self.active_profile();
        let budget = if profile.skill_point_budget == 0 {
            u8::try_from(step.allocations.len().min(usize::from(u8::MAX))).unwrap_or(u8::MAX)
        } else {
            profile.skill_point_budget
        };
        resolve_next_skill_node(step, budget, &self.active_progress().allocated_skill_nodes)
    }

    pub fn next_paragon_target(&self, catalog: &CompiledD4Catalog) -> Option<NextParagonTarget> {
        let step = self.active_paragon_step()?;
        let layout = compute_paragon_world_layout(step, catalog);
        self.next_paragon_target_with_layout(&layout)
    }

    pub fn next_paragon_target_with_layout(
        &self,
        layout: &ParagonWorldLayout,
    ) -> Option<NextParagonTarget> {
        let step = self.active_paragon_step()?;
        resolve_next_paragon_target(
            step,
            layout,
            &self.active_progress().allocated_paragon_nodes,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::load_embedded_catalog;
    use crate::geometry::compute_paragon_world_layout;
    use crate::model::{
        BUILD_EXPORT_FORMAT, BuildExportEnvelope, GearSlotId, ItemRarity, ParagonBoardPlacement,
        ParagonStep, ProgressionPhase, STATE_SCHEMA_VERSION, SkillTreeStep, TalismanSlotId,
        TargetItem,
    };
    use crate::starters::{STARTER_BUILD_IDS, starter_preset_by_id};
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn from_load_outcome_maps_all_five_storage_outcomes_cleanly() {
        let (fresh, warn_fresh) =
            CompanionSession::from_load_outcome(LoadOutcome::NotFound).expect("NotFound seeds");
        assert!(warn_fresh.is_none());
        assert_eq!(fresh.persisted_state().builds.len(), 4);
        assert_eq!(fresh.active_build().id, STARTER_BUILD_IDS[0]);
        assert!(fresh.active_profile().phase.is_leveling());
        assert_eq!(fresh.active_progress().level, 1);
        assert_eq!(fresh.active_progress().paragon_points, 0);

        let valid_state = fresh.persisted_state().clone();
        let (loaded, warn_loaded) =
            CompanionSession::from_load_outcome(LoadOutcome::Loaded(valid_state.clone()))
                .expect("Loaded ok");
        assert!(warn_loaded.is_none());
        assert_eq!(loaded.persisted_state().builds.len(), 4);

        let (_, warn_bak) =
            CompanionSession::from_load_outcome(LoadOutcome::RecoveredFromBackup(valid_state))
                .expect("RecoveredFromBackup ok");
        assert!(warn_bak.is_some());

        let (seeded_corrupt, warn_corrupt) =
            CompanionSession::from_load_outcome(LoadOutcome::DoubleCorrupt)
                .expect("DoubleCorrupt seeds with warning");
        assert!(warn_corrupt.is_some());
        assert_eq!(seeded_corrupt.persisted_state().builds.len(), 4);

        let err = CompanionSession::from_load_outcome(LoadOutcome::IncompatibleNewerSchema {
            found: 2,
            supported: 1,
        })
        .expect_err("newer schema must error");
        assert_eq!(
            err,
            SessionError::IncompatibleNewerSchema {
                found: 2,
                supported: 1
            }
        );
    }

    #[test]
    fn from_persisted_filters_zero_profile_packs_and_repairs_dangling_ids() {
        let mut paladin =
            starter_preset_by_id("starter_paladin_blessed_hammer").expect("Paladin starter");
        paladin.id = "kept_build".into();

        let broken_zero = BuildPack {
            id: "broken_empty".into(),
            name: "Zero Profiles".into(),
            class: ClassId::Rogue,
            profiles: Vec::new(),
            ..BuildPack::default()
        };

        let mut progress_by_build = BTreeMap::new();
        progress_by_build.insert(
            "kept_build".into(),
            BuildProgress {
                active_profile_id: "nonexistent_profile".into(),
                level: 99,
                paragon_points: 999,
                preview_endgame_paragon: true,
                preview_endgame_gear: true,
                ..BuildProgress::default()
            },
        );

        let state = PersistedState {
            schema_version: STATE_SCHEMA_VERSION,
            active_build_id: "broken_empty".into(),
            builds: vec![broken_zero, paladin],
            progress_by_build,
            ..PersistedState::default()
        };

        let session = CompanionSession::from_persisted(state);
        assert_eq!(session.persisted_state().builds.len(), 1);
        assert_eq!(session.active_build().id, "kept_build");
        assert_eq!(
            session.active_progress().active_profile_id,
            session.active_build().profiles[0].id
        );
        assert_eq!(session.active_progress().level, 70);
        assert_eq!(session.active_progress().paragon_points, 400);
        assert!(!session.active_progress().preview_endgame_paragon);
        assert!(!session.active_progress().preview_endgame_gear);
    }

    #[test]
    fn collision_id_rewrite_delete_last_guard_and_restore_starters_protect_user_edits() {
        let mut session = CompanionSession::from_persisted(PersistedState::default());

        // Repeat imports with reserved starter ID rewrite uniquely without clobbering starter.
        let starter_clone =
            starter_preset_by_id("starter_paladin_blessed_hammer").expect("starter");
        session
            .apply(SessionCommand::ImportBuildPack {
                pack: starter_clone.clone(),
            })
            .expect("import 1");
        let id1 = session.active_build().id.clone();
        assert_ne!(id1, "starter_paladin_blessed_hammer");
        assert!(!STARTER_BUILD_IDS.contains(&id1.as_str()));

        session
            .apply(SessionCommand::ImportBuildPack {
                pack: starter_clone,
            })
            .expect("import 2");
        let id2 = session.active_build().id.clone();
        assert_ne!(id2, id1);
        assert!(id2.ends_with("_2"));

        // Existing user ID collision also rewrites via suffix loop.
        let mut custom = starter_preset_by_id("starter_rogue_barrage").expect("rogue");
        custom.id = "my_custom_build".into();
        session
            .apply(SessionCommand::ImportBuildPack {
                pack: custom.clone(),
            })
            .expect("custom 1");
        assert_eq!(session.active_build().id, "my_custom_build");
        session
            .apply(SessionCommand::ImportBuildPack {
                pack: custom.clone(),
            })
            .expect("custom 2");
        assert_eq!(session.active_build().id, "my_custom_build_2");
        session
            .apply(SessionCommand::ImportBuildPack { pack: custom })
            .expect("custom 3");
        assert_eq!(session.active_build().id, "my_custom_build_3");

        // Rename Paladin starter -> user_modified = true, then delete Warlock starter, then RestoreStarters.
        session
            .apply(SessionCommand::RenameBuild {
                build_id: "starter_paladin_blessed_hammer".into(),
                new_name: "David Custom Hammer".into(),
            })
            .expect("rename");
        session
            .apply(SessionCommand::DeleteBuild {
                build_id: "starter_warlock_apocalypse".into(),
            })
            .expect("delete warlock");
        assert!(
            !session
                .persisted_state()
                .builds
                .iter()
                .any(|b| b.id == "starter_warlock_apocalypse")
        );

        session
            .apply(SessionCommand::RestoreStarters)
            .expect("restore starters");
        assert!(
            session
                .persisted_state()
                .builds
                .iter()
                .any(|b| b.id == "starter_warlock_apocalypse")
        );
        let pal = session
            .persisted_state()
            .builds
            .iter()
            .find(|b| b.id == "starter_paladin_blessed_hammer")
            .expect("paladin kept");
        assert_eq!(pal.name, "David Custom Hammer");
        assert!(pal.user_modified);

        // Delete down to last remaining build -> CannotDeleteLastBuild.
        while session.persisted_state().builds.len() > 1 {
            let victim = session.persisted_state().builds.last().unwrap().id.clone();
            session
                .apply(SessionCommand::DeleteBuild { build_id: victim })
                .expect("delete");
        }
        let last_id = session.persisted_state().builds[0].id.clone();
        assert_eq!(
            session.apply(SessionCommand::DeleteBuild { build_id: last_id }),
            Err(SessionError::CannotDeleteLastBuild)
        );
    }

    #[test]
    fn export_and_import_build_json_preserve_progress_exclude_global_filters_and_reject_bad_envelopes()
     {
        let mut session = CompanionSession::from_persisted(PersistedState::default());

        // Add app-level custom filter + personal checklist & skill progress.
        session
            .apply(SessionCommand::AddCustomLootFilter {
                name: "Global Custom".into(),
                code: "GLOBAL_SECRET_FILTER".into(),
            })
            .expect("add global filter");
        session
            .apply(SessionCommand::SetChecklistFlag {
                slot: PaperDollSlotId::Gear(GearSlotId::Helm),
                flag: ChecklistFlag::Found,
                value: true,
            })
            .expect("set found");
        session
            .apply(SessionCommand::SetSlotNote {
                slot: PaperDollSlotId::Gear(GearSlotId::Helm),
                note: "Keep cooldown roll".into(),
            })
            .expect("set note");
        session
            .apply(SessionCommand::MarkSkillStepTaken)
            .expect("mark step taken");

        let json = session
            .export_build_json("starter_paladin_blessed_hammer")
            .expect("export json");
        assert!(!json.contains("GLOBAL_SECRET_FILTER"));

        let envelope: BuildExportEnvelope = serde_json::from_str(&json).expect("valid envelope");
        assert_eq!(envelope.schema_version, 1);
        assert_eq!(envelope.format, BUILD_EXPORT_FORMAT);
        assert!(envelope.progress.is_some());

        // Re-import into session -> rewrites starter ID & preserves notes/checklists/allocations.
        session
            .apply(SessionCommand::ImportBuildJson { json })
            .expect("import json");
        assert_ne!(session.active_build().id, "starter_paladin_blessed_hammer");
        let helm_check = session
            .active_progress()
            .leveling_checklists
            .get(&PaperDollSlotId::Gear(GearSlotId::Helm))
            .expect("helm checklist preserved");
        assert!(helm_check.found);
        assert_eq!(helm_check.notes, "Keep cooldown roll");
        assert!(!session.active_progress().allocated_skill_nodes.is_empty());

        // Reject wrong format, newer schema_version, and >2 MiB payload.
        let bad_format = serde_json::json!({
            "schema_version": 1,
            "format": "wrong-format",
            "exported_at_ms": 0,
            "pack": session.active_build(),
            "progress": null
        })
        .to_string();
        assert!(matches!(
            session.apply(SessionCommand::ImportBuildJson { json: bad_format }),
            Err(SessionError::InvalidExportJson(_))
        ));

        let newer_schema = serde_json::json!({
            "schema_version": 2,
            "format": BUILD_EXPORT_FORMAT,
            "exported_at_ms": 0,
            "pack": session.active_build(),
            "progress": null
        })
        .to_string();
        assert!(matches!(
            session.apply(SessionCommand::ImportBuildJson { json: newer_schema }),
            Err(SessionError::InvalidExportJson(_))
        ));

        let oversized = " ".repeat(MAX_EXPORT_JSON_BYTES + 1);
        assert!(matches!(
            session.apply(SessionCommand::ImportBuildJson { json: oversized }),
            Err(SessionError::InvalidExportJson(_))
        ));
    }

    #[test]
    fn phase_scoped_checklists_clamping_zero_paragon_endgame_and_readonly_preview() {
        let mut session = CompanionSession::from_persisted(PersistedState::default());

        // Clamping checks.
        session
            .apply(SessionCommand::SetLevel { level: 0 })
            .expect("clamp low");
        assert_eq!(session.active_progress().level, 1);
        session
            .apply(SessionCommand::SetLevel { level: 99 })
            .expect("clamp high");
        assert_eq!(session.active_progress().level, 70);
        session
            .apply(SessionCommand::SetParagon { paragon: 999 })
            .expect("clamp paragon");
        assert_eq!(session.active_progress().paragon_points, 400);
        session
            .apply(SessionCommand::SetMasterworkRank {
                slot: PaperDollSlotId::Gear(GearSlotId::Helm),
                rank: 99,
            })
            .expect("clamp masterwork");
        assert_eq!(
            session
                .active_progress()
                .leveling_checklists
                .get(&PaperDollSlotId::Gear(GearSlotId::Helm))
                .unwrap()
                .masterwork_rank,
            25
        );

        // Read-only preview binds to first Endgame profile and blocks edits while active.
        assert_eq!(
            session.preview_endgame_profile().map(|p| p.id.as_str()),
            Some("endgame_starter")
        );
        session
            .apply(SessionCommand::SetPreviewEndgameGear { enabled: true })
            .expect("enable gear preview");
        assert_eq!(
            session.apply(SessionCommand::SetChecklistFlag {
                slot: PaperDollSlotId::Gear(GearSlotId::Helm),
                flag: ChecklistFlag::Found,
                value: true,
            }),
            Err(SessionError::ReadOnlyPreviewActive)
        );
        session
            .apply(SessionCommand::SetPreviewEndgameParagon { enabled: true })
            .expect("enable paragon preview");
        assert_eq!(
            session.apply(SessionCommand::ToggleParagonNode {
                board_id: "Paragon_Paladin_00".into(),
                row: 13,
                col: 10,
            }),
            Err(SessionError::ReadOnlyPreviewActive)
        );

        // Switching into any Leveling profile resets both ephemeral preview flags to false.
        session
            .apply(SessionCommand::SelectProfile {
                profile_id: "lv_16_30".into(),
            })
            .expect("switch leveling");
        assert!(!session.active_progress().preview_endgame_gear);
        assert!(!session.active_progress().preview_endgame_paragon);

        // Leveling checklist stays separate from Endgame checklist.
        session
            .apply(SessionCommand::SetChecklistFlag {
                slot: PaperDollSlotId::Gear(GearSlotId::Helm),
                flag: ChecklistFlag::Found,
                value: true,
            })
            .expect("mark leveling helm found");
        let (lev_found, lev_total) = session.checklist_completion();
        assert_eq!(lev_found, 1);
        assert!(lev_total > 0);

        session
            .apply(SessionCommand::SelectProfile {
                profile_id: "endgame_starter".into(),
            })
            .expect("switch endgame");
        let (end_found, end_total) = session.checklist_completion();
        assert_eq!(end_found, 0);
        assert!(end_total > 0);

        // Build with NO Endgame profile returns NoEndgameProfile on preview enable.
        let mut lev_only = starter_preset_by_id("starter_paladin_blessed_hammer").unwrap();
        lev_only.id = "leveling_only".into();
        lev_only.profiles.retain(|p| p.phase.is_leveling());
        session
            .apply(SessionCommand::ImportBuildPack { pack: lev_only })
            .expect("import leveling-only");
        assert_eq!(session.preview_endgame_profile(), None);
        assert_eq!(
            session.apply(SessionCommand::SetPreviewEndgameParagon { enabled: true }),
            Err(SessionError::NoEndgameProfile)
        );
        assert_eq!(
            session.apply(SessionCommand::SetPreviewEndgameGear { enabled: true }),
            Err(SessionError::NoEndgameProfile)
        );

        // Endgame profile with target_paragon == 0 keeps phase.is_leveling() == false.
        let mut zero_paragon_endgame =
            starter_preset_by_id("starter_paladin_blessed_hammer").unwrap();
        zero_paragon_endgame.id = "endgame_zero_p".into();
        zero_paragon_endgame.profiles = vec![ProgressionProfile {
            id: "endgame_starter".into(),
            display_name: "Endgame · Starter (Lv 70)".into(),
            phase: ProgressionPhase::Endgame { target_paragon: 0 },
            skill_point_budget: 70,
            target_items: BTreeMap::from([
                (
                    PaperDollSlotId::Gear(GearSlotId::MainHand),
                    TargetItem {
                        slot: PaperDollSlotId::Gear(GearSlotId::MainHand),
                        item_id: "2H_Sword".into(),
                        display_name: "2H Sword".into(),
                        rarity: ItemRarity::Legendary,
                        ..TargetItem::default()
                    },
                ),
                (
                    PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal),
                    TargetItem {
                        slot: PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal),
                        item_id: "Seal".into(),
                        display_name: "Seal".into(),
                        rarity: ItemRarity::Unique,
                        ..TargetItem::default()
                    },
                ),
            ]),
            ..ProgressionProfile::default()
        }];
        session
            .apply(SessionCommand::ImportBuildPack {
                pack: zero_paragon_endgame,
            })
            .expect("import zero-paragon endgame");
        assert!(!session.active_profile().phase.is_leveling());
        assert_eq!(session.active_profile().phase.paragon_budget(), 0);
        // Endgame includes Talisman + populated 2H weapon (no empty OffHand) -> 2 target slots.
        assert_eq!(session.checklist_completion(), (0, 2));
    }

    #[test]
    fn attach_companion_generate_slices_paragon_validation_and_layout_threaded_next() {
        let catalog = load_embedded_catalog();
        let mut session = CompanionSession::from_persisted(PersistedState::default());

        // Reject zero-profile and out-of-range Paragon imports.
        let empty_pack = BuildPack {
            id: "empty".into(),
            name: "Empty".into(),
            profiles: Vec::new(),
            ..BuildPack::default()
        };
        assert!(matches!(
            session.apply(SessionCommand::ImportBuildPack { pack: empty_pack }),
            Err(SessionError::InvalidBuildPack(_))
        ));

        let bad_paragon_pack = BuildPack {
            id: "bad_paragon".into(),
            name: "Bad Paragon".into(),
            class: ClassId::Paladin,
            profiles: vec![ProgressionProfile {
                id: "eg".into(),
                display_name: "Endgame · Starter".into(),
                phase: ProgressionPhase::Endgame { target_paragon: 1 },
                paragon_steps: vec![ParagonStep {
                    id: "s1".into(),
                    display_name: "Step 1".into(),
                    boards: vec![ParagonBoardPlacement {
                        board_id: "Paragon_Paladin_00".into(),
                        rotation_deg: 0,
                        unrotated_cells: BTreeSet::from([(21, 0)]), // out of 0..21 bounds!
                        ..ParagonBoardPlacement::default()
                    }],
                }],
                ..ProgressionProfile::default()
            }],
            ..BuildPack::default()
        };
        assert!(matches!(
            session.apply(SessionCommand::ImportBuildPack {
                pack: bad_paragon_pack
            }),
            Err(SessionError::InvalidBuildPack(_))
        ));

        // Standalone Endgame-only pack -> GenerateLevelingSlices produces 5 stages & clears is_endgame_only.
        let mut endgame_only = starter_preset_by_id("starter_paladin_blessed_hammer").unwrap();
        endgame_only.id = "paladin_endgame_only".into();
        endgame_only.is_endgame_only = true;
        endgame_only.profiles.retain(|p| !p.phase.is_leveling());
        session
            .apply(SessionCommand::ImportBuildPack { pack: endgame_only })
            .expect("import endgame only");
        assert!(session.active_build().is_endgame_only);

        session
            .apply(SessionCommand::GenerateLevelingSlices {
                build_id: "paladin_endgame_only".into(),
            })
            .expect("generate slices");
        assert!(!session.active_build().is_endgame_only);
        let lev_stages: Vec<&ProgressionProfile> = session
            .active_build()
            .profiles
            .iter()
            .filter(|p| p.phase.is_leveling())
            .collect();
        assert_eq!(lev_stages.len(), 5);
        assert_eq!(
            lev_stages
                .iter()
                .map(|p| p.skill_point_budget)
                .collect::<Vec<_>>(),
            vec![15, 30, 45, 60, 70]
        );
        assert!(!lev_stages[0].codex_aspect_priorities.is_empty());

        // AttachCompanionGuide rejects class mismatch and preserves checklists + allocations on match.
        let rogue = starter_preset_by_id("starter_rogue_barrage").unwrap();
        assert!(matches!(
            session.apply(SessionCommand::AttachCompanionGuide {
                build_id: "paladin_endgame_only".into(),
                companion_pack: rogue,
            }),
            Err(SessionError::ClassMismatch {
                base: ClassId::Paladin,
                companion: ClassId::Rogue
            })
        ));

        session
            .apply(SessionCommand::SetChecklistFlag {
                slot: PaperDollSlotId::Gear(GearSlotId::Helm),
                flag: ChecklistFlag::Found,
                value: true,
            })
            .expect("mark endgame helm found");
        session
            .apply(SessionCommand::ToggleParagonNode {
                board_id: "Paragon_Paladin_00".into(),
                row: 13,
                col: 10,
            })
            .expect("toggle paragon cell");

        let paladin_comp = starter_preset_by_id("starter_paladin_blessed_hammer").unwrap();
        session
            .apply(SessionCommand::AttachCompanionGuide {
                build_id: "paladin_endgame_only".into(),
                companion_pack: paladin_comp,
            })
            .expect("attach matching companion");
        assert!(
            session
                .active_progress()
                .endgame_checklists
                .get(&PaperDollSlotId::Gear(GearSlotId::Helm))
                .unwrap()
                .found
        );
        assert!(
            session
                .active_progress()
                .allocated_paragon_nodes
                .contains(&("Paragon_Paladin_00".into(), 13, 10))
        );

        // Layout-threaded next_paragon_target matches next_paragon_target_with_layout.
        let step = session
            .active_profile()
            .paragon_steps
            .get(session.active_progress().paragon_step_cursor)
            .expect("active paragon step");
        let layout = compute_paragon_world_layout(step, catalog);
        let t1 = session.next_paragon_target(catalog);
        let t2 = session.next_paragon_target_with_layout(&layout);
        assert_eq!(t1, t2);
        assert!(t1.is_some());
        assert_ne!(
            t1.as_ref().map(|t| (t.board_id.as_str(), t.row, t.col)),
            Some(("Paragon_Paladin_00", 13, 10))
        );

        // Reject hostile base_url on UpdateTradeFilterTemplate & ApplyTradeTemplateFromBrowserUrl.
        let hostile_tpl = TradeFilterTemplate {
            base_url: "https://evil.example/listings".into(),
            ..TradeFilterTemplate::default()
        };
        assert!(matches!(
            session.apply(SessionCommand::UpdateTradeFilterTemplate {
                template: hostile_tpl,
            }),
            Err(SessionError::InvalidTradeTemplate(_))
        ));
        assert!(matches!(
            session.apply(SessionCommand::ApplyTradeTemplateFromBrowserUrl {
                raw_url: "http://diablo.trade/listings/items".into(),
            }),
            Err(SessionError::InvalidTradeTemplate(_))
        ));
    }

    #[test]
    fn skill_tree_respec_mark_step_taken_replaces_allocations_and_clears_refunds() {
        let mut session = CompanionSession::from_persisted(PersistedState::default());

        // Inject extra off-step skill ranks simulating pre-respec state.
        session
            .apply(SessionCommand::ToggleSkillNode {
                node_id: "99999".into(),
            })
            .expect("toggle extra");
        assert_eq!(session.skill_refund_count(), 1);
        assert!(session.next_skill_node().is_some());

        session
            .apply(SessionCommand::MarkSkillStepTaken)
            .expect("mark step taken");
        assert_eq!(session.skill_refund_count(), 0);
        assert_eq!(session.next_skill_node(), None);
        assert!(
            !session
                .active_progress()
                .allocated_skill_nodes
                .contains_key("99999")
        );

        // Verify a custom 2-rank step snapshot behavior.
        let mut pack = starter_preset_by_id("starter_paladin_blessed_hammer").unwrap();
        pack.id = "custom_skill_test".into();
        pack.profiles[0].skill_steps = vec![SkillTreeStep {
            id: "s1".into(),
            display_name: "Step 1".into(),
            allocations: vec!["10".into(), "10".into()],
            target_ranks: BTreeMap::from([("10".into(), 2)]),
        }];
        pack.profiles[0].skill_point_budget = 2;
        session
            .apply(SessionCommand::ImportBuildPack { pack })
            .expect("import");
        session
            .apply(SessionCommand::ToggleSkillNode {
                node_id: "10".into(),
            })
            .expect("rank 1");
        assert_eq!(
            session.active_progress().allocated_skill_nodes.get("10"),
            Some(&1)
        );
        assert_eq!(session.next_skill_node().unwrap().target_rank, 2);
        session
            .apply(SessionCommand::ToggleSkillNode {
                node_id: "10".into(),
            })
            .expect("rank 2");
        assert_eq!(session.next_skill_node(), None);
        session
            .apply(SessionCommand::ToggleSkillNode {
                node_id: "10".into(),
            })
            .expect("wrap back to 0");
        assert!(
            !session
                .active_progress()
                .allocated_skill_nodes
                .contains_key("10")
        );
    }
}
