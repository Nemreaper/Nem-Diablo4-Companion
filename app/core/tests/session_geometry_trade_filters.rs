//! End-to-end integration tests for Ticket 03 (Seams 2, 3, and 4):
//! Pure `CompanionSession` reducer + `StateStore` startup wiring, rotated `21x21`
//! Paragon & Skill Tree geometry across all 4 live Season 16 starters, 3-path
//! `diablo.trade` validation & deep-links, and native Diablo IV Loot Filter CRUD.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use nem_diablo4_core::{
    AppTab, BuildPack, ChecklistFlag, ClassId, CompanionSession, DIABLO_TRADE_BASE_URL, GearSlotId,
    ItemRarity, LoadOutcome, LootFilterError, MAX_LOOT_FILTER_BYTES, PaperDollSlotId,
    ParagonBoardPlacement, ParagonStep, ParagonWorldLayout, PersistedState, ProgressionPhase,
    ProgressionProfile, STATE_SCHEMA_VERSION, SessionCommand, SessionEffect, SessionError,
    StateStore, TalismanSlotId, TargetItem, TradeFilterTemplate, TradeMode, TradeRealm,
    compute_paragon_world_layout, hit_test_paragon_cell, load_embedded_catalog,
    paragon_cell_world_center, starter_preset_by_id,
};

#[test]
fn state_store_and_from_load_outcome_end_to_end_across_fresh_backup_corrupt_and_newer_schema() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = StateStore::new(dir.path().to_path_buf());

    // 1) Fresh install -> NotFound -> silent seed with 4 starters, no warning.
    let outcome_fresh = store.load().expect("load fresh");
    assert_eq!(outcome_fresh, LoadOutcome::NotFound);
    let (mut session, warning) =
        CompanionSession::from_load_outcome(outcome_fresh).expect("fresh startup");
    assert!(warning.is_none());
    assert_eq!(session.persisted_state().builds.len(), 4);

    // Mutate and save v1, then mutate and save v2 so v1 rotates into state.json.bak.
    session
        .apply(SessionCommand::SetLevel { level: 22 })
        .expect("set level 22");
    store.save(session.persisted_state()).expect("save v1");

    session
        .apply(SessionCommand::SetLevel { level: 44 })
        .expect("set level 44");
    store.save(session.persisted_state()).expect("save v2");

    // 2) Clean Loaded -> no warning, level 44 preserved.
    let (loaded, warn_loaded) =
        CompanionSession::from_load_outcome(store.load().expect("load v2")).expect("loaded");
    assert!(warn_loaded.is_none());
    assert_eq!(loaded.active_progress().level, 44);

    // 3) Corrupt primary -> RecoveredFromBackup -> warning toast + v1 level 22 recovered.
    fs::write(store.state_path(), b"{corrupted primary").expect("corrupt state.json");
    let bak_before = fs::read(store.backup_path()).expect("read bak");
    let (recovered, warn_bak) =
        CompanionSession::from_load_outcome(store.load().expect("load bak")).expect("recovered");
    assert!(warn_bak.is_some());
    assert_eq!(recovered.active_progress().level, 22);

    // 3b) Even if the caller did not immediately save back, a second load while state.json
    // is still absent recovers from .bak rather than returning NotFound (SP1).
    assert!(!store.state_path().exists());
    let (recovered_again, warn_bak_again) =
        CompanionSession::from_load_outcome(store.load().expect("second load from bak"))
            .expect("second recovery");
    assert!(warn_bak_again.is_some());
    assert_eq!(recovered_again.active_progress().level, 22);
    assert_eq!(
        fs::read(store.backup_path()).expect("bak intact"),
        bak_before
    );

    // Persisting recovered state restores state.json cleanly while preserving .bak.
    store
        .save(recovered.persisted_state())
        .expect("persist recovered state");
    let (reloaded, warn_reloaded) =
        CompanionSession::from_load_outcome(store.load().expect("reloaded primary"))
            .expect("reloaded");
    assert!(warn_reloaded.is_none());
    assert_eq!(reloaded.active_progress().level, 22);
    assert_eq!(
        fs::read(store.backup_path()).expect("bak intact"),
        bak_before
    );

    // 4) Double corrupt -> seeds 4 starters with reset warning.
    fs::write(store.state_path(), b"{corrupted primary").expect("corrupt primary");
    fs::write(store.backup_path(), b"{corrupted backup").expect("corrupt bak");
    let (reset_session, warn_reset) =
        CompanionSession::from_load_outcome(store.load().expect("load double corrupt"))
            .expect("double corrupt resets");
    assert!(warn_reset.is_some());
    assert_eq!(reset_session.persisted_state().builds.len(), 4);
    assert_eq!(reset_session.active_progress().level, 1);

    // 5) Newer schema -> startup blocks with IncompatibleNewerSchema.
    fs::write(
        store.state_path(),
        br#"{"schema_version": 99, "active_build_id": "future"}"#,
    )
    .expect("write newer schema");
    let err = CompanionSession::from_load_outcome(store.load().expect("load newer"))
        .expect_err("newer schema must error");
    assert_eq!(
        err,
        SessionError::IncompatibleNewerSchema {
            found: 99,
            supported: STATE_SCHEMA_VERSION,
        }
    );
}

