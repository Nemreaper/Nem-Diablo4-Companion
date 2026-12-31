//! Ticket 07 headless `egui::Context` integration tests for:
//! - Always-on-Top Compact Mini-Bar (`540x46`, Leveling & Endgame, 0-filter Spiritborn,
//!   interactive Level/Paragon/Loot Filter/Expand actions)
//! - Quiet `380px` Settings Gear Popover (Realm/Mode, editable Trade Filter Template +
//!   hostile URL rejection + Reset, offline browser-URL calibrator, Maxroll cache count
//!   & clear, opt-in startup update check toggle, Option A1 Check Updates states)
//! - Full CLI launch flag matrix (`--version`, `--tab 1..4`, `--popover settings`,
//!   `--size 960x600`, `--size 1280x820`) with isolated `--data-dir`
//! - Core dependency purity & Inno Setup `.iss` contract assertions.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{FrameAudit, assert_unclipped_bounds_and_font, render_audited_frame};
use eframe::egui::{self, Event, Modifiers, OutputCommand, PointerButton, Rect, Vec2};
use nem_diablo4_core::{
    AppPaths, AppTab, SessionCommand, TradeMode, TradeRealm, count_maxroll_cache_entries,
};
use nem_diablo4_window::app::{CompanionApp, parse_cli_args};
use nem_diablo4_window::self_update::{DownloadProgress, StagedUpdate};
use nem_diablo4_window::theme::{NEUTRAL_SURFACE_TOKENS, is_achromatic};
use nem_diablo4_window::updater::{ReleaseInfo, UpdateStatus};
use nem_diablo4_window::window_mode::{
    MINIBAR_DEFAULT_HEIGHT, MINIBAR_DEFAULT_WIDTH, TOPBAR_HEIGHT, WindowMode,
};

fn assert_bounds_and_brand(audit: &FrameAudit, size: Vec2, label: &str, expect_full_topbar: bool) {
    assert_unclipped_bounds_and_font(audit, size, label);

    if expect_full_topbar {
        let icon_rect = audit
            .icon_rects
            .first()
            .unwrap_or_else(|| panic!("{label}: expected 28x28 S3 icon in 52px topbar"));
        assert!(
            (icon_rect.width() - 28.0).abs() <= 0.5
                && (icon_rect.height() - 28.0).abs() <= 0.5
                && icon_rect.bottom() <= TOPBAR_HEIGHT,
            "{label}: unexpected S3 icon geometry {:?}",
            icon_rect
        );
    }
}

fn click_text_exact(
    ctx: &egui::Context,
    app: &mut CompanionApp,
    size: Vec2,
    audit: &FrameAudit,
    target: &str,
) -> FrameAudit {
    let rect = audit
        .texts
        .iter()
        .find(|(t, _)| t == target)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("expected clickable text '{target}'"));
    let pos = rect.center();
    let _ = render_audited_frame(
        ctx,
        app,
        size,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    render_audited_frame(
        ctx,
        app,
        size,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
    )
}

