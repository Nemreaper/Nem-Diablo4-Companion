use std::io::Read;
use std::path::PathBuf;

use flate2::read::GzDecoder;
use nem_diablo4_core::{
    BuildPack, ClassId, ProgressionPhase, STARTER_BUILD_IDS, default_initial_progress,
    is_reserved_starter_id, load_embedded_catalog, load_starter_presets,
    merge_companion_build_pack, parse_maxroll_d4_planner_json, starter_preset_by_id,
};

fn load_fixture_str(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(format!("{name}.json.gz"));
    let gz = std::fs::read(&path).unwrap_or_else(|e| panic!("missing fixture {path:?}: {e}"));
    let mut dec = GzDecoder::new(&gz[..]);
    let mut out = String::new();
    dec.read_to_string(&mut out).expect("decompress");
    out
}

fn final_paragon_node_count(pack: &BuildPack, profile_idx: usize) -> usize {
    pack.profiles[profile_idx]
        .paragon_steps
        .last()
        .map(|s| s.boards.iter().map(|b| b.unrotated_cells.len()).sum())
        .unwrap_or(0)
}

#[test]
fn four_bundled_season16_starters_match_verified_design_stage_table_and_level1_launch() {
    let starters = load_starter_presets();
    assert_eq!(starters.len(), 4);
    assert_eq!(STARTER_BUILD_IDS.len(), 4);

    for id in STARTER_BUILD_IDS {
        assert!(is_reserved_starter_id(id));
        assert!(starter_preset_by_id(id).is_some());
    }
    assert!(!is_reserved_starter_id("custom_user_build"));

    // 1. Paladin (pp1us908 + wb6xyg0u): 9 profiles, launches Lv 1–15
    let pal = &starters[0];
    assert_eq!(pal.id, "starter_paladin_blessed_hammer");
    assert_eq!(pal.class, ClassId::Paladin);
    assert!(!pal.is_endgame_only);
    assert_eq!(pal.profiles.len(), 9);
    assert_eq!(pal.loot_filters.len(), 3);
    assert_eq!(
        pal.profiles[0].phase,
        ProgressionPhase::Leveling {
            min_level: 1,
            max_level: 15
        }
    );
    assert_eq!(pal.profiles[0].display_name, "Lv 1–15");
    for p in &pal.profiles[0..5] {
        assert!(p.phase.is_leveling());
        assert_eq!(p.phase.paragon_budget(), 0);
        assert!(p.paragon_steps.is_empty());
        assert!(!p.codex_aspect_priorities.is_empty());
    }
    assert_eq!(pal.profiles[5].display_name, "Endgame · Starter (Lv 70)");
    assert_eq!(final_paragon_node_count(pal, 5), 227);
    assert_eq!(pal.profiles[5].phase.paragon_budget(), 223);
    assert_eq!(pal.profiles[6].display_name, "Endgame · Midgame");
    assert_eq!(final_paragon_node_count(pal, 6), 274);
    assert_eq!(pal.profiles[6].phase.paragon_budget(), 270);
    assert_eq!(pal.profiles[7].display_name, "Endgame · Endgame");
    assert_eq!(final_paragon_node_count(pal, 7), 346);
    assert_eq!(pal.profiles[7].phase.paragon_budget(), 342);
    assert_eq!(pal.profiles[8].display_name, "Endgame · Bossing");
    assert_eq!(final_paragon_node_count(pal, 8), 346);
    assert_eq!(pal.profiles[8].phase.paragon_budget(), 342);

    // 2. Warlock (2y75om0g + 4n7nlo0u): 7 profiles, launches Lv 1–16
    let war = &starters[1];
    assert_eq!(war.id, "starter_warlock_apocalypse");
    assert_eq!(war.class, ClassId::Warlock);
    assert!(!war.is_endgame_only);
    assert_eq!(war.profiles.len(), 7);
    assert_eq!(war.loot_filters.len(), 3);
    assert_eq!(
        war.profiles[0..4]
            .iter()
            .map(|p| match &p.phase {
                ProgressionPhase::Leveling {
                    min_level,
                    max_level,
                } => (*min_level, *max_level),
                other => panic!("expected Leveling, got {other:?}"),
            })
            .collect::<Vec<_>>(),
        vec![(1, 16), (17, 30), (31, 32), (33, 70)]
    );
    assert!(war.profiles[0].display_name.starts_with("Lv 1–16"));
    for p in &war.profiles[0..4] {
        assert!(p.paragon_steps.is_empty());
        assert!(!p.codex_aspect_priorities.is_empty());
    }
    assert_eq!(war.profiles[4].display_name, "Endgame · Starter (Lv 70)");
    assert_eq!(final_paragon_node_count(war, 4), 235);
    assert_eq!(war.profiles[4].phase.paragon_budget(), 231);
    assert_eq!(war.profiles[5].display_name, "Endgame · Midgame");
    assert_eq!(final_paragon_node_count(war, 5), 279);
    assert_eq!(war.profiles[5].phase.paragon_budget(), 275);
    assert_eq!(war.profiles[6].display_name, "Endgame · Endgame");
    assert_eq!(final_paragon_node_count(war, 6), 346);
    assert_eq!(war.profiles[6].phase.paragon_budget(), 342);

    // 3. Spiritborn (vl3qsg08): 6 profiles, launches Lv 1–14
    let sb = &starters[2];
    assert_eq!(sb.id, "starter_spiritborn_crushing_hand");
    assert_eq!(sb.class, ClassId::Spiritborn);
    assert!(!sb.is_endgame_only);
    assert_eq!(sb.profiles.len(), 6);
    assert!(sb.loot_filters.is_empty());
    assert_eq!(
        sb.profiles[0..4]
            .iter()
            .map(|p| match &p.phase {
                ProgressionPhase::Leveling {
                    min_level,
                    max_level,
                } => (*min_level, *max_level),
                other => panic!("expected Leveling, got {other:?}"),
            })
            .collect::<Vec<_>>(),
        vec![(1, 14), (15, 29), (30, 40), (41, 70)]
    );
    assert!(sb.profiles[0].display_name.starts_with("Lv 1–14"));
    assert_eq!(sb.profiles[4].display_name, "Endgame · Starter (Lv 70)");
    assert_eq!(final_paragon_node_count(sb, 4), 224);
    assert_eq!(sb.profiles[4].phase.paragon_budget(), 220);
    assert_eq!(sb.profiles[5].display_name, "Endgame · Endgame");
    assert_eq!(sb.profiles[5].paragon_steps.len(), 7);
    let first_endgame_nodes: usize = sb.profiles[5].paragon_steps[0]
        .boards
        .iter()
        .map(|b| b.unrotated_cells.len())
        .sum();
    assert_eq!(first_endgame_nodes, 28);
    assert_eq!(final_paragon_node_count(sb, 5), 346);
    assert_eq!(sb.profiles[5].phase.paragon_budget(), 342);

    // 4. Rogue (7r1qs708 + rv9qn50g): 9 profiles, launches Lv 1–15
    let rog = &starters[3];
    assert_eq!(rog.id, "starter_rogue_barrage");
    assert_eq!(rog.class, ClassId::Rogue);
    assert!(!rog.is_endgame_only);
    assert_eq!(rog.profiles.len(), 9);
    assert_eq!(rog.loot_filters.len(), 3);
    assert_eq!(
        rog.profiles[0].phase,
        ProgressionPhase::Leveling {
            min_level: 1,
            max_level: 15
        }
    );
    assert_eq!(rog.profiles[0].display_name, "Lv 1–15");
    assert_eq!(rog.profiles[5].display_name, "Endgame · Starter (Lv 70)");
    assert_eq!(final_paragon_node_count(rog, 5), 217);
    assert_eq!(rog.profiles[5].phase.paragon_budget(), 213);
    assert_eq!(rog.profiles[6].display_name, "Endgame · Midgame");
    assert_eq!(final_paragon_node_count(rog, 6), 295);
    assert_eq!(rog.profiles[6].phase.paragon_budget(), 291);
    assert_eq!(rog.profiles[7].display_name, "Endgame · Endgame");
    assert_eq!(final_paragon_node_count(rog, 7), 346);
    assert_eq!(rog.profiles[7].phase.paragon_budget(), 342);
    assert_eq!(rog.profiles[8].display_name, "Endgame · Tower Push");
    assert_eq!(final_paragon_node_count(rog, 8), 346);
    assert_eq!(rog.profiles[8].phase.paragon_budget(), 342);

    // Every bundled starter launches at Level 1 · 0 Paragon on its earliest Leveling Stage
    for starter in &starters {
        let progress = default_initial_progress(starter);
        assert_eq!(progress.level, 1);
        assert_eq!(progress.paragon_points, 0);
        assert_eq!(progress.active_profile_id, starter.profiles[0].id);
        assert!(starter.profiles[0].phase.is_leveling());
    }
}

