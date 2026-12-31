//! Tab 1 (`1. Build Guide`) locked `Hybrid B+A` 2-column workbench, plus
//! clean Ticket 04 placeholder stubs for Tabs 2, 3, and 4 (implemented in
//! Tickets 05 and 06).

use std::collections::HashSet;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use nem_diablo4_core::{
    AppTab, ClassId, ClassMechanic, GearSlotId, ItemRarity, MercenaryPairing, PaperDollSlotId,
    ProgressionProfile, SessionCommand, SkillBarEntry, TalismanSlotId, TargetItem,
    load_embedded_catalog,
};

use crate::app::CompanionApp;
use crate::command_rail::{class_mechanic_title, format_endgame_profile_label, humanize_d4_token};
use crate::theme::{
    self, BG_SURFACE2, BG_WELL, BORDER, BRAND, BRAND_BG, BRONZE, D4_GREATER_AFFIX, D4_HORADRIC,
    D4_HORADRIC_BG, D4_HORADRIC_BORDER, D4_LEGENDARY, D4_LEGENDARY_BG, D4_LEGENDARY_BORDER, INK,
    INK2, MUTED, body, monob, rarity_colors, semi, truncate_ellipsis,
};

/// Human-readable label for a [`GearSlotId`].
pub fn gear_slot_label(slot: GearSlotId) -> &'static str {
    match slot {
        GearSlotId::Helm => "Helm",
        GearSlotId::Chest => "Chest",
        GearSlotId::Gloves => "Gloves",
        GearSlotId::Pants => "Pants",
        GearSlotId::Boots => "Boots",
        GearSlotId::Ring1 => "Ring 1",
        GearSlotId::Ring2 => "Ring 2",
        GearSlotId::Amulet => "Amulet",
        GearSlotId::MainHand => "Main Hand",
        GearSlotId::OffHand => "Off-Hand",
        GearSlotId::TwoHandBludgeoning => "2H Bludgeon",
        GearSlotId::TwoHandSlashing => "2H Slashing",
        GearSlotId::Ranged => "Ranged",
        GearSlotId::DualWieldMain => "DW Main",
        GearSlotId::DualWieldOff => "DW Off-Hand",
    }
}

/// Human-readable label for a [`PaperDollSlotId`].
pub fn paper_doll_slot_label(slot: PaperDollSlotId) -> &'static str {
    match slot {
        PaperDollSlotId::Gear(g) => gear_slot_label(g),
        PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal) => "Horadric Seal",
        PaperDollSlotId::Talisman(TalismanSlotId::Charm1) => "Charm 1",
        PaperDollSlotId::Talisman(TalismanSlotId::Charm2) => "Charm 2",
        PaperDollSlotId::Talisman(TalismanSlotId::Charm3) => "Charm 3",
        PaperDollSlotId::Talisman(TalismanSlotId::Charm4) => "Charm 4",
        PaperDollSlotId::Talisman(TalismanSlotId::Charm5) => "Charm 5",
        PaperDollSlotId::Talisman(TalismanSlotId::Charm6) => "Charm 6",
    }
}

/// Cleans raw Diablo IV aspect formula tokens and markup tags into concise user-facing text.
pub(crate) fn clean_aspect_summary(raw: &str) -> String {
    nem_diablo4_core::sanitize_d4_display_text(raw)
}

