//! Ticket 04 headless `egui::Context` frame render, brand compliance,
//! responsive layout (`1280x820` & `960x600`), interactive shortcut/jump,
//! and CLI `--version` integration tests.

mod common;

use std::collections::BTreeMap;
use std::process::Command;

use common::{
    FrameAudit, assert_unclipped_bounds_and_font, inspect_shape_unclipped, render_audited_frame,
};
use eframe::egui::{self, Event, Key, Modifiers, OutputCommand, Pos2, Rect, Shape, Vec2};
use nem_diablo4_core::{
    AppPaths, AppTab, BuildPack, ClassId, ClassMechanic, GearSlotId, ItemRarity, PaperDollSlotId,
    ProgressionPhase, ProgressionProfile, STARTER_BUILD_IDS, SessionCommand, TargetItem,
};
use nem_diablo4_window::app::{ActiveModal, CompanionApp, parse_cli_args};
use nem_diablo4_window::theme::{
    BG_CANVAS, BG_RAIL, BG_SURFACE, BG_SURFACE2, BG_VOID, NEUTRAL_SURFACE_TOKENS, is_achromatic,
};
use nem_diablo4_window::window_mode::TOPBAR_HEIGHT;

fn assert_frame_invariants(audit: &FrameAudit, size: Vec2, label: &str) {
    assert_unclipped_bounds_and_font(audit, size, label);

    // Locked 28x28 S3 icon inside 52px topbar.
    let icon_rect = audit
        .icon_rects
        .first()
        .unwrap_or_else(|| panic!("{label}: expected embedded 28x28 S3 icon mesh in topbar"));
    assert!(
        (icon_rect.width() - 28.0).abs() <= 0.5 && (icon_rect.height() - 28.0).abs() <= 0.5,
        "{label}: expected 28x28 S3 icon, got {:?}",
        icon_rect.size()
    );
    assert!(
        icon_rect.bottom() <= TOPBAR_HEIGHT,
        "{label}: S3 icon must sit inside 52px topbar (bottom={})",
        icon_rect.bottom()
    );

    // Verify `⋯` Loadout Menu stays unclipped within the topbar even at 960px.
    let menu_rect = audit
        .texts
        .iter()
        .find(|(t, r)| t == "⋯" && r.bottom() <= TOPBAR_HEIGHT)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| {
            panic!(
                "{label} at {}x{}: missing ⋯ Loadout Menu in topbar",
                size.x, size.y
            )
        });
    assert!(
        menu_rect.right() <= size.x,
        "{label}: ⋯ Loadout Menu clipped past viewport right ({:?})",
        menu_rect
    );
}