#[test]
fn bundled_starters_match_fresh_offline_parse_and_merge_without_drift() {
    let cat = load_embedded_catalog();
    let starters = load_starter_presets();

    let mut pal = merge_companion_build_pack(
        &parse_maxroll_d4_planner_json(
            &load_fixture_str("pp1us908"),
            Some("https://maxroll.gg/d4/planner/pp1us908"),
            cat,
        )
        .unwrap(),
        &parse_maxroll_d4_planner_json(
            &load_fixture_str("wb6xyg0u"),
            Some("https://maxroll.gg/d4/planner/wb6xyg0u"),
            cat,
        )
        .unwrap(),
    )
    .unwrap();
    pal.id = "starter_paladin_blessed_hammer".into();
    pal.name = "Blessed Hammer Paladin (1-70 + Endgame)".into();

    let mut war = merge_companion_build_pack(
        &parse_maxroll_d4_planner_json(
            &load_fixture_str("2y75om0g"),
            Some("https://maxroll.gg/d4/planner/2y75om0g"),
            cat,
        )
        .unwrap(),
        &parse_maxroll_d4_planner_json(
            &load_fixture_str("4n7nlo0u"),
            Some("https://maxroll.gg/d4/planner/4n7nlo0u"),
            cat,
        )
        .unwrap(),
    )
    .unwrap();
    war.id = "starter_warlock_apocalypse".into();
    war.name = "Apocalypse Warlock (1-70 + Endgame)".into();

    let mut sb = parse_maxroll_d4_planner_json(
        &load_fixture_str("vl3qsg08"),
        Some("https://maxroll.gg/d4/planner/vl3qsg08"),
        cat,
    )
    .unwrap();
    sb.id = "starter_spiritborn_crushing_hand".into();
    sb.name = "Crushing Hand Spiritborn (1-70 + Endgame)".into();

    let mut rog = merge_companion_build_pack(
        &parse_maxroll_d4_planner_json(
            &load_fixture_str("7r1qs708"),
            Some("https://maxroll.gg/d4/planner/7r1qs708"),
            cat,
        )
        .unwrap(),
        &parse_maxroll_d4_planner_json(
            &load_fixture_str("rv9qn50g"),
            Some("https://maxroll.gg/d4/planner/rv9qn50g"),
            cat,
        )
        .unwrap(),
    )
    .unwrap();
    rog.id = "starter_rogue_barrage".into();
    rog.name = "Barrage Rogue (1-70 + Endgame)".into();
    assert_eq!(starters[0], pal);
    assert_eq!(starters[1], war);
    assert_eq!(starters[2], sb);
    assert_eq!(starters[3], rog);
}

