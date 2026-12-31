//! Desktop application state (`CompanionApp`), CLI launch argument parser,
//! startup `StateStore::load()` -> `CompanionSession::from_load_outcome()`
//! wiring, and `SessionEffect` interpreter.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use nem_diablo4_core::{
    AppPaths, AppTab, CompanionSession, PersistedState, SessionCommand, SessionEffect,
    SessionError, StateStore,
};

use crate::modals::SettingsUiState;
use crate::self_update::{
    RealExtractor, RealFileOps, RetryPolicy, SelfUpdateConfig, SelfUpdateError, StagedUpdate,
    TargetPlatform, apply_staged_update_with,
};
use crate::self_update_config::diablo4_companion_self_update_config;
use crate::tab_gear_trade::GearTradeUiState;
use crate::tab_paragon::ParagonUiState;
use crate::tab_skill_tree::SkillTreeUiState;
use crate::theme::install_theme;
use crate::updater::{DesktopLauncher, ReleaseInfo, UpdateStatus, Updater};
use crate::window_mode::{FULL_MIN_HEIGHT, FULL_MIN_WIDTH, WindowMode, WindowModeController};
use crate::workers::{BackgroundWorkers, MaxrollJobKind};

const TOAST_DURATION: Duration = Duration::from_secs(4);

/// Parsed CLI launch arguments matching `03-Design.md` Sec 5.2 & Ticket 04.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CliLaunchOptions {
    pub show_version: bool,
    pub data_dir: Option<PathBuf>,
    pub initial_tab: Option<AppTab>,
    pub open_settings_popover: bool,
    pub initial_build_id: Option<String>,
    pub initial_profile_id: Option<String>,
    pub initial_size: Option<[f32; 2]>,
}

/// Pure CLI argument parser shared by `main.rs` and automated tests.
pub fn parse_cli_args<I, S>(args: I) -> CliLaunchOptions
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut out = CliLaunchOptions::default();
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let s = arg.as_ref();
        match s {
            "--version" | "-V" => out.show_version = true,
            "--data-dir" => {
                if let Some(val) = iter.next() {
                    let trimmed = val.as_ref().trim();
                    if !trimmed.is_empty() {
                        out.data_dir = Some(PathBuf::from(trimmed));
                    }
                }
            }
            "--tab" => {
                if let Some(val) = iter.next() {
                    out.initial_tab = parse_tab_arg(val.as_ref());
                }
            }
            "--popover" => {
                if let Some(val) = iter.next()
                    && val.as_ref().trim().eq_ignore_ascii_case("settings")
                {
                    out.open_settings_popover = true;
                }
            }
            "--build" => {
                if let Some(val) = iter.next() {
                    let trimmed = val.as_ref().trim();
                    if !trimmed.is_empty() {
                        out.initial_build_id = Some(trimmed.to_string());
                    }
                }
            }
            "--profile" => {
                if let Some(val) = iter.next() {
                    let trimmed = val.as_ref().trim();
                    if !trimmed.is_empty() {
                        out.initial_profile_id = Some(trimmed.to_string());
                    }
                }
            }
            "--size" => {
                if let Some(val) = iter.next() {
                    out.initial_size = parse_size_arg(val.as_ref());
                }
            }
            _ => {}
        }
    }
    out
}

fn parse_tab_arg(raw: &str) -> Option<AppTab> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "guide" | "build-guide" | "build_guide" => Some(AppTab::BuildGuide),
        "2" | "skills" | "skill-tree" | "skill_tree" => Some(AppTab::SkillTree),
        "3" | "paragon" => Some(AppTab::Paragon),
        "4" | "gear" | "gear-trade" | "gear_trade" | "trade" => Some(AppTab::GearAndTrade),
        _ => None,
    }
}

fn parse_size_arg(raw: &str) -> Option<[f32; 2]> {
    let lower = raw.trim().to_ascii_lowercase();
    let (w_str, h_str) = lower.split_once('x')?;
    let w = w_str.trim().parse::<f32>().ok()?;
    let h = h_str.trim().parse::<f32>().ok()?;
    if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 && w <= 7680.0 && h <= 4320.0 {
        Some([w.max(FULL_MIN_WIDTH), h.max(FULL_MIN_HEIGHT)])
    } else {
        None
    }
}

/// Active modal dialog owned by the desktop shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveModal {
    ImportMaxroll {
        url_input: String,
        error: Option<String>,
        status: Option<String>,
    },
    AttachCompanion {
        target_build_id: String,
        target_build_name: String,
        url_input: String,
        error: Option<String>,
        status: Option<String>,
    },
    RenameBuild {
        build_id: String,
        name_input: String,
        error: Option<String>,
    },
    ImportJson {
        json_input: String,
        error: Option<String>,
    },
    ConfirmDelete {
        build_id: String,
        build_name: String,
        error: Option<String>,
    },
    CustomLootFilter {
        preset_id: Option<String>,
        name_input: String,
        code_input: String,
        error: Option<String>,
    },
}

/// Ephemeral non-blocking status toast.
#[derive(Debug, Clone)]
pub struct ToastMessage {
    pub text: String,
    pub is_error: bool,
    pub expires_at: Instant,
}

/// Why disk persistence is currently blocked (protects `state.json` and `.bak`
/// against accidental overwrite after a newer-schema or startup read error).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageBlockReason {
    NewerSchema { found: u32, supported: u32 },
    ReadError(String),
}

