//! Ticket 06 headless `egui::Context` and Paper Doll geometry integration tests
//! for Tab 4 (`4. Gear & Trade`) at `1280x820` and `960x600`.

mod common;

use std::collections::BTreeMap;

use common::{
    FrameAudit as Tab4FrameAudit, assert_unclipped_bounds_and_font, render_audited_frame,
};
use eframe::egui::{self, Event, Modifiers, OutputCommand, PointerButton, Vec2};
use nem_diablo4_core::{
    AppPaths, AppTab, BuildPack, ChecklistFlag, ClassId, GearSlotId, ItemRarity, PaperDollSlotId,
    ProgressionPhase, ProgressionProfile, STARTER_BUILD_IDS, SessionCommand, SessionError,
    SocketEntry, SocketKind, TalismanSlotId, TargetAffix, TargetItem, load_embedded_catalog,
};
use nem_diablo4_window::app::{ActiveModal, CompanionApp};
use nem_diablo4_window::paper_doll::{
    ARMOR_JEWELRY_ROWS, is_valid_slot_for_class, summarize_sockets, summarize_talisman_sets,
    weapon_section_label, weapon_slot_rows,
};
use nem_diablo4_window::theme::{NEUTRAL_SURFACE_TOKENS, is_achromatic};

fn assert_tab4_invariants(audit: &Tab4FrameAudit, size: Vec2, label: &str) {
    assert_unclipped_bounds_and_font(audit, size, label);
}

#[test]
fn paper_doll_geometry_adapts_2_3_4_weapons_with_zero_filler_cells_and_classifies_sockets_and_sets()
{
    // Exactly 8 armor/jewelry slots in 3 rows with zero filler 9th cell.
    let armor_slots: Vec<GearSlotId> = ARMOR_JEWELRY_ROWS
        .iter()
        .flatten()
        .copied()
        .flatten()
        .collect();
    assert_eq!(armor_slots.len(), 8);
    assert!(ARMOR_JEWELRY_ROWS[2][2].is_none());

    // Standard2 (6 classes): 1 row x 2 weapons.
    for class in [
        ClassId::Sorcerer,
        ClassId::Druid,
        ClassId::Necromancer,
        ClassId::Spiritborn,
        ClassId::Paladin,
        ClassId::Warlock,
    ] {
        let rows = weapon_slot_rows(class);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0], &[GearSlotId::MainHand, GearSlotId::OffHand]);
        assert_eq!(weapon_section_label(class), "CLASS ARSENAL (2 WEAPONS)");
        assert!(is_valid_slot_for_class(
            class,
            PaperDollSlotId::Gear(GearSlotId::MainHand)
        ));
        assert!(!is_valid_slot_for_class(
            class,
            PaperDollSlotId::Gear(GearSlotId::TwoHandBludgeoning)
        ));
    }

    // Rogue3: 1 row x 3 weapons.
    let rogue_rows = weapon_slot_rows(ClassId::Rogue);
    assert_eq!(rogue_rows.len(), 1);
    assert_eq!(
        rogue_rows[0],
        &[
            GearSlotId::Ranged,
            GearSlotId::DualWieldMain,
            GearSlotId::DualWieldOff
        ]
    );
    assert_eq!(
        weapon_section_label(ClassId::Rogue),
        "CLASS ARSENAL (3 WEAPONS)"
    );
    assert!(is_valid_slot_for_class(
        ClassId::Rogue,
        PaperDollSlotId::Gear(GearSlotId::Ranged)
    ));
    assert!(!is_valid_slot_for_class(
        ClassId::Rogue,
        PaperDollSlotId::Gear(GearSlotId::MainHand)
    ));

    // Barbarian4: 2x2 grid of 4 weapons.
    let barb_rows = weapon_slot_rows(ClassId::Barbarian);
    assert_eq!(barb_rows.len(), 2);
    assert_eq!(
        barb_rows[0],
        &[GearSlotId::TwoHandBludgeoning, GearSlotId::TwoHandSlashing]
    );
    assert_eq!(
        barb_rows[1],
        &[GearSlotId::DualWieldMain, GearSlotId::DualWieldOff]
    );
    assert_eq!(
        weapon_section_label(ClassId::Barbarian),
        "CLASS ARSENAL (4 WEAPONS)"
    );
    assert!(is_valid_slot_for_class(
        ClassId::Barbarian,
        PaperDollSlotId::Gear(GearSlotId::TwoHandBludgeoning)
    ));
    assert!(is_valid_slot_for_class(
        ClassId::Barbarian,
        PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal)
    ));

    // Socket classifier distinguishes Gems from Runeword Ritual + Invocation.
    let sockets = vec![
        SocketEntry {
            socket_id: "Gem_Ruby_07".into(),
            display_name: "Grand Ruby".into(),
            kind: SocketKind::Gem,
        },
        SocketEntry {
            socket_id: "Gem_Ruby_07".into(),
            display_name: "Grand Ruby".into(),
            kind: SocketKind::Gem,
        },
        SocketEntry {
            socket_id: "Rune_Condition_CastRepeatSkill".into(),
            display_name: "Cir".into(),
            kind: SocketKind::RunewordRitual,
        },
        SocketEntry {
            socket_id: "Rune_Effect_Barbarian_ChallengingShout".into(),
            display_name: "Lac".into(),
            kind: SocketKind::RunewordInvocation,
        },
    ];
    let sock_summary = summarize_sockets(&sockets);
    assert_eq!(sock_summary.gems, vec!["Grand Ruby x2"]);
    assert_eq!(sock_summary.runewords, vec!["Cir + Lac"]);
    assert!(sock_summary.other.is_empty());

    // Talisman set aggregator resolves catalog set bonuses from equipped charms.
    let catalog = load_embedded_catalog();
    let sample_set_id = catalog
        .item_sets
        .keys()
        .next()
        .expect("catalog has Talisman item sets")
        .clone();
    let profile = ProgressionProfile {
        id: "eg".into(),
        display_name: "Endgame · Starter".into(),
        phase: ProgressionPhase::Endgame {
            target_paragon: 200,
        },
        target_items: BTreeMap::from([
            (
                PaperDollSlotId::Talisman(TalismanSlotId::Charm1),
                TargetItem {
                    slot: PaperDollSlotId::Talisman(TalismanSlotId::Charm1),
                    display_name: "Charm A".into(),
                    talisman_set_id: Some(sample_set_id.clone()),
                    ..TargetItem::default()
                },
            ),
            (
                PaperDollSlotId::Talisman(TalismanSlotId::Charm2),
                TargetItem {
                    slot: PaperDollSlotId::Talisman(TalismanSlotId::Charm2),
                    display_name: "Charm B".into(),
                    talisman_set_id: Some(sample_set_id.clone()),
                    ..TargetItem::default()
                },
            ),
        ]),
        ..ProgressionProfile::default()
    };
    let sets = summarize_talisman_sets(&profile, catalog);
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].set_id, sample_set_id);
    assert_eq!(sets[0].equipped_count, 2);
    assert!(!sets[0].set_name.is_empty());
}