#[test]
fn headless_egui_shell_passes_bounds_12px_floor_s3_icon_and_achromatic_surface_checks_at_1280_and_960()
 {
    // Strictly achromatic neutral surface verification.
    for &(name, color) in NEUTRAL_SURFACE_TOKENS {
        assert!(
            is_achromatic(color),
            "neutral surface token {name} ({color:?}) must satisfy R == G == B"
        );
    }
    for c in [BG_VOID, BG_CANVAS, BG_RAIL, BG_SURFACE, BG_SURFACE2] {
        assert!(is_achromatic(c));
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));

    for size in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
        let compact = size.x < 1120.0;

        for &starter_id in STARTER_BUILD_IDS {
            app.dispatch(
                &ctx,
                SessionCommand::SelectBuild {
                    build_id: starter_id.into(),
                },
            )
            .expect("select starter");

            // 1. Leveling phase (default earliest stage) on Tab 1 with Command Rail expanded & collapsed.
            let first_leveling_id = app
                .session
                .active_build()
                .profiles
                .iter()
                .find(|p| p.phase.is_leveling())
                .expect("starter has leveling profile")
                .id
                .clone();
            app.dispatch(
                &ctx,
                SessionCommand::SelectProfile {
                    profile_id: first_leveling_id,
                },
            )
            .expect("select leveling profile");
            app.dispatch(
                &ctx,
                SessionCommand::SetActiveTab {
                    tab: AppTab::BuildGuide,
                },
            )
            .expect("tab 1");

            // Warmup frame + audited frame (expanded rail).
            let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
            let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
            assert_frame_invariants(&audit, size, &format!("{starter_id}/Leveling/Expanded"));

            assert!(
                audit
                    .texts
                    .iter()
                    .any(|(t, _)| t == "Nem Diablo 4 Companion"),
                "topbar must render exact solid title Nem Diablo 4 Companion"
            );
            assert!(
                audit
                    .texts
                    .iter()
                    .any(|(t, _)| t.contains("LEVELING (Lv 1")),
                "Command Rail must show LEVELING accordion group"
            );
            assert!(
                audit
                    .texts
                    .iter()
                    .any(|(t, _)| t.contains("ENDGAME (Lv 70+)")),
                "Command Rail must show ENDGAME accordion group"
            );
            assert!(
                audit
                    .texts
                    .iter()
                    .any(|(t, _)| t.contains("Unlocks at Level 70")),
                "Leveling Tab 1 must visibly mute Endgame War Plans with Unlocks at Level 70"
            );
            if compact {
                assert!(audit.texts.iter().any(|(t, _)| t == "1. Guide"));
                assert!(audit.texts.iter().any(|(t, _)| t == "2. Skills"));
                assert!(audit.texts.iter().any(|(t, _)| t == "3. Paragon"));
                assert!(audit.texts.iter().any(|(t, _)| t == "4. Gear"));
            } else {
                assert!(audit.texts.iter().any(|(t, _)| t == "1. Build Guide"));
                assert!(audit.texts.iter().any(|(t, _)| t == "2. Skill Tree"));
                assert!(audit.texts.iter().any(|(t, _)| t == "3. Paragon"));
                assert!(audit.texts.iter().any(|(t, _)| t == "4. Gear & Trade"));
            }

            // 2. Endgame phase on Tab 1.
            let first_endgame_id = app
                .session
                .active_build()
                .profiles
                .iter()
                .find(|p| !p.phase.is_leveling())
                .expect("starter has endgame profile")
                .id
                .clone();
            app.dispatch(
                &ctx,
                SessionCommand::SelectProfile {
                    profile_id: first_endgame_id,
                },
            )
            .expect("select endgame profile");
            let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
            let eg_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
            assert_frame_invariants(&eg_audit, size, &format!("{starter_id}/Endgame/Expanded"));
            assert!(
                eg_audit
                    .texts
                    .iter()
                    .any(|(t, _)| t.contains("ACTIVE ENDGAME WAR PLANS")),
                "Endgame Tab 1 must render War Plans section"
            );
            assert!(
                eg_audit.texts.iter().any(|(t, _)| t.contains("Planned:")),
                "Command Rail must display separate unclamped Planned Paragon readout in Endgame"
            );

            // 3. Collapsed Command Rail (36px) across Tabs 1–4.
            app.dispatch(&ctx, SessionCommand::ToggleCommandRail)
                .expect("collapse rail");
            for tab in [
                AppTab::BuildGuide,
                AppTab::SkillTree,
                AppTab::Paragon,
                AppTab::GearAndTrade,
            ] {
                app.dispatch(&ctx, SessionCommand::SetActiveTab { tab })
                    .expect("switch tab");
                let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
                let col_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
                assert_frame_invariants(
                    &col_audit,
                    size,
                    &format!("{starter_id}/{tab:?}/Collapsed"),
                );
                assert!(
                    col_audit.texts.iter().any(|(t, _)| t == "»"),
                    "collapsed Command Rail must persist expand button across {tab:?}"
                );
            }
            app.dispatch(&ctx, SessionCommand::ToggleCommandRail)
                .expect("re-expand rail");
        }
    }
}