/// Formats full human-readable Class Mechanic details across all 8 Diablo IV classes.
pub fn format_class_mechanic_lines(class: ClassId, mech: Option<&ClassMechanic>) -> Vec<String> {
    match mech {
        Some(ClassMechanic::SorcererEnchantments { slots }) => {
            if slots.is_empty() {
                vec!["No Enchantment slots assigned in this profile.".into()]
            } else {
                slots
                    .iter()
                    .enumerate()
                    .map(|(i, s)| format!("Enchantment Slot {}: {}", i + 1, humanize_d4_token(s)))
                    .collect()
            }
        }
        Some(ClassMechanic::DruidSpiritBoons {
            boons,
            bonded_spirit,
        }) => {
            let mut lines = Vec::new();
            if let Some(bond) = bonded_spirit.as_deref().filter(|s| !s.trim().is_empty()) {
                lines.push(format!("Spirit Bond: {}", humanize_d4_token(bond)));
            }
            for (spirit, picks) in boons {
                let joined = picks
                    .iter()
                    .map(|p| humanize_d4_token(p))
                    .collect::<Vec<_>>()
                    .join(", ");
                lines.push(format!("{}: {}", humanize_d4_token(spirit), joined));
            }
            if lines.is_empty() {
                lines.push("Spirit Boons active (see Maxroll profile).".into());
            }
            lines
        }
        Some(ClassMechanic::BarbarianArsenal {
            technique,
            weapon_assignments,
        }) => {
            let mut lines = Vec::new();
            if let Some(tech) = technique.as_deref().filter(|s| !s.trim().is_empty()) {
                lines.push(format!("Technique Slot: {}", humanize_d4_token(tech)));
            }
            for (skill, weapon) in weapon_assignments {
                lines.push(format!(
                    "{}: {}",
                    humanize_d4_token(skill),
                    humanize_d4_token(weapon)
                ));
            }
            if lines.is_empty() {
                lines.push("Arsenal weapon expertise configured.".into());
            }
            lines
        }
        Some(ClassMechanic::RogueSpecialization { specialization }) => {
            let spec = if specialization.trim().is_empty() {
                "Combo Points".to_string()
            } else {
                humanize_d4_token(specialization)
            };
            vec![format!("Active Specialization: {spec}")]
        }
        Some(ClassMechanic::NecromancerBookOfTheDead {
            minion_spec,
            upgrades,
        }) => {
            let mut lines: Vec<String> = minion_spec
                .iter()
                .map(|(k, v)| format!("{}: {}", humanize_d4_token(k), humanize_d4_token(v)))
                .collect();
            if !upgrades.is_empty() {
                lines.push(format!(
                    "Upgrades: {}",
                    upgrades
                        .iter()
                        .map(|u| humanize_d4_token(u))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            if lines.is_empty() {
                lines.push("Book of the Dead sacrifices / minions configured.".into());
            }
            lines
        }
        Some(ClassMechanic::SpiritbornSpiritHall {
            primary_spirit,
            secondary_spirit,
        }) => {
            let mut lines = vec![format!(
                "Primary Spirit: {}",
                humanize_d4_token(primary_spirit)
            )];
            if let Some(sec) = secondary_spirit.as_deref().filter(|s| !s.trim().is_empty()) {
                lines.push(format!("Secondary Spirit: {}", humanize_d4_token(sec)));
            }
            lines
        }
        Some(ClassMechanic::PaladinOath { oath }) => {
            let name = humanize_d4_token(oath);
            vec![format!(
                "Selected Oath: {}",
                if name.is_empty() {
                    "Paladin Oath"
                } else {
                    &name
                }
            )]
        }
        Some(ClassMechanic::WarlockShardFragment { shard, fragment }) => {
            let mut lines = Vec::new();
            if let Some(s) = shard.as_deref().filter(|s| !s.trim().is_empty()) {
                lines.push(format!("Shard: {}", humanize_d4_token(s)));
            }
            if let Some(f) = fragment.as_deref().filter(|s| !s.trim().is_empty()) {
                lines.push(format!("Fragment: {}", humanize_d4_token(f)));
            }
            if lines.is_empty() {
                lines.push("Warlock Shard & Fragment configured.".into());
            }
            lines
        }
        None => vec![format!(
            "No {} specified in this profile.",
            class_mechanic_title(class)
        )],
    }
}

/// Renders Tab 1 (`1. Build Guide`) locked `Hybrid B+A` 2-column workbench.
pub fn render_build_guide_tab(
    app: &mut CompanionApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    work_w: f32,
    work_h: f32,
) {
    let build = app.session.active_build().clone();
    let profile = app.session.active_profile().clone();
    let progress = app.session.active_progress().clone();
    let is_leveling = profile.phase.is_leveling();
    let compact = work_w < 860.0;

    let gap = if compact { 8.0 } else { 10.0 };
    let left_w = ((work_w - gap) * 0.45).floor().max(260.0);
    let right_w = (work_w - gap - left_w).floor().max(260.0);

    let mut pending_cmd: Option<SessionCommand> = None;

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // -----------------------------------------------------------------
        // LEFT COLUMN: Skill Bar, Class Mechanic, Mercenary / Tempering, War Plans
        // -----------------------------------------------------------------
        ui.allocate_ui_with_layout(
            vec2(left_w, work_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_size(vec2(left_w, work_h));
                ui.set_max_size(vec2(left_w, work_h));
                render_left_column(
                    ui,
                    left_w,
                    work_h,
                    build.class,
                    &profile,
                    progress.level,
                    is_leveling,
                );
            },
        );

        // -----------------------------------------------------------------
        // RIGHT COLUMN: Codex Aspects (Leveling) OR Priority Gear Jump-List (Endgame)
        //               + Elixirs/Incense + Coaching Notes
        // -----------------------------------------------------------------
        ui.allocate_ui_with_layout(
            vec2(right_w, work_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_size(vec2(right_w, work_h));
                ui.set_max_size(vec2(right_w, work_h));
                render_right_column(
                    ui,
                    right_w,
                    work_h,
                    &profile,
                    &progress.endgame_checklists,
                    is_leveling,
                    &mut pending_cmd,
                );
            },
        );
    });

    if let Some(cmd) = pending_cmd {
        let _ = app.dispatch(ctx, cmd);
    }
}

fn render_left_column(
    ui: &mut Ui,
    panel_w: f32,
    panel_h: f32,
    class: ClassId,
    profile: &ProgressionProfile,
    current_level: u8,
    is_leveling: bool,
) {
    theme::panel_frame().show(ui, |ui| {
        let inner_w = (panel_w - 2.0).max(200.0);
        let inner_h = (panel_h - 2.0).max(200.0);
        ui.set_min_size(vec2(inner_w, inner_h));
        ui.set_max_size(vec2(inner_w, inner_h));
        ui.spacing_mut().item_spacing.y = 0.0;

        // Panel Header
        let hdr_title = if is_leveling {
            if inner_w < 420.0 {
                "Skill Bar & Milestones"
            } else {
                "Leveling Skill Bar & Milestones"
            }
        } else if inner_w < 420.0 {
            "Skill Bar & Systems"
        } else {
            "Endgame Skill Bar & Systems"
        };
        let badge_text = if is_leveling {
            format!("{} · 0 Paragon", profile.display_name)
        } else {
            format!(
                "{} · P{}",
                truncate_ellipsis(&format_endgame_profile_label(&profile.display_name), 22),
                profile.phase.paragon_budget()
            )
        };
        let (badge_fg, badge_bg, badge_bd) = if is_leveling {
            (D4_HORADRIC, D4_HORADRIC_BG, D4_HORADRIC_BORDER)
        } else {
            (BRAND, BRAND_BG, BRAND)
        };
        render_panel_header(ui, inner_w, hdr_title, |ui| {
            theme::tag_badge(ui, &badge_text, badge_fg, badge_bg, badge_bd);
        });

        // Scrollable Body
        let scroll_gutter = ui.spacing().scroll.allocated_width().ceil() + 4.0;
        ScrollArea::vertical()
            .id_salt("d4_tab1_left_scroll")
            .max_width(inner_w)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new().inner_margin(Margin::same(11)).show(ui, |ui| {
                    let body_w = (ui.available_width().floor())
                        .min((inner_w - 22.0 - scroll_gutter).floor())
                        .max(150.0);
                    ui.set_min_width(body_w);
                    ui.set_max_width(body_w);
                    ui.spacing_mut().item_spacing.y = 9.0;

                    // 1. 6-Slot Skill Bar
                    theme::section_label(
                        ui,
                        if is_leveling {
                            "6-Slot Leveling Skill Bar (Swaps by Stage)"
                        } else {
                            "6-Slot Active Skill Bar"
                        },
                    );
                    render_skill_bar(ui, body_w, &profile.skill_bar);

                    // 2. Class Mechanic (Leveling Unlock Cue vs Full Endgame Details)
                    let mech_title = class_mechanic_title(class);
                    let mech_lines =
                        format_class_mechanic_lines(class, profile.class_mechanic.as_ref());
                    if is_leveling {
                        let unlock_lv = profile.class_mechanic_unlock_level.max(15);
                        let unlock_hdr = if body_w < 330.0 {
                            format!("{mech_title} Unlock")
                        } else {
                            format!("{mech_title} Unlock Cue")
                        };
                        theme::callout_card(ui, D4_HORADRIC, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            theme::section_header_row(ui, &unlock_hdr, |ui| {
                                let badge = if current_level >= unlock_lv {
                                    format!("Unlocked (Lv {unlock_lv})")
                                } else {
                                    format!("Unlocks at Level {unlock_lv}")
                                };
                                theme::tag_badge(
                                    ui,
                                    &badge,
                                    D4_HORADRIC,
                                    D4_HORADRIC_BG,
                                    D4_HORADRIC_BORDER,
                                );
                            });
                            for (idx, line) in mech_lines.iter().enumerate() {
                                ui.label(
                                    RichText::new(line)
                                        .font(if idx == 0 { semi(14.0) } else { body(12.0) })
                                        .color(if idx == 0 { INK } else { INK2 }),
                                );
                            }
                        });
                    } else {
                        theme::callout_card(ui, BRAND, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            theme::section_label(
                                ui,
                                &format!("{} — {}", class.display_name(), mech_title),
                            );
                            for (idx, line) in mech_lines.iter().enumerate() {
                                ui.label(
                                    RichText::new(line)
                                        .font(if idx == 0 { semi(14.0) } else { body(13.0) })
                                        .color(if idx == 0 { BRONZE } else { INK2 }),
                                );
                            }
                        });
                    }

                    // 3. Leveling: Early Tempering & Mercenary Pairing | Endgame: Full Mercenary Pairing
                    if is_leveling {
                        let early_tempers = collect_early_tempers(profile);
                        theme::inner_card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 4.0;
                            theme::section_label(ui, "Early Tempering & Mercenary Pairing");
                            let temper_summary = if early_tempers.is_empty() {
                                "Prioritize Weapon DPS, Core Skill Tempering, Maximum Life & Armor."
                                    .to_string()
                            } else {
                                format!("Early Temper Goals: {}", early_tempers.join(" · "))
                            };
                            ui.label(RichText::new(temper_summary).font(semi(13.0)).color(BRONZE));
                            render_mercenary_details(ui, profile.mercenary.as_ref(), true);
                        });

                        // 4. Visibly Muted Endgame War Plans (`Unlocks at Level 70`)
                        theme::muted_card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 4.0;
                            theme::section_header_row(ui, "Endgame War Plans", |ui| {
                                theme::tag_badge(
                                    ui,
                                    "Unlocks at Level 70",
                                    MUTED,
                                    BG_SURFACE2,
                                    BORDER,
                                );
                            });
                            ui.label(
                                RichText::new(
                                    "The Pit, Infernal Hordes, Kurast Undercity & Boss Lairs activate once you enter Endgame · Starter (Lv 70).",
                                )
                                .font(body(12.0))
                                .color(MUTED),
                            );
                        });
                    } else {
                        // Endgame Full Mercenary Pairing
                        theme::inner_card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 4.0;
                            theme::section_label(ui, "Mercenary Pairing");
                            render_mercenary_details(ui, profile.mercenary.as_ref(), false);
                        });

                        // Endgame Active War Plans
                        theme::inner_card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 5.0;
                            theme::section_label(ui, "Active Endgame War Plans");
                            if profile.war_plan.is_empty() {
                                ui.label(
                                    RichText::new(
                                        "No specific War Plan trees attached to this milestone. Focus on The Pit (Glyphs), Infernal Hordes, and Boss Lairs.",
                                    )
                                    .font(body(12.0))
                                    .color(MUTED),
                                );
                            } else {
                                let catalog = load_embedded_catalog();
                                for entry in &profile.war_plan {
                                    let title = if !entry.display_name.trim().is_empty() {
                                        entry.display_name.trim().to_string()
                                    } else {
                                        humanize_d4_token(&entry.plan_id)
                                    };
                                    let node_summary = resolve_tree_node_summary(
                                        catalog.war_plan_tree(&entry.plan_id),
                                        &entry.selected_nodes,
                                    );
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(RichText::new(title).font(semi(13.0)).color(INK));
                                        ui.label(
                                            RichText::new(node_summary)
                                                .font(body(12.0))
                                                .color(D4_HORADRIC),
                                        );
                                    });
                                }
                            }
                        });
                    }
                });
            });
    });
}