#[test]
fn compact_minibar_540x46_toggles_counters_next_cue_loot_filter_copy_and_expand() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));

    // Toggle into Compact Mini-Bar from full mode via topbar Mini-Bar button.
    let full_size = Vec2::new(1280.0, 820.0);
    let _ = render_audited_frame(&ctx, &mut app, full_size, Vec::new());
    let full_audit = render_audited_frame(&ctx, &mut app, full_size, Vec::new());
    let _ = click_text_exact(&ctx, &mut app, full_size, &full_audit, "Mini-Bar");
    assert_eq!(app.window_mode.mode(), WindowMode::MiniBar);

    let mini_size = Vec2::new(MINIBAR_DEFAULT_WIDTH, MINIBAR_DEFAULT_HEIGHT);
    assert_eq!(mini_size, Vec2::new(540.0, 46.0));

    // 1. Leveling Phase (Blessed Hammer Paladin Lv 1–15): profile, Lv1, 0P, NEXT skill cue, Filter, Expand.
    let _ = render_audited_frame(&ctx, &mut app, mini_size, Vec::new());
    let lv_audit = render_audited_frame(&ctx, &mut app, mini_size, Vec::new());
    assert_bounds_and_brand(&lv_audit, mini_size, "MiniBar/Leveling", false);
    assert!(lv_audit.texts.iter().any(|(t, _)| t.contains("Lv 1")));
    assert!(lv_audit.texts.iter().any(|(t, _)| t == "Lv1"));
    assert!(lv_audit.texts.iter().any(|(t, _)| t == "0P"));
    assert!(lv_audit.texts.iter().any(|(t, _)| t.starts_with("NEXT:")));
    assert!(lv_audit.texts.iter().any(|(t, _)| t == "Filter"));
    assert!(lv_audit.texts.iter().any(|(t, _)| t == "Expand"));

    // Clicking `+` increments Level through CompanionSession::apply.
    let _ = click_text_exact(&ctx, &mut app, mini_size, &lv_audit, "+");
    assert_eq!(app.session.active_progress().level, 2);

    // Clicking `Filter` copies the bundled Loot Filter code via SessionEffect::CopyToClipboard.
    let after_lv = render_audited_frame(&ctx, &mut app, mini_size, Vec::new());
    let expected_code = app.session.active_build().loot_filters[0].code.clone();
    let filter_click = click_text_exact(&ctx, &mut app, mini_size, &after_lv, "Filter");
    assert!(
        filter_click
            .output_commands
            .iter()
            .any(|c| matches!(c, OutputCommand::CopyText(s) if s == &expected_code)),
        "Mini-Bar Filter button must copy active Loot Filter payload via CopyToClipboard"
    );

    // 2. Endgame Phase: shows Paragon stepper (`P0`) + NEXT Paragon cue, fits cleanly in 540x46.
    app.dispatch(
        &ctx,
        SessionCommand::SelectProfile {
            profile_id: "endgame_starter".into(),
        },
    )
    .expect("select endgame starter");
    let _ = render_audited_frame(&ctx, &mut app, mini_size, Vec::new());
    let eg_audit = render_audited_frame(&ctx, &mut app, mini_size, Vec::new());
    assert_bounds_and_brand(&eg_audit, mini_size, "MiniBar/Endgame", false);
    assert!(eg_audit.texts.iter().any(|(t, _)| t == "P0"));
    assert!(eg_audit.texts.iter().any(|(t, _)| t.starts_with("NEXT:")));

    // Clicking the second `+` increments Paragon counter through CompanionSession::apply.
    let plus_rects: Vec<Rect> = eg_audit
        .texts
        .iter()
        .filter(|(t, _)| t == "+")
        .map(|(_, r)| *r)
        .collect();
    assert_eq!(
        plus_rects.len(),
        2,
        "Endgame Mini-Bar should have Level + and Paragon +"
    );
    let p_plus = plus_rects[1].center();
    let _ = render_audited_frame(
        &ctx,
        &mut app,
        mini_size,
        vec![
            Event::PointerMoved(p_plus),
            Event::PointerButton {
                pos: p_plus,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let _ = render_audited_frame(
        &ctx,
        &mut app,
        mini_size,
        vec![
            Event::PointerMoved(p_plus),
            Event::PointerButton {
                pos: p_plus,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert_eq!(app.session.active_progress().paragon_points, 1);

    // 3. 0-filter Spiritborn renders cleanly in Mini-Bar without panicking.
    app.dispatch(
        &ctx,
        SessionCommand::SelectBuild {
            build_id: "starter_spiritborn_crushing_hand".into(),
        },
    )
    .expect("select spiritborn");
    let sb_audit = render_audited_frame(&ctx, &mut app, mini_size, Vec::new());
    assert_bounds_and_brand(&sb_audit, mini_size, "MiniBar/Spiritborn0Filter", false);

    // 4. Clicking `Expand` returns cleanly to WindowMode::Full.
    let _ = click_text_exact(&ctx, &mut app, mini_size, &sb_audit, "Expand");
    assert_eq!(app.window_mode.mode(), WindowMode::Full);
}

#[test]
fn settings_popover_380px_trade_template_calibrator_cache_readout_and_updater_states() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));

    // Zero startup network check by default (`check_updates_on_startup == false`).
    assert!(!app.session.persisted_state().check_updates_on_startup);
    assert_eq!(app.updater.status, UpdateStatus::Idle);

    // Populate 2 cached Maxroll files so entry count readout is tested.
    let cache_dir = app.paths.maxroll_cache_dir();
    fs::create_dir_all(&cache_dir).expect("create cache dir");
    fs::write(
        cache_dir.join("meta.json"),
        br#"{"entries":{"planner_1":{"fetched_at_secs":1,"ttl_secs":300,"filename":"planner_1.json","source_url":"https://maxroll.gg/d4/planner/1"},"planner_2":{"fetched_at_secs":1,"ttl_secs":300,"filename":"planner_2.json","source_url":"https://maxroll.gg/d4/planner/2"}}}"#,
    )
    .expect("write meta");
    fs::write(cache_dir.join("planner_1.json"), b"{}").expect("write 1");
    fs::write(cache_dir.join("planner_2.json"), b"{}").expect("write 2");
    assert_eq!(count_maxroll_cache_entries(&cache_dir), 2);

    // Launch via `--popover settings`.
    let cli = parse_cli_args(["--popover", "settings"]);
    app.apply_startup_overrides(&cli);
    assert!(app.settings_popover_open);

    for size in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
        let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
        let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
        assert_bounds_and_brand(&audit, size, "SettingsPopover/Open", true);
        assert!(
            audit
                .texts
                .iter()
                .any(|(t, _)| t == "Settings & Trade Defaults")
        );
        assert!(audit.texts.iter().any(|(t, _)| t == "Save Template"));
        assert!(audit.texts.iter().any(|(t, _)| t == "Reset"));
        assert!(audit.texts.iter().any(|(t, _)| t == "Calibrate from URL"));
        assert!(
            audit
                .texts
                .iter()
                .any(|(t, _)| t.contains("2 cached entries"))
        );
        assert!(audit.texts.iter().any(|(t, _)| t == "Clear Maxroll Cache"));
        assert!(
            audit.texts.iter().any(|(t, _)| t == "Check Updates"),
            "missing Check Updates at {}x{}; settings texts={:?}",
            size.x,
            size.y,
            audit
                .texts
                .iter()
                .filter(|(_, r)| r.left() > size.x - 420.0)
                .map(|(t, r)| format!("{t}@{:.0}..{:.0}", r.top(), r.bottom()))
                .collect::<Vec<_>>()
        );
    }

    let size = Vec2::new(1280.0, 820.0);

    // Realm & Mode toggles route through CompanionSession::apply.
    let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let _ = click_text_exact(&ctx, &mut app, size, &audit, "Eternal");
    assert_eq!(
        app.session.persisted_state().trade_settings.realm,
        TradeRealm::Eternal
    );
    let audit2 = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let _ = click_text_exact(&ctx, &mut app, size, &audit2, "Hardcore");
    assert_eq!(
        app.session.persisted_state().trade_settings.mode,
        TradeMode::Hardcore
    );

    // Hostile URL in offline calibrator is strictly rejected with inline error (zero network).
    app.settings_ui.browser_url_input = "https://evil.example/listings/items?mode=season".into();
    let audit_bad_cal = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let _ = click_text_exact(&ctx, &mut app, size, &audit_bad_cal, "Calibrate from URL");
    assert!(
        app.settings_ui.calibrator_error.is_some(),
        "hostile URL must trigger inline calibrator error"
    );

    // Valid https://diablo.trade browser URL calibrates template offline.
    app.settings_ui.browser_url_input =
        "https://diablo.trade/listings/items?realm=eternal%20hardcore&category=helm&unique=Heir&stat=crit"
            .into();
    let audit_good_cal = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let _ = click_text_exact(&ctx, &mut app, size, &audit_good_cal, "Calibrate from URL");
    assert!(app.settings_ui.calibrator_error.is_none());
    assert_eq!(
        app.session
            .persisted_state()
            .trade_settings
            .template
            .param_mode,
        "realm"
    );
    assert_eq!(
        app.session
            .persisted_state()
            .trade_settings
            .template
            .param_slot,
        "category"
    );
    assert_eq!(
        app.session
            .persisted_state()
            .trade_settings
            .template
            .param_item,
        "unique"
    );
    assert_eq!(
        app.session
            .persisted_state()
            .trade_settings
            .template
            .param_affix,
        "stat"
    );

    // Hostile base_url edit in template editor is strictly rejected.
    app.settings_ui.base_url_draft = "http://diablo.trade/listings/items".into();
    let audit_bad_tpl = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let _ = click_text_exact(&ctx, &mut app, size, &audit_bad_tpl, "Save Template");
    assert!(app.settings_ui.template_error.is_some());

    // Reset button restores default TradeFilterTemplate.
    let audit_reset = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let _ = click_text_exact(&ctx, &mut app, size, &audit_reset, "Reset");
    assert!(app.settings_ui.template_error.is_none());
    assert_eq!(
        app.session
            .persisted_state()
            .trade_settings
            .template
            .param_mode,
        "mode"
    );

    // Clear Maxroll Cache empties cache_dir and updates readout to 0 cached entries.
    let audit_cache = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let _ = click_text_exact(&ctx, &mut app, size, &audit_cache, "Clear Maxroll Cache");
    assert_eq!(count_maxroll_cache_entries(&cache_dir), 0);
    let after_clear = render_audited_frame(&ctx, &mut app, size, Vec::new());
    assert!(
        after_clear
            .texts
            .iter()
            .any(|(t, _)| t.contains("0 cached entries"))
    );

    // Verify every Option A1 Updater status state renders cleanly within bounds.
    let sample_info = ReleaseInfo {
        version: "0.2.0".into(),
        tag: "v0.2.0".into(),
        release_url: "https://github.com/Nemreaper/Nem-Diablo4-Companion/releases/tag/v0.2.0"
            .into(),
        summary: "Season 17 update".into(),
        assets: Vec::new(),
    };
    let sample_staged = StagedUpdate {
        version: "0.2.0".into(),
        sha256_hex: "0".repeat(64),
        zip_path: PathBuf::from("update.zip"),
        staging_dir: PathBuf::from("staging"),
        install_target: PathBuf::from("NemDiablo4Companion.exe"),
        companions_to_swap: Vec::new(),
    };

    let statuses = [
        UpdateStatus::Idle,
        UpdateStatus::Checking { manual: true },
        UpdateStatus::UpToDate,
        UpdateStatus::Available(sample_info.clone()),
        UpdateStatus::Downloading {
            info: sample_info.clone(),
            progress: DownloadProgress {
                downloaded_bytes: 2 * 1024 * 1024,
                total_bytes: Some(8 * 1024 * 1024),
            },
        },
        UpdateStatus::Verifying {
            info: sample_info.clone(),
        },
        UpdateStatus::ReadyToInstall {
            info: sample_info.clone(),
            staged: sample_staged,
        },
        UpdateStatus::Installing {
            info: sample_info.clone(),
        },
        UpdateStatus::Error {
            message: "Simulated offline error".into(),
            retry_info: Some(sample_info),
            can_retry: true,
            is_rollback_failure: false,
        },
    ];
    for st in statuses {
        app.updater.status = st;
        let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
        let st_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
        assert_bounds_and_brand(&st_audit, size, "SettingsPopover/UpdaterState", true);
    }
}

#[test]
fn cli_flag_matrix_isolated_data_dir_core_purity_and_inno_setup_contract() {
    // 1. Neutral surface tokens strictly satisfy R == G == B.
    for &(name, color) in NEUTRAL_SURFACE_TOKENS {
        assert!(is_achromatic(color), "neutral token {name} drifted");
    }

    // 2. CLI binary `--version` exits 0 with exact canonical string.
    let bin = env!("CARGO_BIN_EXE_NemDiablo4Companion");
    let out = Command::new(bin)
        .arg("--version")
        .output()
        .expect("run --version");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "NemDiablo4Companion 0.1.0"
    );

    // 3. Full CLI launch matrix across --tab 1..4, --popover settings, --size 960x600 & 1280x820
    //    using isolated temp --data-dir (zero host %LOCALAPPDATA% mutations).
    let scenarios: Vec<(&[&str], AppTab, bool, Vec2)> = vec![
        (
            &["--tab", "1", "--size", "1280x820"],
            AppTab::BuildGuide,
            false,
            Vec2::new(1280.0, 820.0),
        ),
        (
            &["--tab", "2", "--size", "1280x820"],
            AppTab::SkillTree,
            false,
            Vec2::new(1280.0, 820.0),
        ),
        (
            &["--tab", "3", "--size", "960x600"],
            AppTab::Paragon,
            false,
            Vec2::new(960.0, 600.0),
        ),
        (
            &["--tab", "4", "--size", "960x600"],
            AppTab::GearAndTrade,
            false,
            Vec2::new(960.0, 600.0),
        ),
        (
            &["--tab", "1", "--popover", "settings", "--size", "960x600"],
            AppTab::BuildGuide,
            true,
            Vec2::new(960.0, 600.0),
        ),
        (
            &["--tab", "4", "--popover", "settings", "--size", "1280x820"],
            AppTab::GearAndTrade,
            true,
            Vec2::new(1280.0, 820.0),
        ),
    ];

    for (flags, expected_tab, expected_settings, expected_size) in scenarios {
        let dir = tempfile::tempdir().expect("tempdir");
        let dir_str = dir.path().to_string_lossy().into_owned();
        let mut args: Vec<String> = vec!["--data-dir".into(), dir_str];
        args.extend(flags.iter().map(|s| (*s).to_string()));

        let cli = parse_cli_args(&args);
        assert_eq!(cli.initial_tab, Some(expected_tab));
        assert_eq!(cli.open_settings_popover, expected_settings);
        assert_eq!(cli.initial_size, Some([expected_size.x, expected_size.y]));

        let ctx = egui::Context::default();
        let paths = AppPaths::resolve_with_override(cli.data_dir.clone());
        assert_eq!(paths.data_dir, dir.path());
        let mut app = CompanionApp::new(&ctx, paths);
        app.apply_startup_overrides(&cli);
        assert_eq!(app.session.active_tab(), expected_tab);
        assert_eq!(app.settings_popover_open, expected_settings);

        let _ = render_audited_frame(&ctx, &mut app, expected_size, Vec::new());
        let audit = render_audited_frame(&ctx, &mut app, expected_size, Vec::new());
        assert_bounds_and_brand(
            &audit,
            expected_size,
            &format!("CLI/{expected_tab:?}/settings={expected_settings}"),
            true,
        );
    }

    // 4. Verify nem-diablo4-core Cargo.toml remains strictly free of GUI, HTTP, clipboard, and browser crates.
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repo root");
    let core_toml =
        fs::read_to_string(repo_root.join("app/core/Cargo.toml")).expect("read core Cargo.toml");
    for banned in [
        "eframe",
        "egui",
        "ureq",
        "reqwest",
        "rustls",
        "arboard",
        "open",
        "webbrowser",
        "rfd",
    ] {
        assert!(
            !core_toml.contains(banned),
            "nem-diablo4-core must remain free of '{banned}'"
        );
    }

    // 5. Verify per-user Inno Setup installer contract & zero .github/workflows/ (House Rule 8).
    let iss = fs::read_to_string(repo_root.join("Installer/Nem-Diablo4-Companion.iss"))
        .expect("read Installer/Nem-Diablo4-Companion.iss");
    for required in [
        "PrivilegesRequired=lowest",
        "ArchitecturesAllowed=x64compatible",
        "ArchitecturesInstallIn64BitMode=x64compatible",
        "{localappdata}\\Programs\\Nem Diablo 4 Companion",
        "{localappdata}\\NemDiablo4Companion",
        "#ifndef AppIdGuid",
        "#ifndef InstallDirName",
        "#ifndef ShortcutName",
        "NemDiablo4Companion.exe",
    ] {
        assert!(
            iss.contains(required),
            "Inno Setup script missing required directive: {required}"
        );
    }
    assert!(
        !repo_root.join(".github/workflows").exists(),
        "private -dev repo must carry ZERO .github/workflows/ files (House Rule 8)"
    );
}