#[test]
fn sp4_bundled_starters_have_zero_raw_d4_markup_tokens() {
    let forbidden = [
        "{if:",
        "{else}",
        "{/if}",
        "{c_",
        "{/c}",
        "[Affix_Value",
        "[Affix_Flat",
        "{value",
    ];
    let check = |ctx: &str, text: &str| {
        for tok in forbidden {
            assert!(
                !text.contains(tok),
                "SP4: raw D4 markup token '{tok}' leaked in {ctx}: {text:?}"
            );
        }
    };

    for starter in load_starter_presets() {
        for prof in &starter.profiles {
            check(&format!("{}/{}/notes", starter.id, prof.id), &prof.notes);
            for aspect in &prof.codex_aspect_priorities {
                check(
                    &format!("{}/{}/codex/{}", starter.id, prof.id, aspect.display_name),
                    &aspect.display_name,
                );
                check(
                    &format!(
                        "{}/{}/codex/{}/summary",
                        starter.id, prof.id, aspect.display_name
                    ),
                    &aspect.effect_summary,
                );
            }
            for (slot, item) in &prof.target_items {
                check(
                    &format!("{}/{}/{slot}/name", starter.id, prof.id),
                    &item.display_name,
                );
                for affix in &item.explicits {
                    check(
                        &format!("{}/{}/{slot}/explicit", starter.id, prof.id),
                        &affix.display_text,
                    );
                }
                for temper in &item.tempered {
                    check(
                        &format!("{}/{}/{slot}/tempered", starter.id, prof.id),
                        &temper.display_text,
                    );
                }
                if let Some(aspect) = &item.aspect {
                    check(
                        &format!("{}/{}/{slot}/aspect_name", starter.id, prof.id),
                        &aspect.display_name,
                    );
                    check(
                        &format!("{}/{}/{slot}/aspect_desc", starter.id, prof.id),
                        &aspect.description,
                    );
                }
                if let Some(horadric) = &item.horadric_affix {
                    check(
                        &format!("{}/{}/{slot}/horadric", starter.id, prof.id),
                        &horadric.display_text,
                    );
                }
            }
        }
    }
}