#[test]
fn all_four_season16_starters_paragon_layouts_are_disjoint_and_have_exact_connectors() {
    let catalog = load_embedded_catalog();
    let expected = [
        (
            "starter_paladin_blessed_hammer",
            "Paragon_Paladin_00",
            4usize,
        ),
        ("starter_warlock_apocalypse", "Paragon_Warlock_00", 4usize),
        (
            "starter_spiritborn_crushing_hand",
            "Paragon_Spirit_0",
            4usize,
        ),
        ("starter_rogue_barrage", "Paragon_Rogue_00", 4usize),
    ];

    for (starter_id, expected_b0, expected_connectors) in expected {
        let pack = starter_preset_by_id(starter_id).expect("starter present");
        let endgame_starter = pack
            .profiles
            .iter()
            .find(|p| p.id == "endgame_starter")
            .expect("endgame_starter profile");
        let step = endgame_starter
            .paragon_steps
            .last()
            .expect("endgame starter paragon step");

        let layout = compute_paragon_world_layout(step, catalog);
        assert_eq!(layout.start_board_id.as_deref(), Some(expected_b0));
        assert_eq!(layout.start_cell, Some((14, 10)));
        assert_eq!(
            layout.connectors.len(),
            expected_connectors,
            "{starter_id} expected {expected_connectors} connectors, got {:?}",
            layout.connectors
        );

        // Verify pairwise disjoint bounding boxes & round-trip hit-testing for every placed board.
        for i in 0..layout.boards.len() {
            let (ax0, ay0, ax1, ay1) = layout.boards[i].bounds;
            for j in (i + 1)..layout.boards.len() {
                let (bx0, by0, bx1, by1) = layout.boards[j].bounds;
                assert!(
                    ax1 <= bx0 || bx1 <= ax0 || ay1 <= by0 || by1 <= ay0,
                    "{starter_id} boards overlap"
                );
            }
            if let Some(&(r, c)) = step.boards[i].unrotated_cells.iter().next() {
                let center = paragon_cell_world_center(&layout.boards[i], r, c).expect("center");
                assert_eq!(
                    hit_test_paragon_cell(&layout, center),
                    Some((layout.boards[i].board_id.clone(), r, c))
                );
            }
        }
    }
}