#[test]
fn tab4_loot_filter_bar_shows_bundled_presets_char_count_hint_hiding_0filter_spiritborn_and_custom_modal()
 {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));

    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::GearAndTrade,
        },
    )
    .expect("switch to Tab 4");

    // 1. Paladin at 1280x820: bundled Light/Medium/Strict, Copy Code / char count, and import hint visible.
    let wide = Vec2::new(1280.0, 820.0);
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let wide_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&wide_audit, wide, "Tab4/LootBar/Paladin1280");
    assert!(
        wide_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Maxroll Light")),
        "Paladin Loot Filter bar must show Maxroll Light"
    );
    assert!(
        wide_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Maxroll Medium")),
        "Paladin Loot Filter bar must show Maxroll Medium"
    );
    assert!(
        wide_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Maxroll Strict")),
        "Paladin Loot Filter bar must show Maxroll Strict"
    );
    assert!(
        wide_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Options > Gameplay > Open Loot Filter > Import")),
        "In-game import hint must be visible at 1280px"
    );
    assert!(
        wide_audit.texts.iter().any(|(t, _)| t.contains("chars")),
        "Loot Filter bar must show character count readout"
    );

    // 2. Paladin at 960x600: import hint hidden cleanly so strip never wraps or clips.
    let narrow = Vec2::new(960.0, 600.0);
    let _ = render_audited_frame(&ctx, &mut app, narrow, Vec::new());
    let narrow_audit = render_audited_frame(&ctx, &mut app, narrow, Vec::new());
    assert_tab4_invariants(&narrow_audit, narrow, "Tab4/LootBar/Paladin960");
    assert!(
        !narrow_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Options > Gameplay")),
        "In-game import hint must be hidden below 1120px"
    );

    // 3. 0-filter Spiritborn (`vl3qsg08`) renders clean empty state message.
    app.dispatch(
        &ctx,
        SessionCommand::SelectBuild {
            build_id: "starter_spiritborn_crushing_hand".into(),
        },
    )
    .expect("select spiritborn");
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let sb_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&sb_audit, wide, "Tab4/LootBar/Spiritborn0Filter");
    assert!(
        sb_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("No Maxroll filter bundled — use + Custom Filter")),
        "0-filter Spiritborn must display clean empty state message"
    );

    // 4. Saved custom filter displays on bar & CopyLootFilter emits CopyText.
    app.dispatch(
        &ctx,
        SessionCommand::AddCustomLootFilter {
            name: "My GA Filter".into(),
            code: "D4_CUSTOM_FILTER_PAYLOAD_12345".into(),
        },
    )
    .expect("add custom filter");
    let custom_id = app.session.persisted_state().custom_loot_filters[0]
        .id
        .clone();
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let custom_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&custom_audit, wide, "Tab4/LootBar/WithCustom");
    assert!(
        custom_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("My GA Filter")),
        "Saved custom filter must appear in the top Loot Filter bar"
    );

    app.dispatch(
        &ctx,
        SessionCommand::CopyLootFilter {
            preset_id: custom_id.clone(),
        },
    )
    .expect("copy custom filter");
    let copy_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert!(
        copy_audit.output_commands.iter().any(
            |c| matches!(c, OutputCommand::CopyText(s) if s == "D4_CUSTOM_FILTER_PAYLOAD_12345")
        ),
        "CopyLootFilter must emit CopyText with exact filter payload"
    );

    // 5. Custom Loot Filter Add/Edit/Delete modal renders cleanly within bounds.
    app.active_modal = Some(ActiveModal::CustomLootFilter {
        preset_id: Some(custom_id),
        name_input: "My GA Filter".into(),
        code_input: "D4_CUSTOM_FILTER_PAYLOAD_12345".into(),
        error: None,
    });
    let _ = render_audited_frame(&ctx, &mut app, narrow, Vec::new());
    let modal_audit = render_audited_frame(&ctx, &mut app, narrow, Vec::new());
    assert_tab4_invariants(&modal_audit, narrow, "Tab4/CustomFilterModal960");
    assert!(
        modal_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Edit Custom Loot Filter"))
    );
    app.active_modal = None;
}