/// Root `eframe::App` state orchestrating `CompanionSession`, `StateStore`,
/// background Maxroll import workers, and shell UI state.
pub struct CompanionApp {
    pub session: CompanionSession,
    pub paths: AppPaths,
    pub store: StateStore,
    /// Set to `true` when startup encounters `LoadOutcome::IncompatibleNewerSchema`
    /// or a `state.json` read error so we refuse to overwrite `state.json` or `.bak`.
    pub storage_write_blocked: bool,
    /// Detailed reason when `storage_write_blocked` is active.
    pub storage_block_reason: Option<StorageBlockReason>,
    /// Persistent startup notice (set on `RecoveredFromBackup`, `DoubleCorrupt`,
    /// `IncompatibleNewerSchema`, or storage I/O failure; `None` on `Loaded` / `NotFound`).
    pub startup_warning: Option<String>,
    pub toast: Option<ToastMessage>,
    pub brand_icon_tex: Option<egui::TextureHandle>,
    pub cli_data_dir: Option<PathBuf>,
    pub window_mode: WindowModeController,
    pub updater: Updater,
    pub settings_popover_open: bool,
    pub settings_ui: SettingsUiState,
    pub active_modal: Option<ActiveModal>,
    pub rail_leveling_open: bool,
    pub rail_endgame_open: bool,
    pub skill_tree_ui: SkillTreeUiState,
    pub paragon_ui: ParagonUiState,
    pub gear_trade_ui: GearTradeUiState,
    pub workers: BackgroundWorkers,
}

impl CompanionApp {
    /// Loads state from `store`, persisting recovered backup state immediately back
    /// to `state.json` (`SP1`) and blocking writes on read errors or newer schemas (`SP2`).
    fn load_startup_state(
        store: &StateStore,
    ) -> (CompanionSession, Option<String>, Option<StorageBlockReason>) {
        match store.load() {
            Ok(outcome) => {
                let recovered_from_backup = matches!(
                    &outcome,
                    nem_diablo4_core::LoadOutcome::RecoveredFromBackup(_)
                );
                match CompanionSession::from_load_outcome(outcome) {
                    Ok((session, mut warning)) => {
                        if recovered_from_backup {
                            if let Err(save_err) = store.save(session.persisted_state()) {
                                let msg = format!(
                                    "Recovered from backup, but could not restore state.json ({save_err}). Saving is blocked so your backup is not overwritten."
                                );
                                return (
                                    session,
                                    Some(msg),
                                    Some(StorageBlockReason::ReadError(save_err.to_string())),
                                );
                            }
                            warning = Some(
                                "Recovered saved state from backup and restored state.json safely."
                                    .to_string(),
                            );
                        }
                        (session, warning, None)
                    }
                    Err(SessionError::IncompatibleNewerSchema { found, supported }) => (
                        CompanionSession::from_persisted(PersistedState::default()),
                        Some(format!(
                            "Read-only safety mode: state.json uses schema v{found} (supported: v{supported}). Saving is blocked so your newer data is not overwritten."
                        )),
                        Some(StorageBlockReason::NewerSchema { found, supported }),
                    ),
                    Err(err) => (
                        CompanionSession::from_persisted(PersistedState::default()),
                        Some(format!(
                            "Read-only safety mode: startup session error ({err}). Saving is blocked until a load succeeds or you reset."
                        )),
                        Some(StorageBlockReason::ReadError(err.to_string())),
                    ),
                }
            }
            Err(err) => (
                CompanionSession::from_persisted(PersistedState::default()),
                Some(format!(
                    "Read-only safety mode: could not read saved state.json ({err}). Saving is blocked so your saved data and backup are not overwritten."
                )),
                Some(StorageBlockReason::ReadError(err.to_string())),
            ),
        }
    }

    /// Initializes theme, loads persisted state via `StateStore::load()` ->
    /// `CompanionSession::from_load_outcome()`, and prepares the shell.
    pub fn new(ctx: &egui::Context, paths: AppPaths) -> Self {
        install_theme(ctx);
        let store = StateStore::from_paths(&paths);

        let (session, startup_warning, storage_block_reason) = Self::load_startup_state(&store);
        let storage_write_blocked = storage_block_reason.is_some();

        let toast = startup_warning.as_ref().map(|msg| ToastMessage {
            text: msg.clone(),
            is_error: storage_write_blocked,
            expires_at: Instant::now() + Duration::from_secs(8),
        });

        let auto_check_updates = session.persisted_state().check_updates_on_startup;
        let window_mode = WindowModeController::load_from_dir(&paths.data_dir);
        let updater = Updater::spawn(ctx.clone(), auto_check_updates);
        let settings_ui =
            SettingsUiState::from_template(&session.persisted_state().trade_settings.template);

        Self {
            session,
            paths,
            store,
            storage_write_blocked,
            storage_block_reason,
            startup_warning,
            toast,
            brand_icon_tex: None,
            cli_data_dir: None,
            window_mode,
            updater,
            settings_popover_open: false,
            settings_ui,
            active_modal: None,
            rail_leveling_open: true,
            rail_endgame_open: true,
            skill_tree_ui: SkillTreeUiState::default(),
            paragon_ui: ParagonUiState::default(),
            gear_trade_ui: GearTradeUiState::default(),
            workers: BackgroundWorkers::new(),
        }
    }

    /// Retries loading `state.json` (or `.bak`) after a startup read error,
    /// re-enabling persistence if the load succeeds.
    pub fn retry_load_state(&mut self) -> bool {
        let (session, warning, block_reason) = Self::load_startup_state(&self.store);
        self.session = session;
        self.startup_warning = warning.clone();
        self.storage_block_reason = block_reason;
        self.storage_write_blocked = self.storage_block_reason.is_some();
        self.settings_ui
            .sync_from_template(&self.session.persisted_state().trade_settings.template);
        self.gear_trade_ui.note_dirty = false;
        self.gear_trade_ui.note_draft_key = None;
        if self.storage_write_blocked {
            if let Some(msg) = warning {
                self.show_toast(msg, true);
            }
            false
        } else {
            self.show_toast("Reloaded saved state; saving is re-enabled.", false);
            true
        }
    }

