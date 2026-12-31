//! Desktop shell library for Nem Diablo 4 Companion (`NemDiablo4Companion`).
//!
//! Conforms to the `nem-desktop-brand` Obsidian benchmark, locked `Hybrid B+A`
//! layout (`ADR-0007`), and locked `S3 — Horned Roman-IV Brand` (`#E62038`
//! Hellfire Crimson) icon. Keeps `nem-diablo4-core` strictly GUI- and HTTP-free.

pub mod app;
pub mod canvas_camera;
pub mod command_rail;
pub mod maxroll_transport;
pub mod mini_bar;
pub mod modals;
pub mod paper_doll;
pub mod self_update;
pub mod self_update_config;
pub mod tab_gear_trade;
pub mod tab_guide;
pub mod tab_paragon;
pub mod tab_skill_tree;
pub mod theme;
pub mod top_bar;
pub mod updater;
pub mod window_mode;
pub mod workers;

pub const APP_NAME: &str = "NemDiablo4Companion";
pub const APP_DISPLAY_NAME: &str = "Nem Diablo 4 Companion";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Embedded 256x256 locked S3 PNG icon lockup (`#E62038` Hellfire Crimson).
pub const ICON_256_PNG: &[u8] = include_bytes!("../assets/icons/NemDiablo4Companion-256.png");

/// Embedded 64x64 RGBA window & taskbar icon (`64 * 64 * 4 = 16,384` bytes).
pub const ICON_64_RGBA: &[u8] = include_bytes!("../assets/icons/NemDiablo4Companion-64.rgba");