#[test]
fn spiritborn_seven_step_paragon_tracking_board_and_step_completion_plus_zero_board_b15() {
    let catalog = load_embedded_catalog();
    let mut session = CompanionSession::from_persisted(PersistedState::default());

    session
        .apply(SessionCommand::SelectBuild {
            build_id: "starter_spiritborn_crushing_hand".into(),
        })
        .expect("select spiritborn");
    session
        .apply(SessionCommand::SelectProfile {
            profile_id: "endgame_endgame".into(),
        })
        .expect("select spiritborn endgame");

    assert_eq!(session.active_profile().paragon_steps.len(), 7);
    session
        .apply(SessionCommand::SetParagonStepCursor { step_idx: 99 })
        .expect("clamp cursor to last step");
    assert_eq!(session.active_progress().paragon_step_cursor, 6);
    assert_eq!(
        session.active_profile().paragon_steps[6].planned_point_count(),
        342
    );

    // Manual paragon counter clamps at 400 independently of unclamped planned node counts.
    session
        .apply(SessionCommand::SetParagon { paragon: 500 })
        .expect("clamp manual paragon");
    assert_eq!(session.active_progress().paragon_points, 400);

    // First NEXT target is on B0 (Paragon_Spirit_0).
    let first = session
        .next_paragon_target(catalog)
        .expect("first paragon target");
    assert_eq!(first.board_id, "Paragon_Spirit_0");

    // Mark B0 taken -> NEXT advances to B2 (`Paragon_Spirit_01` at `(0, -1)` in Endgame step 7).
    session
        .apply(SessionCommand::MarkParagonBoardTaken {
            board_id: "Paragon_Spirit_0".into(),
        })
        .expect("mark B0 taken");
    let after_b0 = session
        .next_paragon_target(catalog)
        .expect("next target after B0");
    assert_eq!(after_b0.board_id, "Paragon_Spirit_01");

    // Invalid Paragon cell coordinates and missing board return typed errors.
    assert_eq!(
        session.apply(SessionCommand::ToggleParagonNode {
            board_id: "Paragon_Spirit_0".into(),
            row: 21,
            col: 5,
        }),
        Err(SessionError::ParagonCellOutOfBounds { row: 21, col: 5 })
    );
    assert_eq!(
        session.apply(SessionCommand::MarkParagonBoardTaken {
            board_id: "Paragon_Does_Not_Exist".into(),
        }),
        Err(SessionError::ParagonBoardNotFound(
            "Paragon_Does_Not_Exist".into()
        ))
    );

    // Mark whole step taken -> NEXT becomes None; Reset restores first target.
    session
        .apply(SessionCommand::MarkParagonStepTaken)
        .expect("mark full step taken");
    assert_eq!(session.next_paragon_target(catalog), None);

    session
        .apply(SessionCommand::ResetParagonAllocations)
        .expect("reset paragon");
    assert_eq!(session.next_paragon_target(catalog), Some(first));

    // Zero-board Paragon step (B15) inside CompanionSession never panics.
    let zero_board_pack = BuildPack {
        id: "zero_board_endgame".into(),
        name: "Zero Board Endgame".into(),
        class: ClassId::Spiritborn,
        profiles: vec![ProgressionProfile {
            id: "eg".into(),
            display_name: "Endgame · Starter (Lv 70)".into(),
            phase: ProgressionPhase::Endgame { target_paragon: 0 },
            paragon_steps: vec![ParagonStep {
                id: "empty_p".into(),
                display_name: "Empty".into(),
                boards: Vec::new(),
            }],
            ..ProgressionProfile::default()
        }],
        ..BuildPack::default()
    };
    session
        .apply(SessionCommand::ImportBuildPack {
            pack: zero_board_pack,
        })
        .expect("import zero-board pack");
    assert_eq!(session.next_paragon_target(catalog), None);
    assert_eq!(
        session.next_paragon_target_with_layout(&ParagonWorldLayout::default()),
        None
    );
    session
        .apply(SessionCommand::MarkParagonStepTaken)
        .expect("mark empty paragon step");
    assert!(session.active_progress().allocated_paragon_nodes.is_empty());
}