    /// Explicitly resets to default Season 16 starters and re-enables persistence
    /// ONLY when blocked by a read error (never permitted for `NewerSchema`).
    pub fn reset_after_read_error(&mut self) -> bool {
        if !matches!(
            self.storage_block_reason,
            Some(StorageBlockReason::ReadError(_))
        ) {
            return false;
        }
        let fresh = CompanionSession::from_persisted(PersistedState::default());
        match self.store.save(fresh.persisted_state()) {
            Ok(_) => {
                self.session = fresh;
                self.storage_block_reason = None;
                self.storage_write_blocked = false;
                self.startup_warning = None;
                self.settings_ui
                    .sync_from_template(&self.session.persisted_state().trade_settings.template);
                self.gear_trade_ui.note_dirty = false;
                self.gear_trade_ui.note_draft_key = None;
                self.show_toast(
                    "Reset to default Season 16 starters; saving is re-enabled.",
                    false,
                );
                true
            }
            Err(err) => {
                self.show_toast(
                    format!("Reset failed (file still locked/unwritable): {err}"),
                    true,
                );
                false
            }
        }
    }

    /// Projects a Tab 2 world-space Skill Tree coordinate into its last rendered screen position.
    pub fn skill_tree_screen_pos_for_world(&self, world: (f32, f32)) -> Option<egui::Pos2> {
        self.skill_tree_ui.screen_pos_for_world(world)
    }

    /// Projects an unrotated Tab 3 Paragon `(board_id, row, col)` cell into its last rendered screen position.
    pub fn paragon_screen_pos_for_cell(
        &self,
        board_id: &str,
        row: u8,
        col: u8,
    ) -> Option<egui::Pos2> {
        self.paragon_ui.screen_pos_for_cell(board_id, row, col)
    }

    /// Applies CLI launch overrides (`--data-dir`, `--build`, `--profile`, `--tab`, `--popover settings`)
    /// without mutating disk persistence unless the user subsequently makes changes.
    pub fn apply_startup_overrides(&mut self, cli: &CliLaunchOptions) {
        self.cli_data_dir = cli.data_dir.clone();
        if let Some(build_id) = &cli.initial_build_id {
            let _ = self.session.apply(SessionCommand::SelectBuild {
                build_id: build_id.clone(),
            });
        }
        if let Some(profile_id) = &cli.initial_profile_id {
            let _ = self.session.apply(SessionCommand::SelectProfile {
                profile_id: profile_id.clone(),
            });
        }
        if let Some(tab) = cli.initial_tab {
            let _ = self.session.apply(SessionCommand::SetActiveTab { tab });
        }
        if cli.open_settings_popover {
            self.settings_popover_open = true;
        }
    }

    /// Builds the Option A1 `SelfUpdateConfig` for `Nemreaper/Nem-Diablo4-Companion`.
    pub fn self_update_config(&self) -> SelfUpdateConfig {
        diablo4_companion_self_update_config(
            self.paths.data_dir.clone(),
            self.cli_data_dir.as_deref(),
        )
    }

    /// Toggles between Full window mode and Always-on-Top Compact Mini-Bar (`540x46`).
    pub fn toggle_window_mode(&mut self, ctx: &egui::Context) {
        if self.updater.install_in_progress() {
            return;
        }
        let _ = self.flush_pending_slot_note_draft();
        let cmds = self.window_mode.toggle();
        if self.window_mode.is_minibar() {
            self.settings_popover_open = false;
            self.active_modal = None;
        }
        WindowModeController::apply_commands(ctx, cmds);
        let _ = self.window_mode.save_atomic(&self.paths.data_dir);
    }

    /// Explicitly switches between `WindowMode::Full` and `WindowMode::MiniBar`.
    pub fn set_window_mode(&mut self, ctx: &egui::Context, target: WindowMode) {
        if self.updater.install_in_progress() {
            return;
        }
        let _ = self.flush_pending_slot_note_draft();
        let cmds = self.window_mode.set_mode(target);
        if self.window_mode.is_minibar() {
            self.settings_popover_open = false;
            self.active_modal = None;
        }
        WindowModeController::apply_commands(ctx, cmds);
        let _ = self.window_mode.save_atomic(&self.paths.data_dir);
    }

    /// Handles manual Settings `Check Updates` / `Update vX` / `Install vX` / `Retry Update` click.
    pub fn handle_update_action_click(&mut self) {
        if self.updater.install_in_progress() {
            return;
        }
        match self.updater.status.clone() {
            UpdateStatus::Idle | UpdateStatus::UpToDate => {
                self.updater.start_check(true);
            }
            UpdateStatus::Available(info) => {
                let cfg = self.self_update_config();
                self.updater.start_download(info, cfg);
            }
            UpdateStatus::ReadyToInstall { .. } => {
                let _ = self.flush_pending_slot_note_draft();
                let _ = self.updater.arm_deferred_install();
            }
            UpdateStatus::Error {
                retry_info: Some(info),
                can_retry: true,
                ..
            } => {
                let cfg = self.self_update_config();
                self.updater.start_download(info, cfg);
            }
            UpdateStatus::Error { .. } => {
                self.updater.start_check(true);
            }
            UpdateStatus::Checking { .. }
            | UpdateStatus::Downloading { .. }
            | UpdateStatus::Verifying { .. }
            | UpdateStatus::Installing { .. } => {}
        }
    }

    /// Flushes any dirty Tab 4 slot note draft into session state and persists
    /// `state.json` before executing a staged self-update install (`PS1`).
    pub fn prepare_state_for_self_update_install(&mut self) -> Result<(), String> {
        let _ = self.apply_pending_slot_note_draft_to_session();
        if !self.storage_write_blocked {
            self.store
                .save(self.session.persisted_state())
                .map_err(|err| err.to_string())?;
        }
        Ok(())
    }

    fn execute_staged_install(
        &mut self,
        ctx: &egui::Context,
        info: ReleaseInfo,
        staged: StagedUpdate,
    ) {
        if let Err(flush_err) = self.prepare_state_for_self_update_install() {
            self.updater
                .finish_install_error(info, SelfUpdateError::SwapFailed(flush_err));
            return;
        }

        self.workers.release_all();
        self.updater.shutdown_check_worker();

        let cfg = self.self_update_config();
        let current_cwd = std::env::current_dir().ok();
        let res = apply_staged_update_with(
            &cfg,
            TargetPlatform::current(),
            &staged,
            std::process::id(),
            current_cwd.as_deref(),
            RetryPolicy::production_swap(),
            &RealFileOps,
            &RealExtractor,
            &DesktopLauncher,
        );
        match res {
            Ok(()) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(err) => {
                self.updater.restart_check_worker();
                self.updater.finish_install_error(info, err);
            }
        }
    }