fn render_right_column(
    ui: &mut Ui,
    panel_w: f32,
    panel_h: f32,
    profile: &ProgressionProfile,
    endgame_checklists: &std::collections::BTreeMap<
        PaperDollSlotId,
        nem_diablo4_core::SlotChecklist,
    >,
    is_leveling: bool,
    pending_cmd: &mut Option<SessionCommand>,
) {
    theme::panel_frame().show(ui, |ui| {
        let inner_w = (panel_w - 2.0).max(200.0);
        let inner_h = (panel_h - 2.0).max(200.0);
        ui.set_min_size(vec2(inner_w, inner_h));
        ui.set_max_size(vec2(inner_w, inner_h));
        ui.spacing_mut().item_spacing.y = 0.0;

        let hdr_title = if is_leveling {
            if inner_w < 420.0 {
                "Codex Aspects & Notes"
            } else {
                "Codex Aspect Priorities & Notes"
            }
        } else if inner_w < 420.0 {
            "Priority Gear & Notes"
        } else {
            "Priority Gear Jump-List & Coaching"
        };
        render_panel_header(ui, inner_w, hdr_title, |ui| {
            if theme::ghost_button(ui, "Open Paper Doll ->", 26.0, true).clicked() {
                *pending_cmd = Some(SessionCommand::SetActiveTab {
                    tab: AppTab::GearAndTrade,
                });
            }
        });

        let scroll_gutter = ui.spacing().scroll.allocated_width().ceil() + 4.0;
        ScrollArea::vertical()
            .id_salt("d4_tab1_right_scroll")
            .max_width(inner_w)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new().inner_margin(Margin::same(11)).show(ui, |ui| {
                    let body_w = (ui.available_width().floor())
                        .min((inner_w - 22.0 - scroll_gutter).floor())
                        .max(150.0);
                    ui.set_min_width(body_w);
                    ui.set_max_width(body_w);
                    ui.spacing_mut().item_spacing.y = 9.0;

                    if is_leveling {
                        theme::section_label(
                            ui,
                            "Dungeon & Early-Imprint Codex Aspects (Click to Inspect Slot)",
                        );
                        if profile.codex_aspect_priorities.is_empty() {
                            theme::inner_card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(
                                        "No Codex Aspects extracted for this stage. Check Tab 4 for slot-by-slot item targets.",
                                    )
                                    .font(body(13.0))
                                    .color(MUTED),
                                );
                            });
                        } else {
                            for aspect in &profile.codex_aspect_priorities {
                                let target_slot = PaperDollSlotId::Gear(
                                    aspect.slot_hint.unwrap_or(GearSlotId::MainHand),
                                );
                                let slot_lbl = aspect
                                    .slot_hint
                                    .map(gear_slot_label)
                                    .unwrap_or("Weapon / Armor");
                                let rank_badge = format!("#{} {slot_lbl}", aspect.priority_rank);
                                let source_badge = aspect
                                    .dungeon_source
                                    .as_deref()
                                    .filter(|s| !s.trim().is_empty())
                                    .unwrap_or("Codex / Imprint");
                                let summary = clean_aspect_summary(&aspect.effect_summary);

                                if render_clickable_jump_row(
                                    ui,
                                    body_w,
                                    &rank_badge,
                                    (D4_LEGENDARY, D4_LEGENDARY_BG, D4_LEGENDARY_BORDER),
                                    &aspect.display_name,
                                    &summary,
                                    source_badge,
                                    (D4_HORADRIC, D4_HORADRIC_BG, D4_HORADRIC_BORDER),
                                ) {
                                    *pending_cmd =
                                        Some(SessionCommand::JumpToSlot { slot: target_slot });
                                }
                            }
                        }

                        // Leveling Elixirs (+5% XP)
                        theme::inner_card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 5.0;
                            theme::section_label(ui, "Leveling Elixirs (+5% XP)");
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                                if profile.elixirs.is_empty() {
                                    for fallback in [
                                        "Elixir of Advantage (+5% XP)",
                                        "Elixir of Precision",
                                        "Reddamine Buzz (Lv 45+)",
                                    ] {
                                        theme::tag_badge(ui, fallback, INK2, BG_WELL, BORDER);
                                    }
                                } else {
                                    for elixir in &profile.elixirs {
                                        theme::tag_badge(ui, elixir, INK2, BG_WELL, BORDER);
                                    }
                                }
                            });
                        });

                        // Level 1–70 Coaching Notes
                        theme::callout_card(ui, BRAND, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            theme::section_label(ui, "Level 1–70 Coaching Notes");
                            let notes = if profile.notes.trim().is_empty() {
                                format!(
                                    "{} ({} skill-point budget, 0 Paragon): upgrade your weapon DPS frequently, unlock your Class Mechanic at Lv {}, and imprint priority Codex Aspects onto jewelry & weapons.",
                                    profile.display_name,
                                    profile.skill_point_budget,
                                    profile.class_mechanic_unlock_level.max(15)
                                )
                            } else {
                                profile.notes.trim().to_string()
                            };
                            ui.label(RichText::new(notes).font(body(13.0)).color(INK2));
                        });
                    } else {
                        // Endgame Clickable Priority Gear Jump-List -> switches directly to exact slot on Tab 4!
                        theme::section_label(
                            ui,
                            "Priority Gear Targets (Click Any Row to Jump to Tab 4 Slot)",
                        );
                        let targets = sorted_priority_gear_targets(profile);
                        if targets.is_empty() {
                            theme::inner_card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("No target gear items defined for this milestone.")
                                        .font(body(13.0))
                                        .color(MUTED),
                                );
                            });
                        } else {
                            for (slot, item) in targets {
                                let is_found = endgame_checklists
                                    .get(&slot)
                                    .is_some_and(|c| c.found);
                                let subtitle = top_item_stat_summary(item);
                                let status_lbl = if is_found { "Found" } else { "Needed" };
                                let status_colors = if is_found {
                                    (D4_HORADRIC, D4_HORADRIC_BG, D4_HORADRIC_BORDER)
                                } else {
                                    (MUTED, BG_WELL, BORDER)
                                };
                                if render_clickable_jump_row(
                                    ui,
                                    body_w,
                                    paper_doll_slot_label(slot),
                                    rarity_colors(item.rarity),
                                    &item.display_name,
                                    &subtitle,
                                    status_lbl,
                                    status_colors,
                                ) {
                                    *pending_cmd = Some(SessionCommand::JumpToSlot { slot });
                                }
                            }
                        }

                        // Elixirs & Incense
                        theme::inner_card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 5.0;
                            theme::section_label(ui, "Elixirs & Incense");
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                                if profile.elixirs.is_empty() {
                                    for fallback in [
                                        "Elixir of Advantage II",
                                        "Song of the Mountain",
                                        "Reddamine Buzz",
                                    ] {
                                        theme::tag_badge(ui, fallback, INK2, BG_WELL, BORDER);
                                    }
                                } else {
                                    for elixir in &profile.elixirs {
                                        theme::tag_badge(ui, elixir, INK2, BG_WELL, BORDER);
                                    }
                                }
                            });
                        });

                        // Endgame Coaching Notes
                        theme::callout_card(ui, BRAND, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            theme::section_label(ui, "Endgame Coaching Notes");
                            let notes = if profile.notes.trim().is_empty() {
                                format!(
                                    "{}: prioritize cap Armor & Resistances, level primary Paragon Glyphs in The Pit, then push Masterworking (0–25) and Talisman Charm sets.",
                                    format_endgame_profile_label(&profile.display_name)
                                )
                            } else {
                                profile.notes.trim().to_string()
                            };
                            ui.label(RichText::new(notes).font(body(13.0)).color(INK2));
                        });
                    }
                });
            });
    });
}