#[test]
fn keyboard_shortcuts_modals_settings_popover_effects_and_all_eight_class_mechanics_render_cleanly()
{
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
    let size = Vec2::new(1280.0, 820.0);

    // 1. CLI --popover settings override opens Settings popover cleanly.
    let cli = parse_cli_args(["--popover", "settings", "--tab", "guide"]);
    app.apply_startup_overrides(&cli);
    assert!(app.settings_popover_open);
    let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let settings_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
    assert_frame_invariants(&settings_audit, size, "SettingsPopover");
    assert!(
        settings_audit
            .texts
            .iter()
            .any(|(t, _)| t == "Settings & Trade Defaults")
    );
    app.settings_popover_open = false;

    // 2. Ctrl+1..4 keyboard shortcuts switch across all 4 tabs.
    for (key, expected_tab) in [
        (Key::Num2, AppTab::SkillTree),
        (Key::Num3, AppTab::Paragon),
        (Key::Num4, AppTab::GearAndTrade),
        (Key::Num1, AppTab::BuildGuide),
    ] {
        let _ = render_audited_frame(
            &ctx,
            &mut app,
            size,
            vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
        );
        assert_eq!(app.session.active_tab(), expected_tab);
    }

    // 3. Modals (+ Import, Attach Companion Guide, Rename, Import JSON, Confirm Delete) render within bounds.
    let modals = [
        ActiveModal::ImportMaxroll {
            url_input: "https://maxroll.gg/d4/planner/pp1us908".into(),
            error: None,
            status: Some("Fetching...".into()),
        },
        ActiveModal::AttachCompanion {
            target_build_id: "starter_paladin_blessed_hammer".into(),
            target_build_name: "Blessed Hammer Paladin".into(),
            url_input: String::new(),
            error: Some("Class mismatch".into()),
            status: None,
        },
        ActiveModal::RenameBuild {
            build_id: "starter_paladin_blessed_hammer".into(),
            name_input: "My Paladin".into(),
            error: None,
        },
        ActiveModal::ImportJson {
            json_input: "{}".into(),
            error: None,
        },
        ActiveModal::ConfirmDelete {
            build_id: "starter_rogue_barrage".into(),
            build_name: "Barrage Rogue".into(),
            error: None,
        },
    ];
    for modal in modals {
        app.active_modal = Some(modal);
        let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
        let modal_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
        assert_frame_invariants(&modal_audit, size, "ActiveModal");
    }
    app.active_modal = None;

    // 4. JumpToSlot switches directly from Tab 1 to exact slot on Tab 4.
    app.dispatch(
        &ctx,
        SessionCommand::JumpToSlot {
            slot: PaperDollSlotId::Gear(GearSlotId::Amulet),
        },
    )
    .expect("jump to amulet");
    assert_eq!(app.session.active_tab(), AppTab::GearAndTrade);
    assert_eq!(
        app.session.selected_slot(),
        PaperDollSlotId::Gear(GearSlotId::Amulet)
    );

    // 5. SessionEffect interpreter emits OpenUrl and CopyText commands cleanly.
    app.dispatch(
        &ctx,
        SessionCommand::OpenTradeLink {
            slot: PaperDollSlotId::Gear(GearSlotId::Helm),
        },
    )
    .expect("open trade link");
    app.dispatch(
        &ctx,
        SessionCommand::CopyAffixChip {
            text: "+Cooldown Reduction".into(),
        },
    )
    .expect("copy affix chip");
    let eff_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
    assert!(
        eff_audit.output_commands.iter().any(
            |c| matches!(c, OutputCommand::OpenUrl(u) if u.url.starts_with("https://diablo.trade/"))
        ),
        "OpenTradeLink must emit OutputCommand::OpenUrl targeting diablo.trade"
    );
    assert!(
        eff_audit
            .output_commands
            .iter()
            .any(|c| matches!(c, OutputCommand::CopyText(t) if t == "+Cooldown Reduction")),
        "CopyAffixChip must emit OutputCommand::CopyText"
    );

    // 6. All 8 Diablo IV classes & ClassMechanic variants render cleanly in Endgame Tab 1.
    let all_mechanics: [(ClassId, ClassMechanic); 8] = [
        (
            ClassId::Sorcerer,
            ClassMechanic::SorcererEnchantments {
                slots: vec!["Firebolt".into(), "Teleport".into()],
            },
        ),
        (
            ClassId::Druid,
            ClassMechanic::DruidSpiritBoons {
                boons: BTreeMap::from([("Deer".into(), vec!["Wariness".into()])]),
                bonded_spirit: Some("Eagle".into()),
            },
        ),
        (
            ClassId::Barbarian,
            ClassMechanic::BarbarianArsenal {
                technique: Some("TwoHandedAxe".into()),
                weapon_assignments: BTreeMap::from([("Whirlwind".into(), "Slashing".into())]),
            },
        ),
        (
            ClassId::Rogue,
            ClassMechanic::RogueSpecialization {
                specialization: "ComboPoints".into(),
            },
        ),
        (
            ClassId::Necromancer,
            ClassMechanic::NecromancerBookOfTheDead {
                minion_spec: BTreeMap::from([("Golem".into(), "Sacrifice".into())]),
                upgrades: vec!["IronGolem".into()],
            },
        ),
        (
            ClassId::Spiritborn,
            ClassMechanic::SpiritbornSpiritHall {
                primary_spirit: "Eagle".into(),
                secondary_spirit: Some("Jaguar".into()),
            },
        ),
        (
            ClassId::Paladin,
            ClassMechanic::PaladinOath {
                oath: "Paladin_Oath_Angel".into(),
            },
        ),
        (
            ClassId::Warlock,
            ClassMechanic::WarlockShardFragment {
                shard: Some("AbyssalShard".into()),
                fragment: Some("SoulFragment".into()),
            },
        ),
    ];

    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::BuildGuide,
        },
    )
    .expect("tab 1");

    for (class, mech) in all_mechanics {
        let pack = BuildPack {
            id: format!("test_class_{:?}", class).to_ascii_lowercase(),
            name: format!("{:?} Endgame Test", class),
            class,
            season: 16,
            profiles: vec![ProgressionProfile {
                id: "eg_starter".into(),
                display_name: "Endgame · Starter (Lv 70)".into(),
                phase: ProgressionPhase::Endgame {
                    target_paragon: 200,
                },
                skill_point_budget: 70,
                class_mechanic: Some(mech),
                target_items: BTreeMap::from([(
                    PaperDollSlotId::Gear(GearSlotId::Helm),
                    TargetItem {
                        slot: PaperDollSlotId::Gear(GearSlotId::Helm),
                        item_id: "Helm_Test".into(),
                        display_name: "Heir of Perdition".into(),
                        base_type: "Helm".into(),
                        rarity: ItemRarity::Mythic,
                        item_power: 800,
                        ..TargetItem::default()
                    },
                )]),
                ..ProgressionProfile::default()
            }],
            ..BuildPack::default()
        };
        app.dispatch(&ctx, SessionCommand::ImportBuildPack { pack })
            .expect("import class pack");
        let _ = render_audited_frame(&ctx, &mut app, Vec2::new(960.0, 600.0), Vec::new());
        let cls_audit = render_audited_frame(&ctx, &mut app, Vec2::new(960.0, 600.0), Vec::new());
        assert_frame_invariants(
            &cls_audit,
            Vec2::new(960.0, 600.0),
            &format!("ClassMechanic/{class:?}"),
        );
    }
}