#[test]
fn sp5_all_starter_items_emit_clean_copy_chips_for_every_explicit_and_tempered_affix() {
    let settings = nem_diablo4_core::TradeSettings::default();
    let mut item_count = 0usize;
    let mut tempered_count = 0usize;

    for starter in load_starter_presets() {
        for prof in &starter.profiles {
            for (slot, item) in &prof.target_items {
                item_count += 1;
                let built = nem_diablo4_core::build_trade_deep_link(item, starter.class, &settings);
                let chip_set: std::collections::HashSet<String> = built
                    .copy_chips
                    .iter()
                    .map(|c| c.to_ascii_lowercase())
                    .collect();

                for chip in &built.copy_chips {
                    assert!(
                        !chip.is_empty()
                            && !chip.starts_with("X ")
                            && !chip.starts_with("+ X")
                            && !chip.contains(" X ")
                            && !chip.contains("{value")
                            && !chip.contains("{if:")
                            && !chip.contains("[Affix_Value")
                            && !chip.contains("|4"),
                        "SP5: invalid copy chip on {}/{}/{slot}: {chip:?}",
                        starter.id,
                        prof.id
                    );
                }

                for affix in &item.explicits {
                    let expected = nem_diablo4_core::normalize_copy_chip_text(&affix.display_text);
                    if !expected.is_empty() {
                        assert!(
                            chip_set.contains(&expected.to_ascii_lowercase()),
                            "SP5: missing explicit copy chip {expected:?} on {}/{}/{slot}",
                            starter.id,
                            prof.id
                        );
                    }
                }

                for temper in &item.tempered {
                    tempered_count += 1;
                    let expected = nem_diablo4_core::normalize_copy_chip_text(&temper.display_text);
                    assert!(
                        !expected.is_empty(),
                        "SP5: tempered affix normalized to empty on {}/{}/{slot}: {:?}",
                        starter.id,
                        prof.id,
                        temper.display_text
                    );
                    assert!(
                        chip_set.contains(&expected.to_ascii_lowercase()),
                        "SP5: missing tempered copy chip {expected:?} on {}/{}/{slot}",
                        starter.id,
                        prof.id
                    );
                }
            }
        }
    }

    assert_eq!(item_count, 487, "expected all 487 starter items covered");
    assert_eq!(
        tempered_count, 306,
        "expected all 306 starter tempered affixes covered"
    );
}