fn render_panel_header(ui: &mut Ui, inner_w: f32, title: &str, right_widget: impl FnOnce(&mut Ui)) {
    theme::panel_header_row(ui, inner_w, 12, 8, title, right_widget);
}

fn render_skill_bar(ui: &mut Ui, width: f32, entries: &[SkillBarEntry]) {
    const KEYS: [&str; 6] = ["LMB", "RMB", "1", "2", "3", "4"];
    let gap = 5.0;
    let slot_w = ((width - gap * 5.0) / 6.0).floor().max(42.0);
    let max_chars = if slot_w < 60.0 {
        7
    } else if slot_w < 78.0 {
        10
    } else {
        14
    };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (i, key) in KEYS.iter().enumerate() {
            let entry = entries
                .iter()
                .find(|e| usize::from(e.slot_index) == i)
                .or_else(|| entries.get(i));
            let skill_name = entry
                .map(|e| e.display_name.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("—");
            let is_core = i == 1;

            let (rect, resp) = ui.allocate_exact_size(vec2(slot_w, 56.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(
                rect,
                CornerRadius::same(6),
                if is_core { BRAND_BG } else { BG_WELL },
            );
            p.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0, if is_core { BRAND } else { BORDER }),
                StrokeKind::Inside,
            );
            p.text(
                pos2(rect.center().x, rect.top() + 13.0),
                Align2::CENTER_CENTER,
                *key,
                monob(12.0),
                if is_core { BRONZE } else { MUTED },
            );
            p.text(
                pos2(rect.center().x, rect.top() + 36.0),
                Align2::CENTER_CENTER,
                truncate_ellipsis(skill_name, max_chars),
                semi(12.0),
                if skill_name == "—" { MUTED } else { INK },
            );
            if skill_name != "—" {
                resp.on_hover_text(format!("{key}: {skill_name}"));
            }
        }
    });
}