    pub fn show_toast(&mut self, text: impl Into<String>, is_error: bool) {
        self.toast = Some(ToastMessage {
            text: text.into(),
            is_error,
            expires_at: Instant::now() + TOAST_DURATION,
        });
    }

    fn persist_state_if_allowed(&mut self) {
        if self.storage_write_blocked {
            let reason_msg = match &self.storage_block_reason {
                Some(StorageBlockReason::NewerSchema { .. }) => {
                    "Save skipped: state.json is a newer schema version (read-only mode)."
                }
                Some(StorageBlockReason::ReadError(_)) | None => {
                    "Save skipped: state.json could not be read at startup (read-only safety mode)."
                }
            };
            self.show_toast(reason_msg, true);
        } else if let Err(err) = self.store.save(self.session.persisted_state()) {
            self.show_toast(format!("Failed to save state: {err}"), true);
        }
    }

    fn apply_pending_slot_note_draft_to_session(&mut self) -> Result<bool, SessionError> {
        if !self.gear_trade_ui.note_dirty {
            return Ok(false);
        }
        let Some((build_id, is_leveling, slot)) = self.gear_trade_ui.note_draft_key.clone() else {
            self.gear_trade_ui.note_dirty = false;
            return Ok(false);
        };
        let note = self.gear_trade_ui.note_draft_text.clone();
        self.gear_trade_ui.note_dirty = false;
        match self.session.apply(SessionCommand::SetSlotNoteFor {
            build_id,
            is_leveling,
            slot,
            note,
        }) {
            Ok(_) => Ok(true),
            Err(err) => {
                self.show_toast(err.to_string(), true);
                Err(err)
            }
        }
    }

    /// Flushes any dirty Tab 4 slot note draft into its exact original
    /// `(build_id, is_leveling, slot)` in session state and persists to disk
    /// when `!storage_write_blocked` (`PS1`).
    pub fn flush_pending_slot_note_draft(&mut self) -> Result<bool, SessionError> {
        let flushed = self.apply_pending_slot_note_draft_to_session()?;
        if flushed {
            self.persist_state_if_allowed();
        }
        Ok(flushed)
    }

    /// Single command dispatch seam: flushes any pending Tab 4 slot note draft
    /// to its original `(build_id, is_leveling, slot)` first, applies `cmd` on
    /// `CompanionSession`, and executes all returned `SessionEffect`s.
    pub fn dispatch(
        &mut self,
        ctx: &egui::Context,
        cmd: SessionCommand,
    ) -> Result<(), SessionError> {
        let _ = self.flush_pending_slot_note_draft();
        match self.session.apply(cmd) {
            Ok(outcome) => {
                self.execute_effects(ctx, outcome.effects);
                Ok(())
            }
            Err(err) => {
                self.show_toast(err.to_string(), true);
                Err(err)
            }
        }
    }

    /// Interprets pure `SessionEffect` declarations emitted by `nem-diablo4-core`.
    pub fn execute_effects(&mut self, ctx: &egui::Context, effects: Vec<SessionEffect>) {
        for effect in effects {
            match effect {
                SessionEffect::PersistState => {
                    self.persist_state_if_allowed();
                }
                SessionEffect::OpenBrowserUrl(url) => {
                    ctx.open_url(egui::OpenUrl::new_tab(url));
                }
                SessionEffect::CopyToClipboard { text, .. } => {
                    ctx.copy_text(text);
                }
                SessionEffect::ShowToast(msg) => {
                    self.show_toast(msg, false);
                }
            }
        }
    }

    /// Exports the active build pack JSON envelope and copies it to clipboard.
    pub fn export_active_build_json(&mut self, ctx: &egui::Context) {
        let _ = self.flush_pending_slot_note_draft();
        let build_id = self.session.active_build().id.clone();
        let build_name = self.session.active_build().name.clone();
        match self.session.export_build_json(&build_id) {
            Ok(json) => {
                ctx.copy_text(json);
                self.show_toast(
                    format!("Copied JSON backup for '{build_name}' to clipboard."),
                    false,
                );
            }
            Err(err) => {
                self.show_toast(format!("Export failed: {err}"), true);
            }
        }
    }

    /// Polls any in-flight background Maxroll import thread and Option A1 updater cleanly.
    pub fn poll_workers(&mut self, ctx: &egui::Context) {
        self.updater.poll();
        if self.updater.take_pending_auto_install() {
            let _ = self.updater.arm_deferred_install();
        }
        if let Some((info, staged)) = self.updater.take_ready_deferred_install() {
            self.execute_staged_install(ctx, info, staged);
            return;
        }

        if let Some(outcome) = self.workers.poll_maxroll_import() {
            match outcome.result {
                Ok(receipt) => {
                    let cache_note = if receipt.from_cache {
                        format!("cached (TTL {}s)", receipt.cache_ttl_secs)
                    } else {
                        format!("fresh fetch (TTL {}s)", receipt.cache_ttl_secs)
                    };
                    let cmd = match outcome.kind {
                        MaxrollJobKind::NewBuild => {
                            SessionCommand::ImportBuildPack { pack: receipt.pack }
                        }
                        MaxrollJobKind::AttachCompanion { target_build_id } => {
                            SessionCommand::AttachCompanionGuide {
                                build_id: target_build_id,
                                companion_pack: receipt.pack,
                            }
                        }
                    };
                    match self.dispatch(ctx, cmd) {
                        Ok(()) => {
                            let active_name = self.session.active_build().name.clone();
                            self.active_modal = None;
                            self.show_toast(
                                format!("Loaded '{active_name}' via Maxroll ({cache_note})."),
                                false,
                            );
                        }
                        Err(err) => {
                            if let Some(
                                ActiveModal::ImportMaxroll { error, status, .. }
                                | ActiveModal::AttachCompanion { error, status, .. },
                            ) = &mut self.active_modal
                            {
                                *status = None;
                                *error = Some(err.to_string());
                            }
                        }
                    }
                }
                Err(err) => {
                    if let Some(
                        ActiveModal::ImportMaxroll { error, status, .. }
                        | ActiveModal::AttachCompanion { error, status, .. },
                    ) = &mut self.active_modal
                    {
                        *status = None;
                        *error = Some(err.to_string());
                    } else {
                        self.show_toast(format!("Maxroll import failed: {err}"), true);
                    }
                }
            }
        }
    }