#[test]
fn cli_version_flag_exits_zero_and_prints_canonical_version() {
    let bin = env!("CARGO_BIN_EXE_NemDiablo4Companion");
    let output = Command::new(bin)
        .arg("--version")
        .output()
        .expect("execute NemDiablo4Companion --version");
    assert!(
        output.status.success(),
        "--version must exit 0, got {:?}",
        output.status
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(stdout.trim(), "NemDiablo4Companion 0.1.0");
}

fn assert_rects_non_overlapping(a_lbl: &str, a: Rect, b_lbl: &str, b: Rect, context: &str) {
    let overlap = a.intersect(b);
    assert!(
        !overlap.is_positive(),
        "{context}: '{a_lbl}' ({a:?}) overlaps '{b_lbl}' ({b:?}) by {overlap:?}"
    );
}

#[test]
fn s1_1_command_rail_counters_have_zero_overlap_at_1280_and_960_in_leveling_and_endgame() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));

    let profiles = ["lv_1_15", "endgame_starter"];
    let sizes = [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)];

    for prof_id in profiles {
        app.dispatch(
            &ctx,
            SessionCommand::SelectProfile {
                profile_id: prof_id.into(),
            },
        )
        .expect("select profile");
        let is_leveling = app.session.active_profile().phase.is_leveling();
        if !is_leveling {
            app.dispatch(&ctx, SessionCommand::SetParagon { paragon: 250 })
                .expect("set 3-digit paragon");
        }

        for size in sizes {
            let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
            let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
            let label = format!("S1-1/{prof_id}/{}x{}", size.x, size.y);
            assert_frame_invariants(&audit, size, &label);

            let rail_w = if size.x >= 1120.0 { 220.0 } else { 204.0 };
            let rail_texts: Vec<(String, Rect)> = audit
                .texts
                .iter()
                .filter(|(_, r)| r.right() <= rail_w + 2.0)
                .cloned()
                .collect();

            let level_hdr = rail_texts
                .iter()
                .find(|(t, _)| t == "LEVEL")
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("{label}: missing LEVEL label"));
            let paragon_hdr = rail_texts
                .iter()
                .find(|(t, _)| t == "PARAGON")
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("{label}: missing PARAGON label"));

            // Counter band spans vertically from just above LEVEL header to ~44px below it.
            let band_top = level_hdr.top().min(paragon_hdr.top()) - 4.0;
            let band_bottom = level_hdr.bottom().max(paragon_hdr.bottom()) + 36.0;
            let counter_items: Vec<(String, Rect)> = rail_texts
                .into_iter()
                .filter(|(_, r)| r.top() >= band_top && r.bottom() <= band_bottom)
                .collect();

            assert!(
                counter_items.len() >= 6,
                "{label}: expected at least 6 counter text/button glyphs, got {counter_items:?}"
            );

            // Every pair of rendered text/button glyphs inside LEVEL & PARAGON cards must be strictly disjoint.
            for i in 0..counter_items.len() {
                for j in (i + 1)..counter_items.len() {
                    assert_rects_non_overlapping(
                        &counter_items[i].0,
                        counter_items[i].1,
                        &counter_items[j].0,
                        counter_items[j].1,
                        &label,
                    );
                }
            }

            // LEVEL value must sit below LEVEL header (stacked vertically, not colliding horizontally).
            let expected_lv = format!("{}", app.session.active_progress().level);
            let (_, lv_val_rect) = counter_items
                .iter()
                .find(|(t, r)| t == &expected_lv && r.center().x < paragon_hdr.left())
                .unwrap_or_else(|| panic!("{label}: missing level value '{expected_lv}'"));
            assert!(
                lv_val_rect.top() >= level_hdr.bottom() - 0.5,
                "{label}: LEVEL value ({lv_val_rect:?}) must stack below LEVEL header ({level_hdr:?})"
            );
        }
    }
}