fn build_barbarian_4w_7t_stress_pack() -> BuildPack {
    let catalog = load_embedded_catalog();
    let sample_set = catalog
        .item_sets
        .keys()
        .next()
        .cloned()
        .unwrap_or_else(|| "Talisman_Barb_01".into());
    let mut items = BTreeMap::new();
    let gear_entries = [
        (GearSlotId::Helm, "Heir of Perdition", ItemRarity::Mythic),
        (GearSlotId::Chest, "Runic Mail", ItemRarity::Legendary),
        (
            GearSlotId::Gloves,
            "Archon Gauntlets",
            ItemRarity::Legendary,
        ),
        (GearSlotId::Pants, "Tibault's Will", ItemRarity::Unique),
        (
            GearSlotId::Boots,
            "Sovereign Greaves",
            ItemRarity::Legendary,
        ),
        (
            GearSlotId::Amulet,
            "Holy Relic Talisman",
            ItemRarity::Legendary,
        ),
        (
            GearSlotId::Ring1,
            "Ring of Starless Skies",
            ItemRarity::Mythic,
        ),
        (GearSlotId::Ring2, "Band of Zeal", ItemRarity::Legendary),
        (
            GearSlotId::TwoHandBludgeoning,
            "The Grandfather",
            ItemRarity::Mythic,
        ),
        (
            GearSlotId::TwoHandSlashing,
            "Executioner Axe",
            ItemRarity::Legendary,
        ),
        (
            GearSlotId::DualWieldMain,
            "Ramaladni's Opus",
            ItemRarity::Unique,
        ),
        (
            GearSlotId::DualWieldOff,
            "Berserker Mace",
            ItemRarity::Legendary,
        ),
    ];
    for (slot, name, rarity) in gear_entries {
        items.insert(
            PaperDollSlotId::Gear(slot),
            TargetItem {
                slot: PaperDollSlotId::Gear(slot),
                item_id: format!("Item_{slot:?}"),
                display_name: name.into(),
                base_type: format!("{slot:?}"),
                rarity,
                item_power: 800,
                target_masterwork: 25,
                explicits: vec![TargetAffix {
                    display_text: "+380 All Stats".into(),
                    is_greater_affix: true,
                    ..TargetAffix::default()
                }],
                ..TargetItem::default()
            },
        );
    }
    for (idx, tid) in TalismanSlotId::ALL.into_iter().enumerate() {
        items.insert(
            PaperDollSlotId::Talisman(tid),
            TargetItem {
                slot: PaperDollSlotId::Talisman(tid),
                item_id: format!("Talisman_{idx}"),
                display_name: if idx == 0 {
                    "Horadric Seal of Fury".into()
                } else {
                    format!("Fury Charm {idx}")
                },
                base_type: if idx == 0 { "HoradricSeal" } else { "Charm" }.into(),
                rarity: if idx == 0 {
                    ItemRarity::Mythic
                } else {
                    ItemRarity::Unique
                },
                item_power: 800,
                talisman_set_id: if idx > 0 {
                    Some(sample_set.clone())
                } else {
                    None
                },
                ..TargetItem::default()
            },
        );
    }

    BuildPack {
        id: "test_barbarian_whirlwind".into(),
        name: "Whirlwind Barbarian Stress Test".into(),
        class: ClassId::Barbarian,
        season: 16,
        profiles: vec![ProgressionProfile {
            id: "eg_starter".into(),
            display_name: "Endgame · Starter (Lv 70)".into(),
            phase: ProgressionPhase::Endgame {
                target_paragon: 210,
            },
            target_items: items,
            ..ProgressionProfile::default()
        }],
        ..BuildPack::default()
    }
}

#[test]
fn tab4_paper_doll_and_talisman_tray_render_barbarian_4w_rogue_3w_paladin_2w_and_leveling_preview_gate()
 {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));

    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::GearAndTrade,
        },
    )
    .expect("switch to Tab 4");

    // 1. Paladin Leveling (Lv 1–15): 2 weapons, muted Talisman tray with Unlocks at Endgame (Lv 70) + Preview Endgame Gear.
    let wide = Vec2::new(1280.0, 820.0);
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let pal_lv = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&pal_lv, wide, "Tab4/Paladin/Leveling1280");
    assert!(
        pal_lv
            .texts
            .iter()
            .any(|(t, _)| t == "Paper Doll & Talisman Tray")
    );
    assert!(
        pal_lv
            .texts
            .iter()
            .any(|(t, _)| t == "CLASS ARSENAL (2 WEAPONS)")
    );
    assert!(
        pal_lv
            .texts
            .iter()
            .any(|(t, _)| t == "TALISMAN & CHARMS (7 SLOTS)")
    );
    assert!(
        pal_lv
            .texts
            .iter()
            .any(|(t, _)| t.contains("Unlocks at Endgame (Lv 70)"))
    );
    assert!(
        pal_lv
            .texts
            .iter()
            .any(|(t, _)| t.contains("Preview Endgame Gear"))
    );

    // Enable Read-Only Endgame Gear Preview -> displays Switch to Endgame · Starter CTA.
    app.dispatch(
        &ctx,
        SessionCommand::SetPreviewEndgameGear { enabled: true },
    )
    .expect("enable endgame gear preview");
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let pal_prev = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&pal_prev, wide, "Tab4/Paladin/PreviewEndgameGear");
    assert!(
        pal_prev
            .texts
            .iter()
            .any(|(t, _)| t.contains("Switch to Endgame · Starter")),
        "Preview Endgame Gear must display 'Switch to Endgame · Starter' CTA"
    );

    // 2. Rogue 3-weapon layout (`Ranged`, `DW Main`, `DW Off-Hand`).
    app.dispatch(
        &ctx,
        SessionCommand::SelectBuild {
            build_id: "starter_rogue_barrage".into(),
        },
    )
    .expect("select rogue");
    app.dispatch(
        &ctx,
        SessionCommand::SelectProfile {
            profile_id: "endgame_starter".into(),
        },
    )
    .expect("select rogue endgame starter");
    for size in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
        let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
        let rogue_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
        assert_tab4_invariants(&rogue_audit, size, "Tab4/Rogue3W");
        assert!(
            rogue_audit
                .texts
                .iter()
                .any(|(t, _)| t == "CLASS ARSENAL (3 WEAPONS)")
        );
        assert!(rogue_audit.texts.iter().any(|(t, _)| t == "Ranged"));
        assert!(rogue_audit.texts.iter().any(|(t, _)| t == "DW Main"));
        assert!(rogue_audit.texts.iter().any(|(t, _)| t.contains("DW Off")));
    }

    // 3. Barbarian 4-weapon + 7-slot Talisman tray with Command Rail BOTH expanded AND collapsed at 1280x820 and 960x600!
    app.dispatch(
        &ctx,
        SessionCommand::ImportBuildPack {
            pack: build_barbarian_4w_7t_stress_pack(),
        },
    )
    .expect("import barbarian stress pack");
    for collapsed in [false, true] {
        if app.session.persisted_state().rail_collapsed != collapsed {
            app.dispatch(&ctx, SessionCommand::ToggleCommandRail)
                .expect("toggle rail");
        }
        for size in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
            let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
            let barb_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
            let rail_lbl = if collapsed { "Collapsed" } else { "Expanded" };
            assert_tab4_invariants(&barb_audit, size, &format!("Tab4/Barbarian4W7T/{rail_lbl}"));
            assert!(
                barb_audit
                    .texts
                    .iter()
                    .any(|(t, _)| t == "CLASS ARSENAL (4 WEAPONS)")
            );
            assert!(
                barb_audit
                    .texts
                    .iter()
                    .any(|(t, _)| t.contains("2H Bludgeon"))
            );
            assert!(
                barb_audit
                    .texts
                    .iter()
                    .any(|(t, _)| t.contains("2H Slashing"))
            );
            assert!(barb_audit.texts.iter().any(|(t, _)| t == "DW Main"));
            assert!(barb_audit.texts.iter().any(|(t, _)| t == "DW Off-Hand"));
            // At 1280x820, Talisman Seal + C1..C6 are painted above the fold.
            if size.y >= 800.0 {
                for lbl in ["Seal", "C1", "C2", "C3", "C4", "C5", "C6"] {
                    assert!(
                        barb_audit.texts.iter().any(|(t, _)| t == lbl),
                        "Barbarian 4W+7T at 1280x820 ({rail_lbl}) missing Talisman slot '{lbl}'"
                    );
                }
            }
        }
    }
    if app.session.persisted_state().rail_collapsed {
        app.dispatch(&ctx, SessionCommand::ToggleCommandRail)
            .expect("restore expanded rail");
    }

    // 4. Leveling-only build (`preview_endgame_profile() == None`) hides Preview Endgame Gear toggle.
    let leveling_only = BuildPack {
        id: "test_tab4_leveling_only".into(),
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
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let lo_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&lo_audit, wide, "Tab4/LevelingOnlyNoPreview");
    assert!(
        !lo_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Preview Endgame Gear")),
        "Preview Endgame Gear button must be hidden when preview_endgame_profile() is None"
    );
}

