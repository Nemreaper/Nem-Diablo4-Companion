//! Ticket 05 headless `egui::Context` integration tests for Tab 2 (`2. Skill Tree`)
//! and Tab 3 (`3. Paragon`) at `1280x820` and `960x600`.
//!
//! Asserts zero panics, `min_left >= -0.5`, `max_right <= width + 0.5`,
//! every painted text shape `>= 12.0px`, strictly ONE `NEXT` callout badge,
//! docked right-hand ledger widths (`276px` / `240px`), interactive hit-testing,
//! Leveling gate (`is_leveling()`), Read-Only Endgame Preview, and zero-board
//! Endgame Paragon (`B15`) regression.

mod common;

use common::{FrameAudit, assert_unclipped_bounds_and_font, render_audited_frame};
use eframe::egui::{self, Event, Modifiers, PointerButton, Vec2};
use nem_diablo4_core::{
    AppPaths, AppTab, BuildPack, ClassId, ParagonStep, ProgressionPhase, ProgressionProfile,
    STARTER_BUILD_IDS, SessionCommand, load_embedded_catalog,
};
use nem_diablo4_window::app::CompanionApp;
use nem_diablo4_window::window_mode::compute_ledger_width;

fn assert_canvas_invariants(audit: &FrameAudit, size: Vec2, label: &str) {
    assert_unclipped_bounds_and_font(audit, size, label);
}

