//! Viewport geometry constants, responsive breakpoint math, and pure
//! `WindowModeController` toggling between Full mode (`1280x820`) and
//! Always-on-Top Compact Mini-Bar (`540x46`) using standard `egui::ViewportCommand`s
//! only (zero DirectX/Vulkan hooking), with atomic `window_state.json` persistence.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use eframe::egui::{self, Pos2, Vec2, ViewportCommand, WindowLevel};
use serde::{Deserialize, Serialize};

/// Persisted window geometry filename inside `AppPaths::data_dir`.
pub const WINDOW_STATE_FILENAME: &str = "window_state.json";
/// Current schema version for `window_state.json`.
pub const WINDOW_STATE_SCHEMA_VERSION: u32 = 1;

/// Default inner size for the full second-monitor companion window (`1280x820`).
pub const FULL_DEFAULT_WIDTH: f32 = 1280.0;
pub const FULL_DEFAULT_HEIGHT: f32 = 820.0;

/// Enforced minimum inner window size (`960x600`).
pub const FULL_MIN_WIDTH: f32 = 960.0;
pub const FULL_MIN_HEIGHT: f32 = 600.0;

/// Canonical Nem Desktop Suite top-bar height (`52px`).
pub const TOPBAR_HEIGHT: f32 = 52.0;

/// Responsive breakpoint switching Command Rail (`220px` vs `204px`) and compact topbar labels.
pub const RAIL_BREAKPOINT_W: f32 = 1120.0;

/// Persistent collapsible Command Rail widths (`220px` wide, `204px` narrow, `36px` collapsed).
pub const RAIL_WIDTH_WIDE: f32 = 220.0;
pub const RAIL_WIDTH_NARROW: f32 = 204.0;
pub const RAIL_WIDTH_COLLAPSED: f32 = 36.0;

/// Permanently docked right-hand canvas ledger widths (`276px` at `>=1120px`, `240px` below).
pub const LEDGER_WIDTH_WIDE: f32 = 276.0;
pub const LEDGER_WIDTH_NARROW: f32 = 240.0;

/// Always-on-Top Compact Mini-Bar default dimensions (`540x46`).
pub const MINIBAR_DEFAULT_WIDTH: f32 = 540.0;
pub const MINIBAR_DEFAULT_HEIGHT: f32 = 46.0;
pub const MINIBAR_MIN_WIDTH: f32 = 480.0;
pub const MINIBAR_MIN_HEIGHT: f32 = 42.0;

/// Quiet Settings gear popover width (`380px`).
pub const SETTINGS_POPOVER_W: f32 = 380.0;

/// Computes the Command Rail width for a given window width and collapse state.
pub fn compute_command_rail_width(window_width: f32, collapsed: bool) -> f32 {
    if collapsed {
        RAIL_WIDTH_COLLAPSED
    } else if window_width >= RAIL_BREAKPOINT_W {
        RAIL_WIDTH_WIDE
    } else {
        RAIL_WIDTH_NARROW
    }
}

/// Computes the docked right-hand ledger width for Tabs 2 & 3 (`276px` at `>=1120px`, `240px` below).
pub fn compute_ledger_width(window_width: f32) -> f32 {
    if window_width >= RAIL_BREAKPOINT_W {
        LEDGER_WIDTH_WIDE
    } else {
        LEDGER_WIDTH_NARROW
    }
}

/// Active window presentation mode (`Full` vs `MiniBar`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WindowMode {
    #[default]
    Full,
    MiniBar,
}

/// Saved full-window rectangle (`x`/`y` optional until observed from the OS).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowRect {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub width: f32,
    pub height: f32,
}

impl Default for WindowRect {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            width: FULL_DEFAULT_WIDTH,
            height: FULL_DEFAULT_HEIGHT,
        }
    }
}

/// Saved top-left position for the Always-on-Top Compact Mini-Bar.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowPos {
    pub x: f32,
    pub y: f32,
}

/// Serializable `window_state.json` payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub schema_version: u32,
    pub mode: WindowMode,
    pub full_rect: WindowRect,
    pub minibar_pos: Option<WindowPos>,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            schema_version: WINDOW_STATE_SCHEMA_VERSION,
            mode: WindowMode::Full,
            full_rect: WindowRect::default(),
            minibar_pos: None,
        }
    }
}

/// Pure controller managing Full <-> Always-on-Top Compact Mini-Bar transitions
/// and atomic `window_state.json` persistence.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowModeController {
    state: WindowState,
    dirty: bool,
}

impl Default for WindowModeController {
    fn default() -> Self {
        Self::new(WindowState::default())
    }
}