fn click_text_center(
    ctx: &egui::Context,
    app: &mut CompanionApp,
    size: Vec2,
    audit: &Tab4FrameAudit,
    needle: &str,
) -> Tab4FrameAudit {
    let rect = audit
        .texts
        .iter()
        .find(|(t, _)| t == needle || t.contains(needle))
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("expected clickable text matching '{needle}' on screen"));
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
fn tab4_stacked_slot_inspector_leveling_endgame_sockets_trade_checklist_preview_lock_and_tab1_jump()
{
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
    let wide = Vec2::new(1280.0, 820.0);

    // 1. Tab 1 Endgame Priority Gear Jump-List click lands smoothly on exact slot in Tab 4!
    app.dispatch(
        &ctx,
        SessionCommand::SelectProfile {
            profile_id: "endgame_endgame".into(),
        },
    )
    .expect("select Paladin Endgame · Endgame");
    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::BuildGuide,
        },
    )
    .expect("switch to Tab 1");
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let tab1_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let _ = click_text_center(&ctx, &mut app, wide, &tab1_audit, "Crown of Lucion");
    assert_eq!(app.session.active_tab(), AppTab::GearAndTrade);
    assert_eq!(
        app.session.selected_slot(),
        PaperDollSlotId::Gear(GearSlotId::Helm)
    );

    // 2. Endgame Paladin Slot Inspector: verify all 3 stacked sections in top-to-bottom order
    //    (Target Item -> diablo.trade Deep-Link CTA + Copy Chips -> Interactive SlotChecklist).
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let helm_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&helm_audit, wide, "Tab4/Inspector/PaladinEndgameHelm");

    let item_y = helm_audit
        .texts
        .iter()
        .find(|(t, _)| t == "Crown of Lucion")
        .map(|(_, r)| r.top())
        .expect("Target Item title missing");
    let trade_y = helm_audit
        .texts
        .iter()
        .find(|(t, _)| t == "Open on diablo.trade")
        .map(|(_, r)| r.top())
        .expect("Open on diablo.trade CTA missing");
    let checklist_y = helm_audit
        .texts
        .iter()
        .find(|(t, _)| t == "INTERACTIVE SLOT CHECKLIST")
        .map(|(_, r)| r.top())
        .expect("INTERACTIVE SLOT CHECKLIST section missing");
    assert!(
        item_y < trade_y && trade_y < checklist_y,
        "Slot Inspector must render locked top-to-bottom order: Target Item ({item_y}) < Trade CTA ({trade_y}) < Checklist ({checklist_y})"
    );

    // Verify Mythic badge, Greater Affix `*`, Gem socket, Copy URL, and Copy Chips on Crown of Lucion.
    assert!(helm_audit.texts.iter().any(|(t, _)| t.contains("MYTHIC")));
    assert!(helm_audit.texts.iter().any(|(t, _)| t.starts_with('*')));
    assert!(
        helm_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Gem: Grand Ruby"))
    );
    assert!(helm_audit.texts.iter().any(|(t, _)| t == "Copy URL"));
    assert!(
        helm_audit
            .texts
            .iter()
            .any(|(t, _)| t == "1-CLICK AFFIX COPY CHIPS")
    );

    // Click `Open on diablo.trade` -> emits OutputCommand::OpenUrl targeting diablo.trade (zero HTTP).
    let open_res = click_text_center(&ctx, &mut app, wide, &helm_audit, "Open on diablo.trade");
    assert!(
        open_res.output_commands.iter().any(
            |c| matches!(c, OutputCommand::OpenUrl(u) if u.url.starts_with("https://diablo.trade/"))
        ),
        "Clicking Open on diablo.trade must emit OpenUrl to diablo.trade"
    );

    // Click `Found` checkbox in Interactive SlotChecklist -> updates endgame_checklists via CompanionSession::apply!
    let _ = click_text_center(&ctx, &mut app, wide, &helm_audit, "Found");
    assert!(
        app.session
            .active_progress()
            .endgame_checklists
            .get(&PaperDollSlotId::Gear(GearSlotId::Helm))
            .is_some_and(|c| c.found),
        "Clicking Found toggle in Endgame must persist into endgame_checklists"
    );

    // Inspect Chest (`Cir + Lac` Runeword Ritual + Invocation) & Ring 1 (Horadric affix).
    app.dispatch(
        &ctx,
        SessionCommand::SelectSlot {
            slot: PaperDollSlotId::Gear(GearSlotId::Chest),
        },
    )
    .expect("select chest");
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let chest_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&chest_audit, wide, "Tab4/Inspector/RunewordChest");
    assert!(
        chest_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Runeword: Cir + Lac")),
        "Chest inspector must distinguish Runeword Ritual + Invocation sockets"
    );

    app.dispatch(
        &ctx,
        SessionCommand::SelectSlot {
            slot: PaperDollSlotId::Gear(GearSlotId::Ring1),
        },
    )
    .expect("select ring1");
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let ring_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&ring_audit, wide, "Tab4/Inspector/HoradricRing1");
    assert!(
        ring_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Horadric:")),
        "Ring 1 inspector must render Horadric affix in Endgame phase"
    );

    // 3. Leveling phase (Lv 1–15, preview off): emphasizes Item Power ~500, Codex Aspect Priorities,
    //    and marks Masterworking (0/25), Mythic Uniques, and Horadric affixes Unlocks at Endgame (Lv 70).
    app.dispatch(
        &ctx,
        SessionCommand::SelectProfile {
            profile_id: "lv_1_15".into(),
        },
    )
    .expect("select Paladin Lv 1–15");
    app.dispatch(
        &ctx,
        SessionCommand::SelectSlot {
            slot: PaperDollSlotId::Gear(GearSlotId::MainHand),
        },
    )
    .expect("select Main Hand");
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let lv_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&lv_audit, wide, "Tab4/Inspector/PaladinLeveling");
    assert!(
        lv_audit.texts.iter().any(|(t, _)| t.contains("500")),
        "Leveling Slot Inspector must emphasize Item Power ~500"
    );
    assert!(
        lv_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("CODEX ASPECT")),
        "Leveling Slot Inspector must highlight Codex Aspect Priorities"
    );
    assert!(
        lv_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Unlocks at Endgame (Lv 70)")),
        "Leveling Slot Inspector must mark Masterworking, Mythics, and Horadric affixes Unlocks at Endgame (Lv 70)"
    );

    // Toggle Found during Leveling -> updates leveling_checklists separately from endgame_checklists!
    let _ = click_text_center(&ctx, &mut app, wide, &lv_audit, "Found");
    assert!(
        app.session
            .active_progress()
            .leveling_checklists
            .get(&PaperDollSlotId::Gear(GearSlotId::MainHand))
            .is_some_and(|c| c.found),
        "Clicking Found during Leveling must persist into leveling_checklists"
    );

    // 4. Read-Only Endgame Gear Preview blocks mutations!
    app.dispatch(
        &ctx,
        SessionCommand::SetPreviewEndgameGear { enabled: true },
    )
    .expect("enable read-only preview");
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let prev_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&prev_audit, wide, "Tab4/Inspector/ReadOnlyPreview");
    assert!(
        prev_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Read-Only")),
        "Preview inspector must indicate Read-Only mode"
    );
    // Attempting a checklist mutation while previewing must return ReadOnlyPreviewActive.
    let blocked = app.session.apply(SessionCommand::SetChecklistFlag {
        slot: PaperDollSlotId::Gear(GearSlotId::MainHand),
        flag: ChecklistFlag::Tempered,
        value: true,
    });
    assert_eq!(blocked, Err(SessionError::ReadOnlyPreviewActive));

    // Clicking disabled `Tempered` button in preview UI must NOT mutate checklists either.
    let _ = click_text_center(&ctx, &mut app, wide, &prev_audit, "Tempered");
    assert!(
        !app.session
            .active_progress()
            .endgame_checklists
            .get(&PaperDollSlotId::Gear(GearSlotId::MainHand))
            .is_some_and(|c| c.tempered),
        "UI checklist controls must be disabled during Read-Only Endgame Gear preview"
    );

    // 5. Full sweep across all 4 Season 16 Starters (Leveling + Endgame) at 1280x820 and 960x600!
    for &starter_id in STARTER_BUILD_IDS {
        app.dispatch(
            &ctx,
            SessionCommand::SelectBuild {
                build_id: starter_id.into(),
            },
        )
        .expect("select starter");
        let lv_id = app
            .session
            .active_build()
            .profiles
            .iter()
            .find(|p| p.phase.is_leveling())
            .expect("has leveling")
            .id
            .clone();
        let eg_id = app
            .session
            .active_build()
            .profiles
            .iter()
            .find(|p| !p.phase.is_leveling())
            .expect("has endgame")
            .id
            .clone();

        for profile_id in [lv_id, eg_id] {
            app.dispatch(
                &ctx,
                SessionCommand::SelectProfile {
                    profile_id: profile_id.clone(),
                },
            )
            .expect("select profile");
            for vp in [Vec2::new(1280.0, 820.0), Vec2::new(960.0, 600.0)] {
                let _ = render_audited_frame(&ctx, &mut app, vp, Vec::new());
                let audit = render_audited_frame(&ctx, &mut app, vp, Vec::new());
                assert_tab4_invariants(
                    &audit,
                    vp,
                    &format!("Tab4/Sweep/{starter_id}/{profile_id}"),
                );
            }
        }
    }
}