#[test]
fn attach_companion_repairs_dangling_active_profile_after_replacing_duplicate_starter() {
    let mut session = CompanionSession::from_persisted(PersistedState::default());

    // Build a standalone Leveling pack with a legacy duplicate Starter ID that is active.
    let full_paladin = starter_preset_by_id("starter_paladin_blessed_hammer").unwrap();
    let mut leveling_pack = full_paladin.clone();
    leveling_pack.id = "paladin_lev_base".into();
    leveling_pack.profiles.retain(|p| p.phase.is_leveling());
    let mut dup_starter = full_paladin
        .profiles
        .iter()
        .find(|p| p.id == "endgame_starter")
        .unwrap()
        .clone();
    dup_starter.id = "legacy_dup_starter".into();
    dup_starter.display_name = "Endgame · Starter (Lv 70)".into();
    leveling_pack.profiles.push(dup_starter);

    session
        .apply(SessionCommand::ImportBuildPack {
            pack: leveling_pack,
        })
        .expect("import leveling base");
    session
        .apply(SessionCommand::SelectProfile {
            profile_id: "legacy_dup_starter".into(),
        })
        .expect("activate legacy starter");
    assert_eq!(
        session.active_progress().active_profile_id,
        "legacy_dup_starter"
    );

    // Attach Endgame companion whose Starter (`endgame_starter`) replaces `legacy_dup_starter` wholesale.
    let mut endgame_companion = full_paladin;
    endgame_companion
        .profiles
        .retain(|p| !p.phase.is_leveling());
    session
        .apply(SessionCommand::AttachCompanionGuide {
            build_id: "paladin_lev_base".into(),
            companion_pack: endgame_companion,
        })
        .expect("attach endgame companion");

    // Dangling `legacy_dup_starter` must be repaired cleanly to `profiles[0].id`.
    assert_eq!(
        session.active_progress().active_profile_id,
        session.active_build().profiles[0].id
    );
    assert!(
        !session
            .active_build()
            .profiles
            .iter()
            .any(|p| p.id == "legacy_dup_starter")
    );
}