impl WindowModeController {
    #[must_use]
    pub fn new(mut state: WindowState) -> Self {
        state.schema_version = WINDOW_STATE_SCHEMA_VERSION;
        state.full_rect.width = state.full_rect.width.max(FULL_MIN_WIDTH);
        state.full_rect.height = state.full_rect.height.max(FULL_MIN_HEIGHT);
        Self {
            state,
            dirty: false,
        }
    }

    #[must_use]
    pub fn mode(&self) -> WindowMode {
        self.state.mode
    }

    #[must_use]
    pub fn is_minibar(&self) -> bool {
        self.state.mode == WindowMode::MiniBar
    }

    #[must_use]
    pub fn state(&self) -> &WindowState {
        &self.state
    }

    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Loads `window_state.json` from `data_dir`, falling back to defaults if
    /// missing or unreadable.
    #[must_use]
    pub fn load_from_dir(data_dir: &Path) -> Self {
        let path = data_dir.join(WINDOW_STATE_FILENAME);
        let Ok(bytes) = fs::read(&path) else {
            return Self::default();
        };
        match serde_json::from_slice::<WindowState>(&bytes) {
            Ok(parsed) if parsed.schema_version == WINDOW_STATE_SCHEMA_VERSION => Self::new(parsed),
            _ => Self::default(),
        }
    }

    /// Atomically persists `window_state.json` inside `data_dir`.
    pub fn save_atomic(&mut self, data_dir: &Path) -> io::Result<PathBuf> {
        fs::create_dir_all(data_dir)?;
        let mut snapshot = self.state.clone();
        snapshot.schema_version = WINDOW_STATE_SCHEMA_VERSION;
        let payload = serde_json::to_vec_pretty(&snapshot)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

        let tmp_name = format!("{WINDOW_STATE_FILENAME}.tmp.{}", std::process::id());
        let tmp_path = data_dir.join(tmp_name);
        let final_path = data_dir.join(WINDOW_STATE_FILENAME);

        let mut file = File::create(&tmp_path)?;
        file.write_all(&payload)?;
        file.sync_all()?;
        drop(file);

        fs::rename(&tmp_path, &final_path)?;
        self.dirty = false;
        Ok(final_path)
    }

    /// Records the OS viewport's observed outer position and inner size for the
    /// active mode only (never overwriting `full_rect` while in `MiniBar`).
    pub fn observe_viewport(&mut self, outer_pos: Option<Pos2>, inner_size: Option<Vec2>) {
        match self.state.mode {
            WindowMode::Full => {
                if let Some(pos) = outer_pos
                    && pos.x.is_finite()
                    && pos.y.is_finite()
                {
                    let changed = self.state.full_rect.x != Some(pos.x)
                        || self.state.full_rect.y != Some(pos.y);
                    if changed {
                        self.state.full_rect.x = Some(pos.x);
                        self.state.full_rect.y = Some(pos.y);
                        self.dirty = true;
                    }
                }
                if let Some(size) = inner_size
                    && size.x.is_finite()
                    && size.y.is_finite()
                    && size.x >= FULL_MIN_WIDTH
                    && size.y >= FULL_MIN_HEIGHT
                {
                    let changed = (self.state.full_rect.width - size.x).abs() > 1.0
                        || (self.state.full_rect.height - size.y).abs() > 1.0;
                    if changed {
                        self.state.full_rect.width = size.x;
                        self.state.full_rect.height = size.y;
                        self.dirty = true;
                    }
                }
            }
            WindowMode::MiniBar => {
                if let Some(pos) = outer_pos
                    && pos.x.is_finite()
                    && pos.y.is_finite()
                {
                    let next = WindowPos { x: pos.x, y: pos.y };
                    if self.state.minibar_pos != Some(next) {
                        self.state.minibar_pos = Some(next);
                        self.dirty = true;
                    }
                }
            }
        }
    }

    /// Toggles between `Full` and `MiniBar`, returning the exact `ViewportCommand`s.
    pub fn toggle(&mut self) -> Vec<ViewportCommand> {
        let next = match self.state.mode {
            WindowMode::Full => WindowMode::MiniBar,
            WindowMode::MiniBar => WindowMode::Full,
        };
        self.set_mode(next)
    }

    /// Switches to `target` mode and returns the exact `egui::ViewportCommand`s.
    pub fn set_mode(&mut self, target: WindowMode) -> Vec<ViewportCommand> {
        if self.state.mode != target {
            self.state.mode = target;
            self.dirty = true;
        }
        self.commands_for_current_mode()
    }