#[test]
fn tab4_endgame_starter_paladin_copy_url_copy_chip_masterwork_stepper_talisman_click_and_achromatic_tokens()
 {
    for &(name, color) in NEUTRAL_SURFACE_TOKENS {
        assert!(
            is_achromatic(color),
            "neutral surface token {name} ({color:?}) must satisfy R == G == B"
        );
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
    let wide = Vec2::new(1280.0, 820.0);

    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::GearAndTrade,
        },
    )
    .expect("tab 4");
    app.dispatch(
        &ctx,
        SessionCommand::SelectProfile {
            profile_id: "endgame_starter".into(),
        },
    )
    .expect("select Endgame · Starter Paladin");
    app.dispatch(
        &ctx,
        SessionCommand::SelectSlot {
            slot: PaperDollSlotId::Gear(GearSlotId::Helm),
        },
    )
    .expect("select Helm");

    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&audit, wide, "Tab4/Paladin/EndgameStarter");

    // Clicking `Copy URL` emits CopyText with https://diablo.trade/...
    let copy_url_res = click_text_center(&ctx, &mut app, wide, &audit, "Copy URL");
    assert!(
        copy_url_res.output_commands.iter().any(
            |c| matches!(c, OutputCommand::CopyText(s) if s.starts_with("https://diablo.trade/"))
        ),
        "Clicking Copy URL must emit CopyText targeting diablo.trade"
    );

    // Clicking Masterwork `+` inside Interactive SlotChecklist increments masterwork_rank to 1.
    let mw_plus_rect = audit
        .texts
        .iter()
        .find(|(t, r)| t == "+" && r.left() > wide.x * 0.5)
        .map(|(_, r)| *r)
        .expect("Masterwork + button missing in right-hand Slot Inspector");
    let pos = mw_plus_rect.center();
    let _ = render_audited_frame(
        &ctx,
        &mut app,
        wide,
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
    let _ = render_audited_frame(
        &ctx,
        &mut app,
        wide,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert_eq!(
        app.session
            .active_progress()
            .endgame_checklists
            .get(&PaperDollSlotId::Gear(GearSlotId::Helm))
            .map(|c| c.masterwork_rank),
        Some(1),
        "Clicking Masterwork + in Endgame must increment masterwork_rank via CompanionSession::apply"
    );

    // Clicking `Seal` in the inline 7-slot Talisman tray selects HoradricSeal in the inspector.
    let _ = click_text_center(&ctx, &mut app, wide, &audit, "Seal");
    assert_eq!(
        app.session.selected_slot(),
        PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal)
    );
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let seal_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(
        &seal_audit,
        wide,
        "Tab4/Paladin/EndgameStarter/HoradricSeal",
    );
    assert!(
        seal_audit
            .texts
            .iter()
            .any(|(t, _)| t.contains("Horadric Seal")),
        "Selecting Seal in Talisman tray must inspect Horadric Seal"
    );

    // Switching back to Leveling phase disables Masterwork `+` so clicking it does NOT mutate leveling_checklists.
    app.dispatch(
        &ctx,
        SessionCommand::SelectProfile {
            profile_id: "lv_1_15".into(),
        },
    )
    .expect("select lv_1_15");
    app.dispatch(
        &ctx,
        SessionCommand::SelectSlot {
            slot: PaperDollSlotId::Gear(GearSlotId::Helm),
        },
    )
    .expect("select Helm");
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    let lv_audit = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&lv_audit, wide, "Tab4/Paladin/Lv1-15/MWDisabled");
    let lv_plus_rect = lv_audit
        .texts
        .iter()
        .find(|(t, r)| t == "+" && r.left() > wide.x * 0.5)
        .map(|(_, r)| *r)
        .expect("Disabled Masterwork + button present in Leveling Slot Inspector");
    let lpos = lv_plus_rect.center();
    let _ = render_audited_frame(
        &ctx,
        &mut app,
        wide,
        vec![
            Event::PointerMoved(lpos),
            Event::PointerButton {
                pos: lpos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let _ = render_audited_frame(
        &ctx,
        &mut app,
        wide,
        vec![
            Event::PointerMoved(lpos),
            Event::PointerButton {
                pos: lpos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert_eq!(
        app.session
            .active_progress()
            .leveling_checklists
            .get(&PaperDollSlotId::Gear(GearSlotId::Helm))
            .map(|c| c.masterwork_rank)
            .unwrap_or(0),
        0,
        "Masterwork stepper must stay locked at 0 during Leveling phase"
    );
}

#[test]
fn s1_2_tab4_panel_headers_do_not_overlap_right_pills_at_960x600() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::GearAndTrade,
        },
    )
    .expect("switch to Tab 4");

    let size = Vec2::new(960.0, 600.0);
    let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
    assert_tab4_invariants(&audit, size, "S1-2/Tab4/960x600");

    // 1. Paper Doll header title vs `Lv 1–15 · iPwr ~500` badge.
    let (pill_txt, pill_rect) = audit
        .texts
        .iter()
        .find(|(t, _)| t.contains("iPwr ~500"))
        .expect("Tab 4 Paper Doll status pill must render at 960x600");
    let (hdr_txt, hdr_rect) = audit
        .texts
        .iter()
        .find(|(t, r)| {
            t.contains("Paper Doll")
                && (r.center().y - pill_rect.center().y).abs() < 12.0
                && r.left() < pill_rect.left()
        })
        .expect("Tab 4 Paper Doll header title must render on same row as status pill");
    assert!(
        hdr_rect.right() + 8.0 <= pill_rect.left(),
        "S1-2 Tab 4 Paper Doll header '{hdr_txt}' ({hdr_rect:?}) overlaps pill '{pill_txt}' ({pill_rect:?})"
    );

    // 2. Slot Inspector header title vs `Leveling Target` badge.
    let (insp_pill_txt, insp_pill_rect) = audit
        .texts
        .iter()
        .find(|(t, _)| t == "Leveling Target")
        .expect("Tab 4 Slot Inspector status pill must render at 960x600");
    let (insp_hdr_txt, insp_hdr_rect) = audit
        .texts
        .iter()
        .find(|(t, r)| {
            t.contains("Slot Inspector")
                && (r.center().y - insp_pill_rect.center().y).abs() < 12.0
                && r.left() < insp_pill_rect.left()
        })
        .expect("Tab 4 Slot Inspector header title must render on same row as badge");
    assert!(
        insp_hdr_rect.right() + 8.0 <= insp_pill_rect.left(),
        "S1-2 Tab 4 Slot Inspector header '{insp_hdr_txt}' ({insp_hdr_rect:?}) overlaps pill '{insp_pill_txt}' ({insp_pill_rect:?})"
    );

    // 3. Endgame mode at 960x600 (wider pill: `Endgame · Starter... · 2W + 7T`).
    app.dispatch(
        &ctx,
        SessionCommand::SelectProfile {
            profile_id: "endgame_starter".into(),
        },
    )
    .expect("select endgame_starter");
    let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let eg_audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
    assert_tab4_invariants(&eg_audit, size, "S1-2/Tab4/Endgame/960x600");
    let (eg_pill_txt, eg_pill_rect) = eg_audit
        .texts
        .iter()
        .find(|(t, _)| t.contains("2W + 7T"))
        .expect("Tab 4 Endgame Paper Doll status pill must render at 960x600");
    let (eg_hdr_txt, eg_hdr_rect) = eg_audit
        .texts
        .iter()
        .find(|(t, r)| {
            t.contains("Paper Doll")
                && (r.center().y - eg_pill_rect.center().y).abs() < 12.0
                && r.left() < eg_pill_rect.left()
        })
        .expect("Tab 4 Endgame Paper Doll header title must render on same row as pill");
    assert!(
        eg_hdr_rect.right() + 8.0 <= eg_pill_rect.left(),
        "S1-2 Tab 4 Endgame Paper Doll header '{eg_hdr_txt}' ({eg_hdr_rect:?}) overlaps pill '{eg_pill_txt}' ({eg_pill_rect:?})"
    );
}

#[test]
fn s1_3_tempering_never_double_pluses_and_copy_chips_have_no_placeholder_x() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::GearAndTrade,
        },
    )
    .expect("switch to Tab 4");
    app.dispatch(
        &ctx,
        SessionCommand::SelectSlot {
            slot: PaperDollSlotId::Gear(GearSlotId::Helm),
        },
    )
    .expect("select Helm");

    let size = Vec2::new(1280.0, 820.0);
    let _ = render_audited_frame(&ctx, &mut app, size, Vec::new());
    let audit = render_audited_frame(&ctx, &mut app, size, Vec::new());
    assert_tab4_invariants(&audit, size, "S1-3/Tab4/Paladin/Helm");

    // 1. No double-plus `+ +` on tempered affixes (e.g. `+ +1500 Maximum Life`).
    for (txt, _) in &audit.texts {
        assert!(
            !txt.starts_with("+ +") && !txt.contains("+ +"),
            "S1-3: detected double-plus tempering prefix in rendered text: {txt:?}"
        );
        assert!(
            !txt.starts_with("X ") && !txt.contains("{value"),
            "S1-3: detected unresolved placeholder artifact in rendered text: {txt:?}"
        );
    }

    // 2. Verify every bundled starter's built trade copy chips have zero `X ` or `{value` artifacts.
    let trade_settings = app.session.persisted_state().trade_settings.clone();
    for &starter_id in STARTER_BUILD_IDS {
        app.dispatch(
            &ctx,
            SessionCommand::SelectBuild {
                build_id: starter_id.into(),
            },
        )
        .expect("select starter");
        let build = app.session.active_build().clone();
        for prof in &build.profiles {
            for item in prof.target_items.values() {
                let built =
                    nem_diablo4_core::build_trade_deep_link(item, build.class, &trade_settings);
                for chip in &built.copy_chips {
                    assert!(
                        !chip.starts_with("X ") && !chip.contains("{value"),
                        "S1-3: starter '{starter_id}' profile '{}' emitted broken copy chip: {chip:?}",
                        prof.id
                    );
                }
            }
        }
    }
}