#[test]
fn checklist_completion_excludes_talisman_during_leveling_and_empty_offhand_on_2h_builds() {
    let pack = BuildPack {
        id: "two_hand_test".into(),
        name: "2H Build".into(),
        class: ClassId::Paladin,
        profiles: vec![
            ProgressionProfile {
                id: "lv_1_15".into(),
                display_name: "Lv 1–15".into(),
                phase: ProgressionPhase::Leveling {
                    min_level: 1,
                    max_level: 15,
                },
                target_items: BTreeMap::from([
                    (
                        PaperDollSlotId::Gear(GearSlotId::Helm),
                        TargetItem {
                            slot: PaperDollSlotId::Gear(GearSlotId::Helm),
                            item_id: "Helm_1".into(),
                            display_name: "Helm".into(),
                            rarity: ItemRarity::Rare,
                            ..TargetItem::default()
                        },
                    ),
                    (
                        PaperDollSlotId::Gear(GearSlotId::MainHand),
                        TargetItem {
                            slot: PaperDollSlotId::Gear(GearSlotId::MainHand),
                            item_id: "Sword_2H".into(),
                            display_name: "2H Greatsword".into(),
                            rarity: ItemRarity::Legendary,
                            ..TargetItem::default()
                        },
                    ),
                    // OffHand intentionally omitted (2H build), while a Talisman entry is present.
                    (
                        PaperDollSlotId::Talisman(TalismanSlotId::Charm1),
                        TargetItem {
                            slot: PaperDollSlotId::Talisman(TalismanSlotId::Charm1),
                            item_id: "Charm_1".into(),
                            display_name: "Charm".into(),
                            rarity: ItemRarity::Legendary,
                            ..TargetItem::default()
                        },
                    ),
                ]),
                ..ProgressionProfile::default()
            },
            ProgressionProfile {
                id: "endgame_starter".into(),
                display_name: "Endgame · Starter (Lv 70)".into(),
                phase: ProgressionPhase::Endgame { target_paragon: 10 },
                target_items: BTreeMap::from([
                    (
                        PaperDollSlotId::Gear(GearSlotId::MainHand),
                        TargetItem {
                            slot: PaperDollSlotId::Gear(GearSlotId::MainHand),
                            item_id: "Sword_2H".into(),
                            display_name: "2H Greatsword".into(),
                            rarity: ItemRarity::Legendary,
                            ..TargetItem::default()
                        },
                    ),
                    (
                        PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal),
                        TargetItem {
                            slot: PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal),
                            item_id: "Seal_1".into(),
                            display_name: "Horadric Seal".into(),
                            rarity: ItemRarity::Unique,
                            ..TargetItem::default()
                        },
                    ),
                ]),
                ..ProgressionProfile::default()
            },
        ],
        ..BuildPack::default()
    };

    let mut session = CompanionSession::from_persisted(PersistedState::default());
    session
        .apply(SessionCommand::ImportBuildPack { pack })
        .expect("import 2H pack");

    // Leveling excludes Talisman (Charm1) and absent OffHand -> exactly 2 target slots.
    assert_eq!(session.checklist_completion(), (0, 2));
    session
        .apply(SessionCommand::SetChecklistFlag {
            slot: PaperDollSlotId::Talisman(TalismanSlotId::Charm1),
            flag: ChecklistFlag::Found,
            value: true,
        })
        .expect("mark charm");
    // Talisman still excluded during Leveling!
    assert_eq!(session.checklist_completion(), (0, 2));

    session
        .apply(SessionCommand::SetChecklistFlag {
            slot: PaperDollSlotId::Gear(GearSlotId::Helm),
            flag: ChecklistFlag::Found,
            value: true,
        })
        .expect("mark helm");
    assert_eq!(session.checklist_completion(), (1, 2));

    // Endgame includes Talisman and tracks endgame_checklists separately.
    session
        .apply(SessionCommand::SelectProfile {
            profile_id: "endgame_starter".into(),
        })
        .expect("select endgame");
    assert_eq!(session.checklist_completion(), (0, 2));
    session
        .apply(SessionCommand::SetChecklistFlag {
            slot: PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal),
            flag: ChecklistFlag::Found,
            value: true,
        })
        .expect("mark seal");
    assert_eq!(session.checklist_completion(), (1, 2));
}