    /// Processes `Ctrl+1..4` top-level tab switching shortcuts when no text box has focus.
    pub fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let shortcuts = [
            (Key::Num1, AppTab::BuildGuide),
            (Key::Num2, AppTab::SkillTree),
            (Key::Num3, AppTab::Paragon),
            (Key::Num4, AppTab::GearAndTrade),
        ];
        for (key, tab) in shortcuts {
            let sc = KeyboardShortcut::new(Modifiers::COMMAND, key);
            if ctx.input_mut(|i| i.consume_shortcut(&sc)) {
                let _ = self.dispatch(ctx, SessionCommand::SetActiveTab { tab });
                break;
            }
        }
    }

    /// Clears expired toasts cleanly.
    pub fn prune_expired_toast(&mut self) {
        if let Some(t) = &self.toast
            && Instant::now() >= t.expires_at
        {
            self.toast = None;
        }
    }

    /// Renders the complete desktop shell inside `ui` (shared by `eframe::App::ui`
    /// and headless `egui::Context::run_ui` frame verification tests).
    pub fn render_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) {
            let _ = self.flush_pending_slot_note_draft();
        }
        self.poll_workers(&ctx);

        let (outer_pos, inner_size) = ctx.input(|i| {
            let vp = i.viewport();
            (
                vp.outer_rect.map(|r| r.min),
                vp.inner_rect.map(|r| r.size()),
            )
        });
        self.window_mode.observe_viewport(outer_pos, inner_size);

        if self.window_mode.is_minibar() {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(crate::theme::BG_RAIL)
                        .inner_margin(egui::Margin::ZERO),
                )
                .show(ui, |ui| {
                    crate::mini_bar::render_mini_bar(self, ui, &ctx);
                });
            self.prune_expired_toast();
            if self.updater.has_deferred_install() {
                self.updater.mark_deferred_install_painted();
                ctx.request_repaint();
            }
            return;
        }

        self.handle_keyboard_shortcuts(&ctx);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(crate::theme::BG_CANVAS)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                // 1. Canonical 52px Topbar (zero 5-color rainbow bar).
                crate::top_bar::render_top_bar(self, ui, &ctx);

                // 2. Optional Startup Warning Banner (`RecoveredFromBackup`, `DoubleCorrupt`, `IncompatibleNewerSchema`).
                crate::top_bar::render_startup_warning_banner(self, ui);

                // 3. Persistent Collapsible Command Rail + Active Tab Workspace.
                let outer_w = ui.available_width().floor().max(320.0);
                let outer_h = ui.available_height().floor().max(260.0);
                let rail_collapsed = self.session.persisted_state().rail_collapsed;
                let rail_w =
                    crate::window_mode::compute_command_rail_width(outer_w, rail_collapsed);
                let right_outer_w = (outer_w - rail_w).floor().max(240.0);
                let pad = if outer_w >= crate::window_mode::RAIL_BREAKPOINT_W {
                    10.0_f32
                } else {
                    8.0_f32
                };

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;

                    ui.allocate_ui_with_layout(
                        egui::vec2(rail_w, outer_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            crate::command_rail::render_command_rail(
                                self, ui, &ctx, rail_w, outer_h,
                            );
                        },
                    );

                    ui.allocate_ui_with_layout(
                        egui::vec2(right_outer_w, outer_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_min_size(egui::vec2(right_outer_w, outer_h));
                            ui.set_max_size(egui::vec2(right_outer_w, outer_h));
                            egui::Frame::new()
                                .fill(crate::theme::BG_CANVAS)
                                .inner_margin(egui::Margin::same(pad as i8))
                                .show(ui, |ui| {
                                    let work_w = (right_outer_w - pad * 2.0).floor().max(220.0);
                                    let work_h = (outer_h - pad * 2.0).floor().max(220.0);
                                    ui.set_min_size(egui::vec2(work_w, work_h));
                                    ui.set_max_size(egui::vec2(work_w, work_h));
                                    ui.spacing_mut().item_spacing.y = 0.0;

                                    match self.session.active_tab() {
                                        AppTab::BuildGuide => {
                                            crate::tab_guide::render_build_guide_tab(
                                                self, ui, &ctx, work_w, work_h,
                                            );
                                        }
                                        AppTab::SkillTree => {
                                            crate::tab_skill_tree::render_skill_tree_tab(
                                                self, ui, &ctx, outer_w, work_w, work_h,
                                            );
                                        }
                                        AppTab::Paragon => {
                                            crate::tab_paragon::render_paragon_tab(
                                                self, ui, &ctx, outer_w, work_w, work_h,
                                            );
                                        }
                                        AppTab::GearAndTrade => {
                                            crate::tab_gear_trade::render_gear_trade_tab(
                                                self, ui, &ctx, outer_w, work_w, work_h,
                                            );
                                        }
                                    }
                                });
                        },
                    );
                });
            });

        // Floating modals, Settings popover, and non-blocking toast.
        crate::modals::render_active_modal(self, &ctx);
        crate::modals::render_settings_popover(self, &ctx);
        crate::modals::render_toast(self, &ctx);

        if self.updater.has_deferred_install() {
            self.updater.mark_deferred_install_painted();
            ctx.request_repaint();
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            let _ = self.flush_pending_slot_note_draft();
        }
    }
}