#[test]
fn g3_slot_notes_do_not_write_disk_per_keystroke_and_persist_on_save_or_slot_switch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = egui::Context::default();
    let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
    app.dispatch(
        &ctx,
        SessionCommand::SetActiveTab {
            tab: AppTab::GearAndTrade,
        },
    )
    .expect("switch to Tab 4");
    app.dispatch(
        &ctx,
        SessionCommand::SelectSlot {
            slot: PaperDollSlotId::Gear(GearSlotId::Helm),
        },
    )
    .expect("select Helm");

    let wide = Vec2::new(1280.0, 820.0);
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

    let state_path = dir.path().join("state.json");
    let state_before = std::fs::read(&state_path).ok();

    // Simulate typing into the note draft without blurring or clicking Save Note:
    // disk must NOT be rewritten synchronously on each keystroke (`G3`).
    app.gear_trade_ui.note_draft_text = "Farm Duriel for GA Helm".into();
    app.gear_trade_ui.note_dirty = true;
    let audit_dirty = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_tab4_invariants(&audit_dirty, wide, "G3/DirtyNoteDraft");
    assert_eq!(
        std::fs::read(&state_path).ok(),
        state_before,
        "G3: unsaved note edits must NOT trigger a synchronous disk write while typing"
    );

    // Switching to another slot flushes the pending dirty note automatically!
    app.dispatch(
        &ctx,
        SessionCommand::SelectSlot {
            slot: PaperDollSlotId::Gear(GearSlotId::Chest),
        },
    )
    .expect("select Chest");
    let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
    assert_eq!(
        app.session
            .active_progress()
            .leveling_checklists
            .get(&PaperDollSlotId::Gear(GearSlotId::Helm))
            .map(|c| c.notes.as_str()),
        Some("Farm Duriel for GA Helm"),
        "G3: switching slot must flush pending dirty note cleanly"
    );
}