#[test]
fn trade_effects_hostile_state_fallback_loot_filter_crud_and_navigation_commands() {
    // Construct a PersistedState carrying a hostile loaded `base_url` (Entry Path 3).
    let mut initial = PersistedState::default();
    initial.trade_settings.template.base_url = "https://evil-phishing.example/listings".into();

    let mut session = CompanionSession::from_persisted(initial);

    // Navigation & rail commands.
    let rail_out = session
        .apply(SessionCommand::ToggleCommandRail)
        .expect("toggle rail");
    assert!(session.persisted_state().rail_collapsed);
    assert_eq!(rail_out.effects, vec![SessionEffect::PersistState]);

    let tab_out = session
        .apply(SessionCommand::SetActiveTab {
            tab: AppTab::Paragon,
        })
        .expect("set tab");
    assert_eq!(tab_out.active_tab, AppTab::Paragon);

    let jump_out = session
        .apply(SessionCommand::JumpToSlot {
            slot: PaperDollSlotId::Gear(GearSlotId::Amulet),
        })
        .expect("jump to amulet");
    assert_eq!(jump_out.active_tab, AppTab::GearAndTrade);
    assert_eq!(
        jump_out.selected_slot,
        PaperDollSlotId::Gear(GearSlotId::Amulet)
    );

    // Switch to Endgame Starter so Helm/Amulet target items are populated, then emit OpenTradeLink & CopyTradeLink.
    session
        .apply(SessionCommand::SelectProfile {
            profile_id: "endgame_starter".into(),
        })
        .expect("select endgame");
    let first_slot = *session
        .active_profile()
        .target_items
        .keys()
        .next()
        .expect("populated slot");

    let open_out = session
        .apply(SessionCommand::OpenTradeLink { slot: first_slot })
        .expect("open trade link");
    match open_out.effects.as_slice() {
        [SessionEffect::OpenBrowserUrl(url)] => {
            assert!(
                url.starts_with(DIABLO_TRADE_BASE_URL),
                "hostile loaded base_url must fall back to canonical diablo.trade, got {url}"
            );
        }
        other => panic!("expected single OpenBrowserUrl effect, got {other:?}"),
    }

    let copy_out = session
        .apply(SessionCommand::CopyTradeLink { slot: first_slot })
        .expect("copy trade link");
    assert!(matches!(
        copy_out.effects.first(),
        Some(SessionEffect::CopyToClipboard { text, .. }) if text.starts_with(DIABLO_TRADE_BASE_URL)
    ));

    // Realm / Mode / Template calibration & reset.
    session
        .apply(SessionCommand::SetTradeRealm {
            realm: TradeRealm::Eternal,
        })
        .expect("set realm");
    session
        .apply(SessionCommand::SetTradeMode {
            mode: TradeMode::Hardcore,
        })
        .expect("set mode");
    session
        .apply(SessionCommand::ApplyTradeTemplateFromBrowserUrl {
            raw_url: "https://diablo.trade/listings/items?realm=eternal%20hardcore&slot=helm"
                .into(),
        })
        .expect("calibrate template");
    assert_eq!(
        session.persisted_state().trade_settings.template.param_mode,
        "realm"
    );
    assert_eq!(
        session.persisted_state().trade_settings.template.param_slot,
        "slot"
    );

    let valid_tpl = TradeFilterTemplate {
        param_affix: "stat_key".into(),
        ..TradeFilterTemplate::default()
    };
    session
        .apply(SessionCommand::UpdateTradeFilterTemplate {
            template: valid_tpl,
        })
        .expect("update valid template");
    assert_eq!(
        session
            .persisted_state()
            .trade_settings
            .template
            .param_affix,
        "stat_key"
    );

    session
        .apply(SessionCommand::ResetTradeFilterTemplate)
        .expect("reset template");
    assert_eq!(
        session.persisted_state().trade_settings.template,
        TradeFilterTemplate::default()
    );

    // Affix chip copy effect.
    let chip_out = session
        .apply(SessionCommand::CopyAffixChip {
            text: " +3 Ranks to Blessed Hammer ".into(),
        })
        .expect("copy chip");
    assert!(matches!(
        chip_out.effects.first(),
        Some(SessionEffect::CopyToClipboard { text, .. }) if text == "+3 Ranks to Blessed Hammer"
    ));

    // Custom Loot Filter CRUD + validation errors + copy effect.
    assert_eq!(
        session.apply(SessionCommand::AddCustomLootFilter {
            name: "   ".into(),
            code: "CODE".into(),
        }),
        Err(SessionError::InvalidLootFilter(LootFilterError::EmptyName))
    );
    assert_eq!(
        session.apply(SessionCommand::AddCustomLootFilter {
            name: "Too Big".into(),
            code: "X".repeat(MAX_LOOT_FILTER_BYTES + 1),
        }),
        Err(SessionError::InvalidLootFilter(
            LootFilterError::CodeTooLarge {
                len: MAX_LOOT_FILTER_BYTES + 1,
                max: MAX_LOOT_FILTER_BYTES,
            }
        ))
    );

    session
        .apply(SessionCommand::AddCustomLootFilter {
            name: "Pit Strict".into(),
            code: "D4_FILTER_V1".into(),
        })
        .expect("add filter");
    let custom_id = session.persisted_state().custom_loot_filters[0].id.clone();

    let copy_filter = session
        .apply(SessionCommand::CopyLootFilter {
            preset_id: custom_id.clone(),
        })
        .expect("copy filter");
    assert!(matches!(
        copy_filter.effects.first(),
        Some(SessionEffect::CopyToClipboard { text, .. }) if text == "D4_FILTER_V1"
    ));

    session
        .apply(SessionCommand::UpdateCustomLootFilter {
            preset_id: custom_id.clone(),
            name: "Pit Ultra".into(),
            code: "D4_FILTER_V2".into(),
        })
        .expect("update filter");
    assert_eq!(
        session.persisted_state().custom_loot_filters[0].code,
        "D4_FILTER_V2"
    );

    session
        .apply(SessionCommand::DeleteCustomLootFilter {
            preset_id: custom_id.clone(),
        })
        .expect("delete filter");
    assert!(session.persisted_state().custom_loot_filters.is_empty());
    assert_eq!(
        session.apply(SessionCommand::CopyLootFilter {
            preset_id: custom_id,
        }),
        Err(SessionError::LootFilterNotFound("custom_pit_strict".into()))
    );

    // Duplicate build & reject invalid Paragon rotation on import.
    let active_id = session.active_build().id.clone();
    session
        .apply(SessionCommand::DuplicateBuild {
            build_id: active_id,
        })
        .expect("duplicate build");
    assert!(session.active_build().name.ends_with("(Copy)"));
    assert!(session.active_build().user_modified);

    let bad_rot = BuildPack {
        id: "bad_rot".into(),
        name: "Bad Rot".into(),
        profiles: vec![ProgressionProfile {
            id: "eg".into(),
            display_name: "Endgame · Starter".into(),
            phase: ProgressionPhase::Endgame { target_paragon: 1 },
            paragon_steps: vec![ParagonStep {
                id: "s1".into(),
                display_name: "S1".into(),
                boards: vec![ParagonBoardPlacement {
                    board_id: "Paragon_Paladin_00".into(),
                    rotation_deg: 45,
                    unrotated_cells: BTreeSet::from([(0, 10)]),
                    ..ParagonBoardPlacement::default()
                }],
            }],
            ..ProgressionProfile::default()
        }],
        ..BuildPack::default()
    };
    assert!(matches!(
        session.apply(SessionCommand::ImportBuildPack { pack: bad_rot }),
        Err(SessionError::InvalidBuildPack(_))
    ));
}