#[test]
fn s1_2_tab1_headers_do_not_overlap_right_status_pills_at_960x600() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
    let size = Vec2::new(960.0, 600.0);

    let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
    assert_frame_invariants(&audit, size, "S1-2/Tab1/960x600");

    // 1. Left panel header title vs right status pill (`Lv 1–15 · 0 Paragon`).
    let (pill_txt, pill_rect) = audit
        .texts
        .iter()
        .find(|(t, _)| t.contains("0 Paragon") && t.contains("Lv 1"))
        .expect("Tab 1 left panel status pill must render at 960x600");
    let (hdr_txt, hdr_rect) = audit
        .texts
        .iter()
        .find(|(t, r)| {
            (t.contains("Skill Bar") || t.contains("Leveling"))
                && r.left() > 200.0
                && (r.center().y - pill_rect.center().y).abs() < 12.0
                && r.left() < pill_rect.left()
        })
        .expect("Tab 1 left panel header title must render on same row as status pill");
    assert!(
        hdr_rect.right() + 8.0 <= pill_rect.left(),
        "S1-2 Tab 1 header '{hdr_txt}' ({hdr_rect:?}) overlaps pill '{pill_txt}' ({pill_rect:?})"
    );

    // 2. Paladin Oath unlock cue header vs `Unlocks at Level 15` pill.
    let (oath_pill_txt, oath_pill_rect) = audit
        .texts
        .iter()
        .find(|(t, _)| t == "Unlocks at Level 15")
        .expect("Tab 1 Paladin Oath unlock badge must render at 960x600");
    let (oath_hdr_txt, oath_hdr_rect) = audit
        .texts
        .iter()
        .find(|(t, r)| {
            t.contains("PALADIN OATH") && (r.center().y - oath_pill_rect.center().y).abs() < 12.0
        })
        .expect("Tab 1 Paladin Oath section header must render on same row as badge");
    assert!(
        oath_hdr_rect.right() + 8.0 <= oath_pill_rect.left(),
        "S1-2 Tab 1 Oath header '{oath_hdr_txt}' ({oath_hdr_rect:?}) overlaps pill '{oath_pill_txt}' ({oath_pill_rect:?})"
    );

    // 3. Right panel header title vs `Open Paper Doll ->` button.
    let (btn_txt, btn_rect) = audit
        .texts
        .iter()
        .find(|(t, _)| t.contains("Open Paper Doll"))
        .expect("Tab 1 right panel Open Paper Doll button must render at 960x600");
    let (rhdr_txt, rhdr_rect) = audit
        .texts
        .iter()
        .find(|(t, r)| {
            t.contains("Codex")
                && (r.center().y - btn_rect.center().y).abs() < 12.0
                && r.left() < btn_rect.left()
        })
        .expect("Tab 1 right panel header title must render on same row as Open Paper Doll button");
    assert!(
        rhdr_rect.right() + 2.0 <= btn_rect.left(),
        "S1-2 Tab 1 right header '{rhdr_txt}' ({rhdr_rect:?}) overlaps button '{btn_txt}' ({btn_rect:?})"
    );
}