#[test]
fn tab2_skill_tree_level1_paladin_budget_single_next_ledger_refunds_and_click_toggle() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));

    // Default startup: Level 1 Blessed Hammer Paladin (`Lv 1–15`, 15p budget).
    assert_eq!(app.session.active_build().class, ClassId::Paladin);
    assert!(app.session.active_profile().phase.is_leveling());
    assert_eq!(app.session.active_profile().skill_point_budget, 15);

    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::SkillTree,
        },
    )
    .expect("switch to Tab 2");

    for size in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
        let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
        let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
        assert_canvas_invariants(&audit, size, "Tab2/Paladin/Lv1-15");

        // Docked right-hand Skill Step Ledger sits on the right at expected width.
        let ledger_w = compute_ledger_width(size.x);
        let ledger_hdr = audit
            .texts
            .iter()
            .find(|(t, _)| t == "Skill Step Ledger")
            .unwrap_or_else(|| panic!("missing Skill Step Ledger header at {}x{}", size.x, size.y));
        assert!(
            ledger_hdr.1.left() >= size.x - ledger_w - 24.0,
            "Skill Step Ledger must be permanently docked on the right (left={}, size={})",
            ledger_hdr.1.left(),
            size.x
        );

        // Strictly ONE `NEXT` canvas callout badge (zero duplicate frontier badges).
        let next_badges: Vec<_> = audit.texts.iter().filter(|(t, _)| t == "NEXT").collect();
        assert_eq!(
            next_badges.len(),
            1,
            "expected strictly ONE NEXT badge on Tab 2 canvas at {}x{}, found {}",
            size.x,
            size.y,
            next_badges.len()
        );

        // Docked ledger actions & budget cap readout.
        assert!(audit.texts.iter().any(|(t, _)| t.contains("15p")));
        assert!(audit.texts.iter().any(|(t, _)| t == "Mark Step Taken"));
        assert!(audit.texts.iter().any(|(t, _)| t == "Reset"));
    }

    // Verify interactive click-to-toggle on Point 1 node via hit_test_skill_node + CompanionSession::apply.
    let size = Vec2::new(1280.0, 820.0);
    let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let first_target = app
        .session
        .next_skill_node()
        .expect("Lv 1–15 has Point 1 target");
    assert_eq!(first_target.point_index, 0);

    let catalog = load_embedded_catalog();
    let pal_tree = catalog
        .class_skill_tree(ClassId::Paladin)
        .expect("Paladin tree");
    let target_node = pal_tree
        .nodes
        .iter()
        .find(|n| n.id.to_string() == first_target.node_id)
        .expect("Point 1 node exists in catalog tree");

    let click_pos = app
        .skill_tree_screen_pos_for_world((target_node.x, target_node.y))
        .expect("Tab 2 canvas rect recorded after frame");

    // Hover frames show tooltip with skill name, rank, & level req (frame 1 measures popup, frame 2 paints).
    let _ = render_audited_frame(&ctx, &mut app, size, vec![Event::PointerMoved(click_pos)]);
    let hover_audit =
        render_audited_frame(&ctx, &mut app, size, vec![Event::PointerMoved(click_pos)]);
    assert_canvas_invariants(&hover_audit, size, "Tab2/HoverTooltip");
    assert!(
        hover_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains(&target_node.name)),
        "hovering Point 1 node must surface skill name '{}'",
        target_node.name
    );
    assert!(
        hover_audit.texts.iter().any(|(t, _)| t.contains("Req Lv")),
        "hovering Point 1 node must surface tooltip with Req Lv"
    );

    // Click frame allocates rank 1 via CompanionSession::apply(ToggleSkillNode).
    let _ = render_audited_frame(
        &ctx,
        &mut app,
        size,
        vec![
            Event::PointerMoved(click_pos),
            Event::PointerButton {
                pos: click_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let _ = render_audited_frame(
        &ctx,
        &mut app,
        size,
        vec![
            Event::PointerMoved(click_pos),
            Event::PointerButton {
                pos: click_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert_eq!(
        app.session
            .active_progress()
            .allocated_skill_nodes
            .get(&first_target.node_id)
            .copied(),
        Some(1),
        "clicking Point 1 node on Tab 2 canvas must allocate rank 1"
    );

    // Respec refund banner displays when skill_refund_count() > 0.
    app.dispatch(
        &ctx,
        SessionCommand::ToggleSkillNode {
            node_id: "999999".into(),
        },
    )
    .expect("allocate extra off-snapshot node");
    assert!(app.session.skill_refund_count() > 0);
    let refund_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
    assert_canvas_invariants(&refund_audit, size, "Tab2/RespecRefund");
    assert!(
        refund_audit.texts.iter().any(|(t, _)| t.contains("Refund")),
        "Tab 2 must display respec refund count when skill_refund_count() > 0"
    );

    // Multi-step profile (Spiritborn endgame_starter has 2 skill_steps) renders cleanly at 960x600.
    app.dispatch(
        &ctx,
        SessionCommand::SelectBuild {
            build_id: "starter_spiritborn_crushing_hand".into(),
        },
    )
    .expect("select spiritborn");
    app.dispatch(
        &ctx,
        SessionCommand::SelectProfile {
            profile_id: "endgame_starter".into(),
        },
    )
    .expect("select spiritborn endgame starter");
    let _ = render_audited_frame(&ctx, &mut app, Vec2::new(960.0, 600.0), Vec::new());
    let sb_audit = render_audited_frame(&ctx, &mut app, Vec2::new(960.0, 600.0), Vec::new());
    assert_canvas_invariants(
        &sb_audit,
        Vec2::new(960.0, 600.0),
        "Tab2/Spiritborn/MultiStep",
    );
}

#[test]
fn tab3_paragon_leveling_gate_readonly_preview_and_b15_empty_endgame_regression() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));

    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::Paragon,
        },
    )
    .expect("switch to Tab 3");

    // Case A: Level 1 Blessed Hammer Paladin shows Leveling lock banner + Preview Endgame Paragon button.
    for size in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
        let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
        let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
        assert_canvas_invariants(&audit, size, "Tab3/LevelingGate");
        assert!(
            audit
                .texts
                .iter()
                .any(|(t, _)| t.contains("Paragon Unlocks at Level 70")),
            "Leveling Tab 3 must render Paragon Unlocks at Level 70 banner"
        );
        assert!(
            audit
                .texts
                .iter()
                .any(|(t, _)| t.contains("Preview Endgame Paragon")),
            "Leveling Tab 3 must offer Preview Endgame Paragon button when an Endgame profile exists"
        );
    }

    // Case B: Read-only Endgame Preview shows Switch to Endgame CTA and blocks node mutations.
    app.dispatch(
        &ctx,
        SessionCommand::SetPreviewEndgameParagon { enabled: true },
    )
    .expect("enable read-only preview");
    for size in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
        let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
        let preview_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
        assert_canvas_invariants(&preview_audit, size, "Tab3/ReadOnlyPreview");
        assert!(
            preview_audit
                .texts
                .iter()
                .any(|(t, _)| t.contains("Switch to Endgame · Starter")),
            "Read-only preview mode must show 'Switch to Endgame · Starter' CTA"
        );
        assert!(
            preview_audit
                .texts
                .iter()
                .any(|(t, _)| t == "5-Board Paragon Ledger"),
            "Read-only preview mode must render docked 5-Board Paragon Ledger"
        );
    }

    // Clicking a planned cell during preview must NOT mutate allocated_paragon_nodes.
    let size = Vec2::new(1280.0, 820.0);
    let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let next_preview_target = app
        .session
        .next_paragon_target(load_embedded_catalog())
        .expect("Endgame Starter has a next paragon target");
    let preview_click_pos = app
        .paragon_screen_pos_for_cell(
            &next_preview_target.board_id,
            next_preview_target.row,
            next_preview_target.col,
        )
        .expect("Tab 3 preview canvas must project planned cell");
    let _ = render_audited_frame(
        &ctx,
        &mut app,
        size,
        vec![
            Event::PointerMoved(preview_click_pos),
            Event::PointerButton {
                pos: preview_click_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let _ = render_audited_frame(
        &ctx,
        &mut app,
        size,
        vec![
            Event::PointerMoved(preview_click_pos),
            Event::PointerButton {
                pos: preview_click_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert!(
        app.session
            .active_progress()
            .allocated_paragon_nodes
            .is_empty(),
        "clicking Paragon canvas in read-only preview must block mutations"
    );

    // Case C: Leveling-only build (`preview_endgame_profile() == None`) hides Preview Endgame Paragon button.
    let leveling_only = BuildPack {
        id: "test_leveling_only".into(),
        name: "Leveling Only Paladin".into(),
        class: ClassId::Paladin,
        season: 16,
        profiles: vec![ProgressionProfile {
            id: "lv_1_15".into(),
            display_name: "Lv 1–15".into(),
            phase: ProgressionPhase::Leveling {
                min_level: 1,
                max_level: 15,
            },
            skill_point_budget: 15,
            ..ProgressionProfile::default()
        }],
        ..BuildPack::default()
    };
    app.dispatch(
        &ctx,
        SessionCommand::ImportBuildPack {
            pack: leveling_only,
        },
    )
    .expect("import leveling-only pack");
    assert!(app.session.preview_endgame_profile().is_none());
    let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let lo_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
    assert_canvas_invariants(&lo_audit, size, "Tab3/LevelingOnlyNoPreview");
    assert!(
        lo_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Paragon Unlocks at Level 70")),
        "Leveling-only build must still show Leveling lock banner"
    );
    assert!(
        !lo_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Preview Endgame Paragon")),
        "Preview Endgame Paragon button must be hidden when preview_endgame_profile() is None"
    );

    // Case D (`B15`): Endgame profile with `paragon_steps.is_empty()` (`target_paragon == 0`)
    // AND Endgame profile with an active `ParagonStep` where `boards.is_empty()` must NEVER
    // panic and NEVER show the Leveling banner.
    let b15_pack = BuildPack {
        id: "test_b15_empty_endgame".into(),
        name: "Empty Endgame Paragon Regression".into(),
        class: ClassId::Paladin,
        season: 16,
        profiles: vec![
            ProgressionProfile {
                id: "eg_no_steps".into(),
                display_name: "Endgame · Zero Steps".into(),
                phase: ProgressionPhase::Endgame { target_paragon: 0 },
                paragon_steps: Vec::new(),
                ..ProgressionProfile::default()
            },
            ProgressionProfile {
                id: "eg_empty_boards".into(),
                display_name: "Endgame · Empty Boards".into(),
                phase: ProgressionPhase::Endgame { target_paragon: 0 },
                paragon_steps: vec![ParagonStep {
                    id: "empty_step".into(),
                    display_name: "Empty Step".into(),
                    boards: Vec::new(),
                }],
                ..ProgressionProfile::default()
            },
        ],
        ..BuildPack::default()
    };
    app.dispatch(&ctx, SessionCommand::ImportBuildPack { pack: b15_pack })
        .expect("import B15 regression pack");

    for profile_id in ["eg_no_steps", "eg_empty_boards"] {
        app.dispatch(
            &ctx,
            SessionCommand::SelectProfile {
                profile_id: profile_id.into(),
            },
        )
        .expect("select B15 profile");
        for vp in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
            let _ = render_audited_frame(&ctx, &mut app, vp, Vec::new());
            let b15_audit = render_audited_frame(&ctx, &mut app, vp, Vec::new());
            assert_canvas_invariants(&b15_audit, vp, &format!("Tab3/B15/{profile_id}"));
            assert!(
                !b15_audit
                    .texts
                    .iter()
                    .any(|(t, _)| t.contains("Paragon Unlocks at Level 70")),
                "B15 regression ({profile_id}): Endgame profile with 0 boards must NOT show Leveling banner"
            );
            assert!(
                b15_audit
                    .texts
                    .iter()
                    .any(|(t, _)| t.contains("No Paragon Boards")),
                "B15 regression ({profile_id}): must render clean empty Endgame Paragon state"
            );
        }
    }
}

#[test]
fn tab3_endgame_5board_branching_paladin_rotated_click_unclamped_342p_and_all_starters_bounds() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));

    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::Paragon,
        },
    )
    .expect("switch to Tab 3");
    app.dispatch(
        &ctx,
        SessionCommand::SelectProfile {
            profile_id: "endgame_starter".into(),
        },
    )
    .expect("select Paladin Endgame Starter (wb6xyg0u 5-board branching)");

    for size in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
        let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
        let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
        assert_canvas_invariants(&audit, size, "Tab3/Paladin/EndgameStarter");

        // Docked right-hand 5-Board Paragon Ledger sits at exact expected width.
        let ledger_w = compute_ledger_width(size.x);
        let ledger_hdr = audit
            .texts
            .iter()
            .find(|(t, _)| t == "5-Board Paragon Ledger")
            .unwrap_or_else(|| {
                panic!(
                    "missing 5-Board Paragon Ledger header at {}x{}",
                    size.x, size.y
                )
            });
        assert!(
            ledger_hdr.1.left() >= size.x - ledger_w - 24.0,
            "5-Board Paragon Ledger must be docked on the right"
        );

        // Strictly ONE `NEXT` badge painted on the canvas.
        let next_badges: Vec<_> = audit.texts.iter().filter(|(t, _)| t == "NEXT").collect();
        assert_eq!(
            next_badges.len(),
            1,
            "expected strictly ONE NEXT badge on Tab 3 canvas at {}x{}, found {}",
            size.x,
            size.y,
            next_badges.len()
        );

        // 1-click B1..B5 board chips, Glyph toggle, rotations, and action buttons present.
        for chip in ["B1", "B2", "B3", "B4", "B5"] {
            assert!(
                audit.texts.iter().any(|(t, _)| t == chip),
                "missing board centering chip {chip} at {}x{}",
                size.x,
                size.y
            );
        }
        assert!(audit.texts.iter().any(|(t, _)| t == "Mark Board Taken"));
        assert!(audit.texts.iter().any(|(t, _)| t == "Mark Step Taken"));
        assert!(audit.texts.iter().any(|(t, _)| t == "Reset"));
        assert!(audit.texts.iter().any(|(t, _)| t == "223P"));
        assert!(audit.texts.iter().any(|(t, _)| t.contains("270°")));
        assert!(audit.texts.iter().any(|(t, _)| t.contains("180°")));
    }

    // Hover & click an unrotated cell `(0, 10)` on the 270°-rotated board `Paragon_Paladin_01`
    // -> verifies rotated screen projection -> `hit_test_paragon_cell` -> `ToggleParagonNode`!
    let size = Vec2::new(1280.0, 820.0);
    let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let rotated_click_pos = app
        .paragon_screen_pos_for_cell("Paragon_Paladin_01", 0, 10)
        .expect("Paragon_Paladin_01 (270 deg) cell (0, 10) must project to screen");

    let _ = render_audited_frame(
        &ctx,
        &mut app,
        size,
        vec![Event::PointerMoved(rotated_click_pos)],
    );
    let hover_audit = render_audited_frame(
        &ctx,
        &mut app,
        size,
        vec![Event::PointerMoved(rotated_click_pos)],
    );
    assert_canvas_invariants(&hover_audit, size, "Tab3/RotatedHoverTooltip");
    assert!(
        hover_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Unrotated (0, 10)")),
        "hovering rotated Paragon_Paladin_01 cell must report unrotated (0, 10) via hit_test_paragon_cell"
    );

    let _ = render_audited_frame(
        &ctx,
        &mut app,
        size,
        vec![
            Event::PointerMoved(rotated_click_pos),
            Event::PointerButton {
                pos: rotated_click_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let _ = render_audited_frame(
        &ctx,
        &mut app,
        size,
        vec![
            Event::PointerMoved(rotated_click_pos),
            Event::PointerButton {
                pos: rotated_click_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert!(
        app.session
            .active_progress()
            .allocated_paragon_nodes
            .contains(&("Paragon_Paladin_01".to_string(), 0, 10)),
        "clicking 270°-rotated board cell must toggle exact unrotated (0, 10) coordinate"
    );

    // Toggle Glyph Radius Overlay OFF and verify clean render.
    app.paragon_ui.show_glyph_radius = false;
    let no_glyph_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
    assert_canvas_invariants(&no_glyph_audit, size, "Tab3/GlyphOverlayOff");
    assert!(no_glyph_audit.texts.iter().any(|(t, _)| t == "OFF"));
    app.paragon_ui.show_glyph_radius = true;

    // Spiritborn 7-step Endgame Paragon verifies unclamped `342P` planned count & multi-step scrubber.
    app.dispatch(
        &ctx,
        SessionCommand::SelectBuild {
            build_id: "starter_spiritborn_crushing_hand".into(),
        },
    )
    .expect("select spiritborn");
    app.dispatch(
        &ctx,
        SessionCommand::SelectProfile {
            profile_id: "endgame_endgame".into(),
        },
    )
    .expect("select spiritborn endgame");
    let last_step_idx = app.session.active_profile().paragon_steps.len() - 1;
    assert_eq!(last_step_idx, 6);
    app.dispatch(
        &ctx,
        SessionCommand::SetParagonStepCursor {
            step_idx: last_step_idx,
        },
    )
    .expect("select final 342P step");
    for vp in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
        let _ = render_audited_frame(&ctx, &mut app, vp, Vec::new());
        let sb_audit = render_audited_frame(&ctx, &mut app, vp, Vec::new());
        assert_canvas_invariants(&sb_audit, vp, "Tab3/Spiritborn/342P");
        assert!(
            sb_audit.texts.iter().any(|(t, _)| t == "342P"),
            "Spiritborn final Paragon step must display unclamped 342P count"
        );
    }

    // Full sweep across all 4 Season 16 starters on Tabs 2 & 3 (Endgame) at 1280x820 and 960x600.
    for &starter_id in STARTER_BUILD_IDS {
        app.dispatch(
            &ctx,
            SessionCommand::SelectBuild {
                build_id: starter_id.into(),
            },
        )
        .expect("select starter");
        let eg_id = app
            .session
            .active_build()
            .profiles
            .iter()
            .find(|p| !p.phase.is_leveling())
            .expect("starter has endgame profile")
            .id
            .clone();
        app.dispatch(&ctx, SessionCommand::SelectProfile { profile_id: eg_id })
            .expect("select endgame profile");

        for tab in [AppTab::SkillTree, AppTab::Paragon] {
            app.dispatch(&ctx, SessionCommand::SetActiveTab { tab })
                .expect("switch tab");
            for vp in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
                let _ = render_audited_frame(&ctx, &mut app, vp, Vec::new());
                let audit = render_audited_frame(&ctx, &mut app, vp, Vec::new());
                assert_canvas_invariants(&audit, vp, &format!("Sweep/{starter_id}/{tab:?}"));
            }
        }
    }
}

#[test]
fn s2_1_single_next_paragon_node_never_shows_raw_generic_normal_id() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::Paragon,
        },
    )
    .expect("switch to Tab 3");

    let size = Vec2::new(1280.0, 820.0);
    for &starter_id in STARTER_BUILD_IDS {
        app.dispatch(
            &ctx,
            SessionCommand::SelectBuild {
                build_id: starter_id.into(),
            },
        )
        .expect("select starter");
        let eg_id = app
            .session
            .active_build()
            .profiles
            .iter()
            .find(|p| !p.phase.is_leveling())
            .expect("starter has endgame profile")
            .id
            .clone();
        app.dispatch(&ctx, SessionCommand::SelectProfile { profile_id: eg_id })
            .expect("select endgame profile");

        let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
        let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
        assert_canvas_invariants(&audit, size, &format!("S2-1/{starter_id}"));

        for (txt, _) in &audit.texts {
            assert!(
                !txt.contains("Generic_Normal_") && !txt.contains("Generic_Magic_"),
                "S2-1: starter '{starter_id}' rendered raw internal Paragon node ID: {txt:?}"
            );
        }
    }
}

#[test]
fn s2_2_tab3_leveling_gate_removes_duplicate_green_subtitle() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
    assert!(app.session.active_profile().phase.is_leveling());
    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::Paragon,
        },
    )
    .expect("switch to Tab 3");

    let size = Vec2::new(1280.0, 820.0);
    let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
    assert_canvas_invariants(&audit, size, "S2-2/Tab3/LevelingGate");

    let heading_count = audit
        .texts
        .iter()
        .filter(|(t, _)| t.contains("Paragon Unlocks at Level 70"))
        .count();
    assert_eq!(
        heading_count, 1,
        "S2-2: Tab 3 Leveling Gate must render 'Paragon Unlocks at Level 70' exactly once (heading only, no duplicate green subtitle)"
    );
    assert!(
        !audit
            .texts
            .iter()
            .any(|(t, _)| t == "Paragon Unlocks at Level 70 · Currently Leveling · 0 Paragon"),
        "S2-2: duplicate green subtitle must be removed"
    );
    assert!(
        audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Currently Leveling") && t.contains("0 Paragon")),
        "S2-2: top status pill must remain visible"
    );
}