#[test]
fn sp6_sp10_settings_popover_mapping_editors_emit_affix_query_param_and_honest_pre_download_status()
{
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
    app.settings_popover_open = true;

    // SP10: Pre-download UpdateStatus::Available must NOT claim "SHA-256 verified".
    app.updater.status = UpdateStatus::Available(ReleaseInfo {
        version: "0.2.0".into(),
        tag: "v0.2.0".into(),
        release_url: "https://github.com/Nemreaper/Nem-Diablo4-Companion/releases/tag/v0.2.0"
            .into(),
        summary: "Update".into(),
        assets: Vec::new(),
    });
    let wide = Vec2::new(1280.0, 820.0);
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let avail_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_bounds_and_brand(&avail_audit, wide, "SP10/AvailableStatus", true);
    assert!(
        avail_audit
            .all_text_strings
            .iter()
            .any(|t| t.contains("SHA-256 checked on download")),
        "SP10: expected honest pre-download text, got {:?}",
        avail_audit.all_text_strings
    );
    assert!(
        !avail_audit
            .all_text_strings
            .iter()
            .any(|t| t.contains("available (SHA-256 verified)")),
        "SP10: must never claim SHA-256 verified before download"
    );

    // SP6: Expand editable Trade Filter Template mappings (`affix_key_overrides`, `slot_values`, `mode_values`).
    app.settings_ui.mappings_expanded = true;
    for size in [wide, Vec2::new(960.0, 600.0)] {
        let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
        let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
        assert_bounds_and_brand(&audit, size, "SP6/SettingsMappingsExpanded", true);
    }

    // Add an affix override using an affix label ("Strength" -> nid 1829570) + query key,
    // plus edit slot_values and mode_values, and save via Settings popover UI!
    app.settings_ui.new_affix_input = "Strength".into();
    app.settings_ui.new_affix_key_input = "strength_stat".into();
    app.settings_ui
        .slot_values_draft
        .insert(nem_diablo4_core::GearSlotId::Helm, "helmet".into());
    app.settings_ui
        .mode_values_draft
        .insert("seasonal_softcore".into(), "s16-sc".into());

    let pre_click = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let _ = click_text_exact(&ctx, &mut app, wide, &pre_click, "Add");

    let saved_tpl = &app.session.persisted_state().trade_settings.template;
    assert_eq!(
        saved_tpl
            .affix_key_overrides
            .get(&1_829_570)
            .map(String::as_str),
        Some("strength_stat"),
        "SP6: adding Strength override via Settings popover must persist in affix_key_overrides"
    );
    assert_eq!(
        saved_tpl
            .slot_values
            .get(&nem_diablo4_core::GearSlotId::Helm)
            .map(String::as_str),
        Some("helmet")
    );
    assert_eq!(
        saved_tpl
            .mode_values
            .get("seasonal_softcore")
            .map(String::as_str),
        Some("s16-sc")
    );

    // Build trade deep-link for Paladin Helm (which carries nid 1829570 Strength!) and verify URL params!
    let helm = app
        .session
        .active_profile()
        .target_items
        .get(&nem_diablo4_core::PaperDollSlotId::Gear(
            nem_diablo4_core::GearSlotId::Helm,
        ))
        .expect("Paladin Helm target item");
    let built = nem_diablo4_core::build_trade_deep_link(
        helm,
        app.session.active_build().class,
        &app.session.persisted_state().trade_settings,
    );
    assert!(built.url.starts_with("https://diablo.trade/"));
    assert!(
        built.url.contains("affix=strength_stat"),
        "SP6: trade URL must carry configured affix query parameter, got {}",
        built.url
    );
    assert!(built.url.contains("equipment=helmet"));
    assert!(built.url.contains("mode=s16-sc"));
    assert!(built.layer2_affix_count >= 1);
}