#[test]
fn g1_unclipped_bounds_helper_catches_synthetic_clipped_horizontal_overflow() {
    let viewport_w = 960.0_f32;
    let clip_rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(viewport_w, 600.0));

    // Synthetic overflowing shape (simulating old SP3: `x=933..1046` inside a `960px` clip rect).
    let overflow_rect = Shape::rect_filled(
        Rect::from_min_max(Pos2::new(933.0, 70.0), Pos2::new(1046.0, 96.0)),
        0.0,
        eframe::egui::Color32::WHITE,
    );
    let mut audit = FrameAudit::empty(Vec::new());
    inspect_shape_unclipped(&overflow_rect, clip_rect, viewport_w, &[], None, &mut audit);
    assert!(
        audit.max_right > viewport_w + 80.0,
        "G1 helper MUST detect raw unclipped horizontal overflow (got max_right={})",
        audit.max_right
    );

    // Explicit canvas exemption ONLY exempts shapes whose clip_rect sits inside the exempt canvas.
    let canvas_rect = Rect::from_min_max(Pos2::new(220.0, 90.0), Pos2::new(700.0, 580.0));
    let mut canvas_audit = FrameAudit::empty(Vec::new());
    inspect_shape_unclipped(
        &overflow_rect,
        canvas_rect,
        viewport_w,
        &[canvas_rect],
        None,
        &mut canvas_audit,
    );
    assert!(
        canvas_audit.max_right.is_infinite() && canvas_audit.max_right.is_sign_negative(),
        "shapes strictly inside exempt pan/zoom canvas clip_rect should be exempted"
    );
}

#[test]
fn sp3_sp4_all_31_starter_profiles_across_tabs_1_to_4_fit_unclipped_bounds_and_emit_zero_raw_markup()
 {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));

    let forbidden_tokens = [
        "{if:",
        "{else}",
        "{/if}",
        "{c_",
        "{/c}",
        "[Affix_Value",
        "[Affix_Flat",
        "{value",
        "|4",
    ];

    let mut total_profiles = 0usize;
    for &starter_id in STARTER_BUILD_IDS {
        app.dispatch(
            &ctx,
            SessionCommand::SelectBuild {
                build_id: starter_id.into(),
            },
        )
        .expect("select starter");
        let profile_ids: Vec<String> = app
            .session
            .active_build()
            .profiles
            .iter()
            .map(|p| p.id.clone())
            .collect();
        total_profiles += profile_ids.len();

        for profile_id in profile_ids {
            app.dispatch(
                &ctx,
                SessionCommand::SelectProfile {
                    profile_id: profile_id.clone(),
                },
            )
            .expect("select profile");

            for tab in [
                AppTab::BuildGuide,
                AppTab::SkillTree,
                AppTab::Paragon,
                AppTab::GearAndTrade,
            ] {
                app.dispatch(&ctx, SessionCommand::SetActiveTab { tab })
                    .expect("set tab");

                for size in [Vec2::new(960.0, 600.0), Vec2::new(1280.0, 820.0)] {
                    let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
                    let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
                    assert_frame_invariants(
                        &audit,
                        size,
                        &format!("SP3/{starter_id}/{profile_id}/{tab:?}"),
                    );

                    if matches!(tab, AppTab::BuildGuide | AppTab::GearAndTrade) {
                        for rendered in &audit.all_text_strings {
                            for tok in forbidden_tokens {
                                assert!(
                                    !rendered.contains(tok),
                                    "SP4: raw markup '{tok}' rendered on {starter_id}/{profile_id}/{tab:?}: {rendered:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    assert_eq!(
        total_profiles, 31,
        "expected all 31 starter profiles across 4 bundled Season 16 starters"
    );

    // Also verify Tab 1 with Command Rail collapsed at 960x600 and 1280x820.
    app.dispatch(&ctx, SessionCommand::ToggleCommandRail)
        .expect("collapse rail");
    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::BuildGuide,
        },
    )
    .expect("tab 1");
    for size in [Vec2::new(960.0, 600.0), Vec2::new(1280.0, 820.0)] {
        let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
        let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
        assert_frame_invariants(&audit, size, "SP3/CollapsedRail/Tab1");
    }
}