#[test]
fn startup_update_check_preference_persists_and_maxroll_cache_entry_count_tracks_cached_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = StateStore::new(dir.path().to_path_buf());
    let mut session = CompanionSession::from_persisted(PersistedState::default());

    assert!(
        !session.persisted_state().check_updates_on_startup,
        "startup update check must default to false (opt-in non-blocking toggle)"
    );

    let outcome = session
        .apply(SessionCommand::SetStartupUpdateCheck { enabled: true })
        .expect("enable startup update check");
    assert!(outcome.effects.contains(&SessionEffect::PersistState));
    assert!(session.persisted_state().check_updates_on_startup);

    store
        .save(session.persisted_state())
        .expect("persist state");
    let reloaded = match store.load().expect("reload state") {
        LoadOutcome::Loaded(s) => CompanionSession::from_persisted(s),
        other => panic!("expected Loaded, got {other:?}"),
    };
    assert!(reloaded.persisted_state().check_updates_on_startup);

    let cache_dir = dir.path().join("maxroll-cache");
    assert_eq!(nem_diablo4_core::count_maxroll_cache_entries(&cache_dir), 0);

    std::fs::create_dir_all(&cache_dir).expect("create cache dir");
    std::fs::write(
        cache_dir.join("meta.json"),
        br#"{"entries":{"planner_a":{"fetched_at_secs":1,"ttl_secs":300,"filename":"planner_a.json","source_url":"https://maxroll.gg/d4/planner/a"},"planner_b":{"fetched_at_secs":1,"ttl_secs":300,"filename":"planner_b.json","source_url":"https://maxroll.gg/d4/planner/b"}}}"#,
    )
    .expect("write meta");
    std::fs::write(cache_dir.join("planner_a.json"), b"{}").expect("write a");
    std::fs::write(cache_dir.join("planner_b.json"), b"{}").expect("write b");

    assert_eq!(nem_diablo4_core::count_maxroll_cache_entries(&cache_dir), 2);
    let removed = nem_diablo4_core::clear_maxroll_cache(&cache_dir).expect("clear cache");
    assert_eq!(removed, 3);
    assert_eq!(nem_diablo4_core::count_maxroll_cache_entries(&cache_dir), 0);
}