impl eframe::App for CompanionApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render_ui(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.flush_pending_slot_note_draft();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Arc;

    use nem_diablo4_core::{Clock, MaxrollError, MaxrollHttpResponse, MaxrollTransport};

    #[test]
    fn cli_parser_handles_all_ticket04_flags_and_clamps_minimum_size() {
        let cli = parse_cli_args([
            "--version",
            "--data-dir",
            "C:/tmp/d4-test",
            "--tab",
            "paragon",
            "--popover",
            "settings",
            "--build",
            "starter_rogue_barrage",
            "--profile",
            "endgame_starter",
            "--size",
            "960x600",
        ]);
        assert!(cli.show_version);
        assert_eq!(cli.data_dir, Some(PathBuf::from("C:/tmp/d4-test")));
        assert_eq!(cli.initial_tab, Some(AppTab::Paragon));
        assert!(cli.open_settings_popover);
        assert_eq!(
            cli.initial_build_id.as_deref(),
            Some("starter_rogue_barrage")
        );
        assert_eq!(cli.initial_profile_id.as_deref(), Some("endgame_starter"));
        assert_eq!(cli.initial_size, Some([960.0, 600.0]));

        // Numeric and named tab aliases
        assert_eq!(
            parse_cli_args(["--tab", "1"]).initial_tab,
            Some(AppTab::BuildGuide)
        );
        assert_eq!(
            parse_cli_args(["--tab", "guide"]).initial_tab,
            Some(AppTab::BuildGuide)
        );
        assert_eq!(
            parse_cli_args(["--tab", "2"]).initial_tab,
            Some(AppTab::SkillTree)
        );
        assert_eq!(
            parse_cli_args(["--tab", "skills"]).initial_tab,
            Some(AppTab::SkillTree)
        );
        assert_eq!(
            parse_cli_args(["--tab", "3"]).initial_tab,
            Some(AppTab::Paragon)
        );
        assert_eq!(
            parse_cli_args(["--tab", "4"]).initial_tab,
            Some(AppTab::GearAndTrade)
        );
        assert_eq!(
            parse_cli_args(["--tab", "gear"]).initial_tab,
            Some(AppTab::GearAndTrade)
        );

        // Enforces 960x600 minimum inner size on undersized --size
        assert_eq!(
            parse_cli_args(["--size", "800x500"]).initial_size,
            Some([960.0, 600.0])
        );
    }

    #[test]
    fn startup_surfaces_backup_corrupt_warnings_and_blocks_overwrite_on_newer_schema() {
        let ctx = egui::Context::default();

        // 1. Fresh install (`NotFound`) -> silent (no warning), seeds 4 Season 16 starters.
        let fresh_dir = tempfile::tempdir().expect("tempdir");
        let fresh_app = CompanionApp::new(
            &ctx,
            AppPaths::with_data_dir(fresh_dir.path().to_path_buf()),
        );
        assert!(fresh_app.startup_warning.is_none());
        assert!(!fresh_app.storage_write_blocked);
        assert_eq!(fresh_app.session.persisted_state().builds.len(), 4);

        // 2. Clean `Loaded` state -> silent (no warning).
        let loaded_dir = tempfile::tempdir().expect("tempdir");
        let loaded_store = StateStore::new(loaded_dir.path().to_path_buf());
        loaded_store
            .save(fresh_app.session.persisted_state())
            .expect("save valid state");
        let loaded_app = CompanionApp::new(
            &ctx,
            AppPaths::with_data_dir(loaded_dir.path().to_path_buf()),
        );
        assert!(loaded_app.startup_warning.is_none());
        assert!(!loaded_app.storage_write_blocked);

        // 3. `RecoveredFromBackup` -> warning toast surfaced, state recovered.
        let bak_dir = tempfile::tempdir().expect("tempdir");
        let bak_store = StateStore::new(bak_dir.path().to_path_buf());
        bak_store
            .save(fresh_app.session.persisted_state())
            .expect("save v1");
        let mut modified_state = fresh_app.session.persisted_state().clone();
        modified_state.rail_collapsed = true;
        bak_store
            .save(&modified_state)
            .expect("save v2 rotates .bak");
        fs::write(bak_dir.path().join("state.json"), b"{corrupt primary").expect("corrupt primary");
        let bak_app =
            CompanionApp::new(&ctx, AppPaths::with_data_dir(bak_dir.path().to_path_buf()));
        assert!(bak_app.startup_warning.is_some());
        assert!(!bak_app.storage_write_blocked);

        // 4. Corrupt primary with no backup (`DoubleCorrupt`) -> warning surfaced.
        let corrupt_dir = tempfile::tempdir().expect("tempdir");
        fs::write(corrupt_dir.path().join("state.json"), b"{bad json").expect("write corrupt");
        let corrupt_app = CompanionApp::new(
            &ctx,
            AppPaths::with_data_dir(corrupt_dir.path().to_path_buf()),
        );
        assert!(corrupt_app.startup_warning.is_some());
        assert!(!corrupt_app.storage_write_blocked);

        // 3. Incompatible newer schema -> read-only mode blocks overwrite on disk!
        let newer_dir = tempfile::tempdir().expect("tempdir");
        let newer_json = br#"{"schema_version": 99, "active_build_id": "future"}"#;
        let state_path = newer_dir.path().join("state.json");
        fs::write(&state_path, newer_json).expect("write v99");
        let mut newer_app = CompanionApp::new(
            &ctx,
            AppPaths::with_data_dir(newer_dir.path().to_path_buf()),
        );
        assert!(newer_app.storage_write_blocked);
        assert!(
            newer_app
                .startup_warning
                .as_deref()
                .unwrap_or("")
                .contains("v99")
        );

        // Dispatching a persisting command must NOT overwrite state.json!
        newer_app
            .dispatch(&ctx, SessionCommand::SetLevel { level: 12 })
            .expect("in-memory apply succeeds");
        assert_eq!(fs::read(&state_path).expect("read untouched"), newer_json);
    }

    #[test]
    fn poll_workers_surfaces_clear_modal_error_when_background_fetch_fails() {
        struct FailTransport;
        impl MaxrollTransport for FailTransport {
            fn fetch_https(&self, _: &str, _: usize) -> Result<MaxrollHttpResponse, MaxrollError> {
                Err(MaxrollError::Network("offline".into()))
            }
        }
        struct ZeroClock;
        impl Clock for ZeroClock {
            fn now_unix_secs(&self) -> u64 {
                1_700_000_000
            }
        }

        let dir = tempfile::tempdir().expect("tempdir");
        let ctx = egui::Context::default();
        let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
        app.active_modal = Some(ActiveModal::ImportMaxroll {
            url_input: "https://maxroll.gg/d4/planner/pp1us908".into(),
            error: None,
            status: Some("Fetching...".into()),
        });
        app.workers
            .start_maxroll_import_with(
                ctx.clone(),
                "https://maxroll.gg/d4/planner/pp1us908".into(),
                app.paths.maxroll_cache_dir(),
                MaxrollJobKind::NewBuild,
                Arc::new(FailTransport),
                Arc::new(ZeroClock),
            )
            .expect("spawn");

        let deadline = Instant::now() + Duration::from_secs(5);
        while app.workers.is_maxroll_importing() {
            app.poll_workers(&ctx);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        app.poll_workers(&ctx);

        match &app.active_modal {
            Some(ActiveModal::ImportMaxroll { error, status, .. }) => {
                assert!(status.is_none());
                assert!(error.as_deref().unwrap_or("").contains("offline"));
            }
            other => panic!("expected ImportMaxroll modal with error, got {other:?}"),
        }
    }

    #[test]
    fn g2_sp1_two_launch_backup_recovery_persists_recovered_level_41_and_keeps_bak_intact() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::with_data_dir(dir.path().to_path_buf());
        let ctx = egui::Context::default();

        // Save Level 41 -> save Level 42 so state.json.bak holds Level 41.
        {
            let mut app = CompanionApp::new(&ctx, paths.clone());
            app.dispatch(&ctx, SessionCommand::SetLevel { level: 41 })
                .expect("set level 41");
            app.dispatch(&ctx, SessionCommand::SetLevel { level: 42 })
                .expect("set level 42 rotates Level 41 into .bak");
        }

        let state_path = dir.path().join("state.json");
        let bak_path = dir.path().join("state.json.bak");
        let bak_before = fs::read(&bak_path).expect("bak exists after second save");

        // Corrupt primary state.json.
        fs::write(&state_path, b"{corrupted primary payload").expect("corrupt primary");

        // Launch 1: recovers Level 41 from .bak AND writes it back to state.json without clobbering .bak.
        {
            let launch1 = CompanionApp::new(&ctx, paths.clone());
            assert_eq!(launch1.session.active_progress().level, 41);
            assert!(launch1.startup_warning.is_some());
            assert!(!launch1.storage_write_blocked);
            assert!(state_path.exists(), "launch 1 must restore state.json");
            assert!(dir.path().join("state.json.corrupt").exists());
            assert_eq!(
                fs::read(&bak_path).expect("read bak after launch 1"),
                bak_before,
                ".bak must remain intact after launch 1 recovery"
            );
        }

        // Launch 2: loads Level 41 cleanly as Loaded with zero warning and .bak still intact.
        {
            let launch2 = CompanionApp::new(&ctx, paths.clone());
            assert_eq!(launch2.session.active_progress().level, 41);
            assert!(
                launch2.startup_warning.is_none(),
                "launch 2 must load cleanly without recovery warning"
            );
            assert!(!launch2.storage_write_blocked);
            assert_eq!(
                fs::read(&bak_path).expect("read bak after launch 2"),
                bak_before,
                ".bak must remain intact after launch 2"
            );
        }
    }

    #[test]
    fn g2_sp2_read_error_at_startup_blocks_persistence_and_preserves_state_and_bak() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::with_data_dir(dir.path().to_path_buf());
        let ctx = egui::Context::default();

        // Save Level 41 -> save Level 42 so both state.json (Lv 42) and state.json.bak (Lv 41) exist.
        {
            let mut app = CompanionApp::new(&ctx, paths.clone());
            app.dispatch(&ctx, SessionCommand::SetLevel { level: 41 })
                .expect("set level 41");
            app.dispatch(&ctx, SessionCommand::SetLevel { level: 42 })
                .expect("set level 42");
        }

        let state_path = dir.path().join("state.json");
        let bak_path = dir.path().join("state.json.bak");
        let state_before = fs::read(&state_path).expect("read state before lock");
        let bak_before = fs::read(&bak_path).expect("read bak before lock");

        // Hold an exclusive lock on state.json on Windows (or simulate unreadable directory on non-Windows).
        #[cfg(windows)]
        let lock_guard = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&state_path)
                .expect("lock state.json exclusively")
        };

        #[cfg(not(windows))]
        {
            fs::remove_file(&state_path).expect("remove state.json");
            fs::create_dir(&state_path).expect("replace with directory to force read error");
        }

        let mut blocked_app = CompanionApp::new(&ctx, paths.clone());
        assert!(
            blocked_app.storage_write_blocked,
            "startup read error must block persistence"
        );
        assert!(matches!(
            blocked_app.storage_block_reason,
            Some(StorageBlockReason::ReadError(_))
        ));
        assert!(blocked_app.startup_warning.is_some());

        // Dispatch multiple persisting mutations while blocked: must NEVER overwrite state.json or .bak.
        blocked_app
            .dispatch(&ctx, SessionCommand::SetLevel { level: 5 })
            .expect("in-memory apply works");
        blocked_app
            .dispatch(&ctx, SessionCommand::SetLevel { level: 6 })
            .expect("second in-memory apply works");

        assert_eq!(
            fs::read(&bak_path).expect("read bak while blocked"),
            bak_before,
            "read-error blocked app must never overwrite .bak"
        );

        #[cfg(windows)]
        {
            drop(lock_guard);
            assert_eq!(
                fs::read(&state_path).expect("read state after unlock"),
                state_before,
                "read-error blocked app must never overwrite state.json"
            );
            // Retry Load succeeds once unlocked and restores Level 42!
            assert!(blocked_app.retry_load_state());
            assert!(!blocked_app.storage_write_blocked);
            assert_eq!(blocked_app.session.active_progress().level, 42);
        }

        #[cfg(not(windows))]
        {
            let _ = state_before;
            fs::remove_dir(&state_path).expect("cleanup dir");
        }
    }

    #[test]
    fn ps1_slot_note_flushes_and_persists_on_minibar_close_self_update_and_respects_write_block() {
        use eframe::App as _;
        use nem_diablo4_core::{GearSlotId, LoadOutcome, PaperDollSlotId};

        let ctx = egui::Context::default();
        let helm = PaperDollSlotId::Gear(GearSlotId::Helm);
        let chest = PaperDollSlotId::Gear(GearSlotId::Chest);
        let gloves = PaperDollSlotId::Gear(GearSlotId::Gloves);
        let boots = PaperDollSlotId::Gear(GearSlotId::Boots);

        // Helper: reload state.json from disk via StateStore and read slot note.
        let load_note = |dir: &std::path::Path,
                         build_id: &str,
                         is_leveling: bool,
                         slot: PaperDollSlotId|
         -> Option<String> {
            let store = StateStore::new(dir.to_path_buf());
            match store.load().expect("reload store") {
                LoadOutcome::Loaded(state) => {
                    let prog = state.progress_by_build.get(build_id)?;
                    let map = if is_leveling {
                        &prog.leveling_checklists
                    } else {
                        &prog.endgame_checklists
                    };
                    map.get(&slot).map(|c| c.notes.clone())
                }
                other => panic!("expected Loaded state on disk, got {other:?}"),
            }
        };

        // 1. Mini-Bar switch flushes dirty draft to exact original (build, phase, slot) on disk.
        {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut app =
                CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
            let build_id = app.session.active_build().id.clone();
            app.gear_trade_ui.note_draft_key = Some((build_id.clone(), true, helm));
            app.gear_trade_ui.note_draft_text = "MiniBar flush note".into();
            app.gear_trade_ui.note_dirty = true;

            app.set_window_mode(&ctx, WindowMode::MiniBar);
            assert!(!app.gear_trade_ui.note_dirty);
            assert_eq!(
                load_note(dir.path(), &build_id, true, helm).as_deref(),
                Some("MiniBar flush note")
            );
        }

        // 2. Window close via `eframe::App::on_exit` flushes and persists to disk.
        {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut app =
                CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
            let build_id = app.session.active_build().id.clone();
            app.gear_trade_ui.note_draft_key = Some((build_id.clone(), true, chest));
            app.gear_trade_ui.note_draft_text = "on_exit flush note".into();
            app.gear_trade_ui.note_dirty = true;

            app.on_exit(None);
            assert!(!app.gear_trade_ui.note_dirty);
            assert_eq!(
                load_note(dir.path(), &build_id, true, chest).as_deref(),
                Some("on_exit flush note")
            );
        }

        // 3. Window close via viewport `close_requested()` in `render_ui` flushes and persists to disk.
        {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut app =
                CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
            let build_id = app.session.active_build().id.clone();
            app.gear_trade_ui.note_draft_key = Some((build_id.clone(), true, gloves));
            app.gear_trade_ui.note_draft_text = "close_requested flush note".into();
            app.gear_trade_ui.note_dirty = true;

            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 820.0),
                )),
                ..Default::default()
            };
            raw.viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .events
                .push(egui::ViewportEvent::Close);
            let mut out = ctx.run_ui(raw, |ui| {
                app.render_ui(ui);
            });
            out.textures_delta.clear();
            assert!(!app.gear_trade_ui.note_dirty);
            assert_eq!(
                load_note(dir.path(), &build_id, true, gloves).as_deref(),
                Some("close_requested flush note")
            );
        }

        // 4. Pre-self-update install flush hook flushes and persists to disk.
        {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut app =
                CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
            let build_id = app.session.active_build().id.clone();
            app.gear_trade_ui.note_draft_key = Some((build_id.clone(), false, boots));
            app.gear_trade_ui.note_draft_text = "pre-update install flush note".into();
            app.gear_trade_ui.note_dirty = true;

            app.prepare_state_for_self_update_install()
                .expect("prepare_state_for_self_update_install succeeds");
            assert!(!app.gear_trade_ui.note_dirty);
            assert_eq!(
                load_note(dir.path(), &build_id, false, boots).as_deref(),
                Some("pre-update install flush note")
            );
        }

        // 5. SP2: When `storage_write_blocked` is true, flush updates in-memory session
        //    state without overwriting the protected `state.json` on disk.
        {
            let dir = tempfile::tempdir().expect("tempdir");
            let state_path = dir.path().join("state.json");
            let newer_json = br#"{"schema_version": 99, "active_build_id": "future"}"#;
            fs::write(&state_path, newer_json).expect("write v99");

            let mut app =
                CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
            assert!(app.storage_write_blocked);
            let build_id = app.session.active_build().id.clone();
            app.gear_trade_ui.note_draft_key = Some((build_id.clone(), true, helm));
            app.gear_trade_ui.note_draft_text = "blocked write in-memory note".into();
            app.gear_trade_ui.note_dirty = true;

            assert!(
                app.flush_pending_slot_note_draft()
                    .expect("flush succeeds in memory")
            );
            assert_eq!(
                app.session
                    .active_progress()
                    .leveling_checklists
                    .get(&helm)
                    .map(|c| c.notes.as_str()),
                Some("blocked write in-memory note")
            );
            assert_eq!(
                fs::read(&state_path).expect("read protected file"),
                newer_json,
                "SP2: flushing a draft while storage_write_blocked must NOT overwrite state.json"
            );
        }
    }
}