fn render_mercenary_details(ui: &mut Ui, merc: Option<&MercenaryPairing>, compact: bool) {
    let Some(m) = merc else {
        ui.label(
            RichText::new("No Mercenary pairing configured in this profile.")
                .font(body(12.0))
                .color(MUTED),
        );
        return;
    };
    let catalog = load_embedded_catalog();
    let primary = if !m.primary_display_name.trim().is_empty() {
        m.primary_display_name.trim().to_string()
    } else {
        humanize_d4_token(&m.primary_mercenary_id)
    };
    let reinforce = m
        .reinforcement_display_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| {
            m.reinforcement_mercenary_id
                .as_deref()
                .map(humanize_d4_token)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "None".into());

    if compact {
        ui.label(
            RichText::new(format!("Mercenary: {primary} + Reinforce {reinforce}"))
                .font(body(12.0))
                .color(INK2),
        );
    } else {
        let nodes = resolve_tree_node_summary(
            catalog.mercenary_tree(&m.primary_mercenary_id),
            &m.selected_nodes,
        );
        ui.label(
            RichText::new(format!("Primary: {primary} ({nodes})"))
                .font(semi(13.0))
                .color(INK),
        );
        let skill_str = m
            .reinforcement_skill
            .as_deref()
            .map(humanize_d4_token)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Active Skill".into());
        ui.label(
            RichText::new(format!("Reinforcement: {reinforce} · {skill_str}"))
                .font(body(12.0))
                .color(INK2),
        );
    }
}