#[test]
fn ps1_slot_notes_persist_across_phase_build_tab_minibar_close_and_update_without_cross_contamination()
 {
    use eframe::App as _;
    use nem_diablo4_core::{LoadOutcome, StateStore};
    use nem_diablo4_window::window_mode::WindowMode;

    let wide = Vec2::new(1280.0, 820.0);
    let helm = PaperDollSlotId::Gear(GearSlotId::Helm);
    let chest = PaperDollSlotId::Gear(GearSlotId::Chest);
    let gloves = PaperDollSlotId::Gear(GearSlotId::Gloves);
    let pants = PaperDollSlotId::Gear(GearSlotId::Pants);
    let boots = PaperDollSlotId::Gear(GearSlotId::Boots);

    let reload_note = |dir: &std::path::Path,
                       build_id: &str,
                       is_leveling: bool,
                       slot: PaperDollSlotId|
     -> Option<String> {
        let store = StateStore::new(dir.to_path_buf());
        match store.load().expect("reload StateStore") {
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

    // 1. Typing a slot note then clicking Endgame phase in Command Rail (`Leveling` -> `Endgame`)
    //    must persist the note on the original `Leveling` checklist & never pollute `Endgame`.
    {
        let dir = tempfile::tempdir().expect("tempdir");
        let ctx = egui::Context::default();
        let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
        let paladin_id = app.session.active_build().id.clone();

        app.dispatch(
            &ctx,
            SessionCommand::SetActiveTab {
                tab: AppTab::GearAndTrade,
            },
        )
        .expect("tab 4");
        app.dispatch(&ctx, SessionCommand::SelectSlot { slot: helm })
            .expect("select helm");
        app.rail_leveling_open = false;
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        let state_before = std::fs::read(dir.path().join("state.json")).ok();
        app.gear_trade_ui.note_draft_text = "Leveling Helm note before Rail click".into();
        app.gear_trade_ui.note_dirty = true;
        let audit_before = render_audited_frame(&ctx, &mut app, wide, Vec::new());
        // G3 preserved: typing without transition does not rewrite state.json.
        assert_eq!(
            std::fs::read(dir.path().join("state.json")).ok(),
            state_before,
            "G3: dirty draft must not write disk per keystroke"
        );

        // Click the first Endgame milestone row directly in the left Command Rail!
        let endgame_row_rect = audit_before
            .texts
            .iter()
            .find(|(t, r)| t.starts_with("Endgame ·") && r.left() < 240.0)
            .map(|(_, r)| *r)
            .expect("expected visible Endgame profile row in Command Rail");
        let pos = endgame_row_rect.center();
        let _ = render_audited_frame(
            &ctx,
            &mut app,
            wide,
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
        let _ = render_audited_frame(
            &ctx,
            &mut app,
            wide,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());
        assert!(
            !app.session.active_profile().phase.is_leveling(),
            "Command Rail click must switch to Endgame phase"
        );
        assert_eq!(
            reload_note(dir.path(), &paladin_id, true, helm).as_deref(),
            Some("Leveling Helm note before Rail click"),
            "PS1: Leveling note must persist to disk on original Leveling checklist"
        );
        assert_ne!(
            reload_note(dir.path(), &paladin_id, false, helm).as_deref(),
            Some("Leveling Helm note before Rail click"),
            "PS1: Leveling note must NOT leak into Endgame checklist"
        );
    }

    // 2. Typing a slot note then switching active build (`Paladin` -> `Warlock`)
    //    must persist on original build (`Paladin`) & never pollute `Warlock`.
    {
        let dir = tempfile::tempdir().expect("tempdir");
        let ctx = egui::Context::default();
        let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
        let paladin_id = app.session.active_build().id.clone();

        app.dispatch(
            &ctx,
            SessionCommand::SetActiveTab {
                tab: AppTab::GearAndTrade,
            },
        )
        .expect("tab 4");
        app.dispatch(&ctx, SessionCommand::SelectSlot { slot: chest })
            .expect("select chest");
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        app.gear_trade_ui.note_draft_text = "Paladin Chest note before build switch".into();
        app.gear_trade_ui.note_dirty = true;
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        app.dispatch(
            &ctx,
            SessionCommand::SelectBuild {
                build_id: "starter_warlock_apocalypse".into(),
            },
        )
        .expect("switch to warlock");
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        assert_eq!(
            reload_note(dir.path(), &paladin_id, true, chest).as_deref(),
            Some("Paladin Chest note before build switch"),
            "PS1: note must persist on original Paladin build after build switch"
        );
        assert_ne!(
            reload_note(dir.path(), "starter_warlock_apocalypse", true, chest).as_deref(),
            Some("Paladin Chest note before build switch"),
            "PS1: note must NOT leak into newly selected Warlock build"
        );
    }

    // 3. Typing a slot note then switching away from Tab 4 (Tab 4 -> Tab 1) AND switching phase
    //    must persist on the original build/phase/slot.
    {
        let dir = tempfile::tempdir().expect("tempdir");
        let ctx = egui::Context::default();
        let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
        let paladin_id = app.session.active_build().id.clone();

        app.dispatch(
            &ctx,
            SessionCommand::SetActiveTab {
                tab: AppTab::GearAndTrade,
            },
        )
        .expect("tab 4");
        app.dispatch(&ctx, SessionCommand::SelectSlot { slot: gloves })
            .expect("select gloves");
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        app.gear_trade_ui.note_draft_text = "Gloves note before Tab 1 + phase switch".into();
        app.gear_trade_ui.note_dirty = true;
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        app.dispatch(
            &ctx,
            SessionCommand::SetActiveTab {
                tab: AppTab::BuildGuide,
            },
        )
        .expect("leave Tab 4 for Tab 1");
        app.dispatch(
            &ctx,
            SessionCommand::SelectProfile {
                profile_id: "endgame_starter".into(),
            },
        )
        .expect("switch to Endgame on Tab 1");
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        assert_eq!(
            reload_note(dir.path(), &paladin_id, true, gloves).as_deref(),
            Some("Gloves note before Tab 1 + phase switch"),
            "PS1: leaving Tab 4 then switching phase must persist note on original Leveling slot"
        );
        assert_ne!(
            reload_note(dir.path(), &paladin_id, false, gloves).as_deref(),
            Some("Gloves note before Tab 1 + phase switch"),
            "PS1: note must NOT leak into Endgame gloves"
        );
    }

    // 4. Typing a slot note then switching to Mini-Bar must persist to disk.
    {
        let dir = tempfile::tempdir().expect("tempdir");
        let ctx = egui::Context::default();
        let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
        let paladin_id = app.session.active_build().id.clone();

        app.dispatch(
            &ctx,
            SessionCommand::SetActiveTab {
                tab: AppTab::GearAndTrade,
            },
        )
        .expect("tab 4");
        app.dispatch(&ctx, SessionCommand::SelectSlot { slot: pants })
            .expect("select pants");
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        app.gear_trade_ui.note_draft_text = "Pants note before Mini-Bar".into();
        app.gear_trade_ui.note_dirty = true;
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        app.set_window_mode(&ctx, WindowMode::MiniBar);
        assert_eq!(
            reload_note(dir.path(), &paladin_id, true, pants).as_deref(),
            Some("Pants note before Mini-Bar"),
            "PS1: switching to Mini-Bar must flush and persist dirty note to disk"
        );
    }

    // 5. Typing a slot note then triggering window close (`on_exit` AND `close_requested`)
    //    must persist to disk.
    {
        let dir = tempfile::tempdir().expect("tempdir");
        let ctx = egui::Context::default();
        let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
        let paladin_id = app.session.active_build().id.clone();

        app.dispatch(
            &ctx,
            SessionCommand::SetActiveTab {
                tab: AppTab::GearAndTrade,
            },
        )
        .expect("tab 4");
        app.dispatch(&ctx, SessionCommand::SelectSlot { slot: boots })
            .expect("select boots");
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        app.gear_trade_ui.note_draft_text = "Boots note before on_exit".into();
        app.gear_trade_ui.note_dirty = true;
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        app.on_exit(None);
        assert_eq!(
            reload_note(dir.path(), &paladin_id, true, boots).as_deref(),
            Some("Boots note before on_exit"),
            "PS1: eframe::App::on_exit must flush and persist dirty note to disk"
        );

        // Also test viewport close_requested() path in render_ui.
        app.gear_trade_ui.note_draft_text = "Boots note before close_requested".into();
        app.gear_trade_ui.note_dirty = true;
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, wide)),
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
        assert_eq!(
            reload_note(dir.path(), &paladin_id, true, boots).as_deref(),
            Some("Boots note before close_requested"),
            "PS1: viewport close_requested() must flush and persist dirty note to disk"
        );
    }

    // 6. Typing a slot note then invoking the pre-self-update install flush hook
    //    must persist to disk.
    {
        let dir = tempfile::tempdir().expect("tempdir");
        let ctx = egui::Context::default();
        let mut app = CompanionApp::new(&ctx, AppPaths::with_data_dir(dir.path().to_path_buf()));
        let paladin_id = app.session.active_build().id.clone();

        app.dispatch(
            &ctx,
            SessionCommand::SetActiveTab {
                tab: AppTab::GearAndTrade,
            },
        )
        .expect("tab 4");
        app.dispatch(&ctx, SessionCommand::SelectSlot { slot: helm })
            .expect("select helm");
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        app.gear_trade_ui.note_draft_text = "Helm note before self-update install".into();
        app.gear_trade_ui.note_dirty = true;
        let _ = render_audited_frame(&ctx, &mut app, wide, Vec::new());

        app.prepare_state_for_self_update_install()
            .expect("pre-update flush succeeds");
        assert_eq!(
            reload_note(dir.path(), &paladin_id, true, helm).as_deref(),
            Some("Helm note before self-update install"),
            "PS1: pre-self-update install flush hook must persist dirty note to disk"
        );
    }
}