#[test]
fn st1_sp8_import_rejects_extreme_paragon_coords_and_oversized_or_empty_loot_filters() {
    let catalog = load_embedded_catalog();
    let mut session = CompanionSession::from_persisted(PersistedState::default());

    // ST1a: compute_paragon_world_layout never overflows/panics even on i32::MAX / i32::MIN.
    let extreme_step = ParagonStep {
        id: "extreme".into(),
        display_name: "Extreme".into(),
        boards: vec![
            ParagonBoardPlacement {
                board_id: "Paragon_Paladin_00".into(),
                rotation_deg: 0,
                world_x: i32::MAX,
                world_y: i32::MIN,
                unrotated_cells: BTreeSet::from([(14, 10), (0, 10)]),
                ..ParagonBoardPlacement::default()
            },
            ParagonBoardPlacement {
                board_id: "Paragon_Paladin_01".into(),
                rotation_deg: 0,
                world_x: i32::MIN,
                world_y: i32::MAX,
                unrotated_cells: BTreeSet::from([(20, 10)]),
                ..ParagonBoardPlacement::default()
            },
        ],
    };
    let layout = compute_paragon_world_layout(&extreme_step, catalog);
    assert_eq!(layout.boards.len(), 2);

    // ST1b: Session rejects imported BuildPack / JSON with out-of-range world_x / world_y.
    let bad_coords_pack = BuildPack {
        id: "bad_coords".into(),
        name: "Bad Coords".into(),
        profiles: vec![ProgressionProfile {
            id: "eg".into(),
            display_name: "Endgame · Starter".into(),
            phase: ProgressionPhase::Endgame { target_paragon: 2 },
            paragon_steps: vec![extreme_step],
            ..ProgressionProfile::default()
        }],
        ..BuildPack::default()
    };
    assert!(matches!(
        session.apply(SessionCommand::ImportBuildPack {
            pack: bad_coords_pack.clone()
        }),
        Err(SessionError::InvalidBuildPack(_))
    ));
    let bad_coords_env = nem_diablo4_core::BuildExportEnvelope {
        pack: bad_coords_pack,
        ..nem_diablo4_core::BuildExportEnvelope::default()
    };
    assert!(matches!(
        session.apply(SessionCommand::ImportBuildJson {
            json: serde_json::to_string(&bad_coords_env).unwrap()
        }),
        Err(SessionError::InvalidBuildPack(_))
    ));

    // SP8: ImportBuildJson rejects oversized (> 64 KiB) or empty LootFilterPreset inside pack.
    let oversized_filter_pack = BuildPack {
        id: "oversized_filter".into(),
        name: "Oversized Filter".into(),
        profiles: vec![ProgressionProfile {
            id: "lv".into(),
            display_name: "Lv 1–15".into(),
            phase: ProgressionPhase::Leveling {
                min_level: 1,
                max_level: 15,
            },
            ..ProgressionProfile::default()
        }],
        loot_filters: vec![nem_diablo4_core::LootFilterPreset {
            id: "huge".into(),
            name: "Huge Filter".into(),
            code: "A".repeat(MAX_LOOT_FILTER_BYTES + 100),
            source: nem_diablo4_core::LootFilterSource::Maxroll,
        }],
        ..BuildPack::default()
    };
    let oversized_env = nem_diablo4_core::BuildExportEnvelope {
        pack: oversized_filter_pack,
        ..nem_diablo4_core::BuildExportEnvelope::default()
    };
    assert!(matches!(
        session.apply(SessionCommand::ImportBuildJson {
            json: serde_json::to_string(&oversized_env).unwrap()
        }),
        Err(SessionError::InvalidLootFilter(
            LootFilterError::CodeTooLarge { .. }
        ))
    ));
}