fn resolve_tree_node_summary(
    tree: Option<&nem_diablo4_core::CatalogSkillTree>,
    node_ids: &[String],
) -> String {
    if node_ids.is_empty() {
        return "Default".into();
    }
    if let Some(t) = tree {
        let mut names = Vec::new();
        for raw_id in node_ids {
            if let Ok(num) = raw_id.parse::<u32>()
                && let Some(node) = t.nodes.iter().find(|n| n.id == num)
                && !node.name.trim().is_empty()
                && !names.contains(&node.name)
            {
                names.push(node.name.clone());
            }
        }
        if !names.is_empty() {
            return names.into_iter().take(3).collect::<Vec<_>>().join(" -> ");
        }
    }
    format!("{} selected nodes", node_ids.len())
}

fn collect_early_tempers(profile: &ProgressionProfile) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in profile.target_items.values() {
        for temper in &item.tempered {
            let txt = nem_diablo4_core::sanitize_d4_display_text(temper.display_text.trim());
            if !txt.is_empty() && !txt.contains("{value") && seen.insert(txt.clone()) {
                out.push(txt);
                if out.len() >= 4 {
                    return out;
                }
            }
        }
    }
    out
}

fn sorted_priority_gear_targets(
    profile: &ProgressionProfile,
) -> Vec<(PaperDollSlotId, &TargetItem)> {
    let mut list: Vec<(PaperDollSlotId, &TargetItem)> = profile
        .target_items
        .iter()
        .filter(|(_, item)| !item.item_id.trim().is_empty() || !item.display_name.trim().is_empty())
        .map(|(slot, item)| (*slot, item))
        .collect();

    list.sort_by_key(|(slot, item)| {
        let rarity_pri = match item.rarity {
            ItemRarity::Mythic => 0u8,
            ItemRarity::Unique => 1,
            ItemRarity::Legendary => 2,
            ItemRarity::Rare => 3,
            ItemRarity::Magic => 4,
            ItemRarity::Normal => 5,
        };
        let slot_pri = match slot {
            PaperDollSlotId::Gear(
                GearSlotId::MainHand
                | GearSlotId::TwoHandBludgeoning
                | GearSlotId::TwoHandSlashing
                | GearSlotId::Ranged
                | GearSlotId::DualWieldMain,
            ) => 0u8,
            PaperDollSlotId::Gear(GearSlotId::Amulet) => 1,
            PaperDollSlotId::Gear(GearSlotId::Helm | GearSlotId::Ring1 | GearSlotId::Ring2) => 2,
            PaperDollSlotId::Gear(_) => 3,
            PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal) => 4,
            PaperDollSlotId::Talisman(_) => 5,
        };
        (rarity_pri, slot_pri, *slot)
    });
    list
}