    /// Generates the standard `egui::ViewportCommand`s matching the current
    /// persisted mode and geometry.
    #[must_use]
    pub fn commands_for_current_mode(&self) -> Vec<ViewportCommand> {
        match self.state.mode {
            WindowMode::MiniBar => {
                let mut cmds = vec![
                    ViewportCommand::MinInnerSize(Vec2::new(MINIBAR_MIN_WIDTH, MINIBAR_MIN_HEIGHT)),
                    ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop),
                    ViewportCommand::InnerSize(Vec2::new(
                        MINIBAR_DEFAULT_WIDTH,
                        MINIBAR_DEFAULT_HEIGHT,
                    )),
                ];
                if let Some(pos) = self.state.minibar_pos {
                    cmds.push(ViewportCommand::OuterPosition(Pos2::new(pos.x, pos.y)));
                }
                cmds
            }
            WindowMode::Full => {
                let mut cmds = vec![
                    ViewportCommand::WindowLevel(WindowLevel::Normal),
                    ViewportCommand::MinInnerSize(Vec2::new(FULL_MIN_WIDTH, FULL_MIN_HEIGHT)),
                    ViewportCommand::InnerSize(Vec2::new(
                        self.state.full_rect.width.max(FULL_MIN_WIDTH),
                        self.state.full_rect.height.max(FULL_MIN_HEIGHT),
                    )),
                ];
                if let (Some(x), Some(y)) = (self.state.full_rect.x, self.state.full_rect.y) {
                    cmds.push(ViewportCommand::OuterPosition(Pos2::new(x, y)));
                }
                cmds
            }
        }
    }

    /// Dispatches a list of `ViewportCommand`s to the active `egui::Context`.
    pub fn apply_commands(ctx: &egui::Context, cmds: Vec<ViewportCommand>) {
        for cmd in cmds {
            ctx.send_viewport_cmd(cmd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_rail_width_honors_breakpoint_and_collapsed_contract() {
        assert_eq!(compute_command_rail_width(1280.0, false), 220.0);
        assert_eq!(compute_command_rail_width(1120.0, false), 220.0);
        assert_eq!(compute_command_rail_width(1119.0, false), 204.0);
        assert_eq!(compute_command_rail_width(960.0, false), 204.0);
        assert_eq!(compute_command_rail_width(1280.0, true), 36.0);
        assert_eq!(compute_command_rail_width(960.0, true), 36.0);
    }

    #[test]
    fn docked_ledger_width_honors_1120px_breakpoint() {
        assert_eq!(compute_ledger_width(1280.0), 276.0);
        assert_eq!(compute_ledger_width(1120.0), 276.0);
        assert_eq!(compute_ledger_width(1119.0), 240.0);
        assert_eq!(compute_ledger_width(960.0), 240.0);
    }

    #[test]
    fn window_mode_controller_toggles_540x46_always_on_top_and_persists_atomically() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ctrl = WindowModeController::load_from_dir(dir.path());
        assert_eq!(ctrl.mode(), WindowMode::Full);

        ctrl.observe_viewport(Some(Pos2::new(120.0, 80.0)), Some(Vec2::new(1280.0, 820.0)));

        let to_mini = ctrl.toggle();
        assert_eq!(ctrl.mode(), WindowMode::MiniBar);
        assert!(to_mini.contains(&ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop)));
        assert!(to_mini.contains(&ViewportCommand::InnerSize(Vec2::new(540.0, 46.0))));

        ctrl.observe_viewport(Some(Pos2::new(400.0, 20.0)), Some(Vec2::new(540.0, 46.0)));
        ctrl.save_atomic(dir.path()).expect("save window state");

        let reloaded = WindowModeController::load_from_dir(dir.path());
        assert_eq!(reloaded.mode(), WindowMode::MiniBar);
        assert_eq!(
            reloaded.state().minibar_pos,
            Some(WindowPos { x: 400.0, y: 20.0 })
        );
        assert_eq!(reloaded.state().full_rect.width, 1280.0);
        assert_eq!(reloaded.state().full_rect.height, 820.0);

        let mut restored = reloaded;
        let to_full = restored.toggle();
        assert_eq!(restored.mode(), WindowMode::Full);
        assert!(to_full.contains(&ViewportCommand::WindowLevel(WindowLevel::Normal)));
        assert!(to_full.contains(&ViewportCommand::InnerSize(Vec2::new(1280.0, 820.0))));
        assert!(to_full.contains(&ViewportCommand::OuterPosition(Pos2::new(120.0, 80.0))));
    }
}