fn top_item_stat_summary(item: &TargetItem) -> String {
    if let Some(ga) = item.explicits.iter().find(|a| a.is_greater_affix) {
        let clean = nem_diablo4_core::sanitize_d4_display_text(&ga.display_text);
        if !clean.is_empty() {
            return format!("* {clean}");
        }
    }
    if let Some(aspect) = &item.aspect
        && !aspect.display_name.trim().is_empty()
    {
        return nem_diablo4_core::sanitize_d4_display_text(&aspect.display_name);
    }
    if let Some(first) = item
        .explicits
        .iter()
        .map(|a| nem_diablo4_core::sanitize_d4_display_text(&a.display_text))
        .find(|s| !s.is_empty() && !s.contains("{value"))
    {
        return first;
    }
    if item.item_power > 0 {
        format!("iPwr {} · {}", item.item_power, item.base_type)
    } else {
        item.base_type.clone()
    }
}

#[allow(clippy::too_many_arguments)]
fn render_clickable_jump_row(
    ui: &mut Ui,
    width: f32,
    left_badge: &str,
    left_badge_colors: (Color32, Color32, Color32),
    title: &str,
    subtitle: &str,
    right_badge: &str,
    right_badge_colors: (Color32, Color32, Color32),
) -> bool {
    let resp = Frame::new()
        .fill(BG_SURFACE2)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(9, 7))
        .show(ui, |ui| {
            let inner_w = (width - 18.0).max(160.0);
            ui.set_min_width(inner_w);
            ui.set_max_width(inner_w);
            ui.spacing_mut().item_spacing.y = 3.0;

            ui.allocate_ui_with_layout(
                vec2(inner_w, 22.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    theme::tag_badge(
                        ui,
                        right_badge,
                        right_badge_colors.0,
                        right_badge_colors.1,
                        right_badge_colors.2,
                    );
                    let rem_w = ui.available_width().max(40.0);
                    ui.allocate_ui_with_layout(
                        vec2(rem_w, 22.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_max_width(rem_w);
                            ui.spacing_mut().item_spacing.x = 6.0;
                            theme::tag_badge(
                                ui,
                                left_badge,
                                left_badge_colors.0,
                                left_badge_colors.1,
                                left_badge_colors.2,
                            );
                            ui.add(
                                egui::Label::new(RichText::new(title).font(semi(13.0)).color(INK))
                                    .truncate(),
                            );
                        },
                    );
                },
            );

            if !subtitle.trim().is_empty() {
                let sub_col = if subtitle.starts_with("* ") {
                    D4_GREATER_AFFIX
                } else {
                    INK2
                };
                ui.label(RichText::new(subtitle).font(body(12.0)).color(sub_col));
            }
        })
        .response;

    let interact = ui.interact(
        resp.rect,
        ui.scope_id().with(left_badge).with(title),
        Sense::click(),
    );
    if interact.hovered() {
        ui.painter().rect_stroke(
            resp.rect,
            CornerRadius::same(7),
            Stroke::new(1.0, BRAND),
            StrokeKind::Inside,
        );
    }
    interact
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("Click to inspect {title} on Tab 4 (Gear & Trade)"))
        .clicked()
}
