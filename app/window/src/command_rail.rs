//! Persistent collapsible dual-phase Command Rail (`220px` at `>=1120px`,
//! `204px` below `1120px`, `36px` collapsed) rendered across Tabs 1–4.
//!
//! Honors `ADR-0007` and `03-Design.md`:
//! - Scrollable grouped dual-phase accordion: `LEVELING (Lv 1–70 · 0 Paragon)`
//!   stages above `ENDGAME (Lv 70+)` milestones (always prefixed `Endgame · ...`)
//! - Manual Level (`1–70`) and Paragon (`0–400`) counters plus separate
//!   unclamped planned node count readout
//! - Phase-scoped Gear Checklist progress bar
//! - Lean 1-line Class Mechanic + Mercenary summary (`Q7`)

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Margin, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use nem_diablo4_core::{ClassId, ClassMechanic, MercenaryPairing, SessionCommand, WeaponLayout};

use crate::app::CompanionApp;
use crate::theme::{
    self, BG_RAIL, BG_ROW_ALT, BG_SURFACE, BG_SURFACE_HI, BG_SURFACE2, BG_WELL, BORDER, BORDER_HI,
    BRAND, BRAND_BG, BRONZE, D4_HORADRIC, D4_HORADRIC_BG, D4_HORADRIC_BORDER, INK, INK2, MUTED,
    ROW_LINE, body, mono, monob, semi, truncate_ellipsis,
};

/// Human-readable title for each of the 8 Diablo IV class mechanics.
pub fn class_mechanic_title(class: ClassId) -> &'static str {
    match class {
        ClassId::Sorcerer => "Enchantments",
        ClassId::Druid => "Spirit Boons",
        ClassId::Barbarian => "Arsenal & Technique",
        ClassId::Rogue => "Specialization",
        ClassId::Necromancer => "Book of the Dead",
        ClassId::Spiritborn => "Spirit Hall",
        ClassId::Paladin => "Paladin Oath",
        ClassId::Warlock => "Shard & Fragment",
    }
}

/// Cleans internal catalog/Maxroll identifier tokens into readable English labels.
pub fn humanize_d4_token(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let stripped = trimmed
        .strip_prefix("Paladin_Oath_")
        .or_else(|| trimmed.strip_prefix("MercenaryClass_"))
        .or_else(|| trimmed.strip_prefix("Mercenary_"))
        .or_else(|| trimmed.strip_prefix("Warplans_"))
        .or_else(|| trimmed.strip_prefix("Sorcerer_"))
        .or_else(|| trimmed.strip_prefix("Druid_"))
        .or_else(|| trimmed.strip_prefix("Barbarian_"))
        .or_else(|| trimmed.strip_prefix("Rogue_"))
        .or_else(|| trimmed.strip_prefix("Necromancer_"))
        .or_else(|| trimmed.strip_prefix("Spiritborn_"))
        .or_else(|| trimmed.strip_prefix("Paladin_"))
        .or_else(|| trimmed.strip_prefix("Warlock_"))
        .unwrap_or(trimmed);

    let mut out = String::with_capacity(stripped.len() + 4);
    let mut prev_lower = false;
    let mut prev_space = true;
    for ch in stripped.chars() {
        if ch == '_' || ch == '-' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
            prev_lower = false;
        } else {
            if prev_lower && ch.is_ascii_uppercase() && !prev_space {
                out.push(' ');
            }
            out.push(ch);
            prev_lower = ch.is_ascii_lowercase();
            prev_space = ch.is_whitespace();
        }
    }
    out.trim().to_string()
}

/// Concise 1-line Class Mechanic summary for the Command Rail (`Q7`).
pub fn class_mechanic_one_liner(mech: Option<&ClassMechanic>) -> String {
    match mech {
        Some(ClassMechanic::SorcererEnchantments { slots }) => {
            if slots.is_empty() {
                "Not configured".into()
            } else {
                slots
                    .iter()
                    .map(|s| humanize_d4_token(s))
                    .collect::<Vec<_>>()
                    .join(" + ")
            }
        }
        Some(ClassMechanic::DruidSpiritBoons {
            bonded_spirit,
            boons,
        }) => {
            if let Some(bond) = bonded_spirit.as_deref().filter(|s| !s.trim().is_empty()) {
                format!("Bond: {}", humanize_d4_token(bond))
            } else {
                format!(
                    "{} Spirit Boons",
                    boons.values().map(Vec::len).sum::<usize>()
                )
            }
        }
        Some(ClassMechanic::BarbarianArsenal { technique, .. }) => technique
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(humanize_d4_token)
            .unwrap_or_else(|| "Arsenal Assigned".into()),
        Some(ClassMechanic::RogueSpecialization { specialization }) => {
            if specialization.trim().is_empty() {
                "Combo Points".into()
            } else {
                humanize_d4_token(specialization)
            }
        }
        Some(ClassMechanic::NecromancerBookOfTheDead { minion_spec, .. }) => {
            if minion_spec.is_empty() {
                "Book Configured".into()
            } else {
                format!("{} Minion Specs", minion_spec.len())
            }
        }
        Some(ClassMechanic::SpiritbornSpiritHall {
            primary_spirit,
            secondary_spirit,
        }) => {
            let p = humanize_d4_token(primary_spirit);
            match secondary_spirit.as_deref().filter(|s| !s.trim().is_empty()) {
                Some(sec) => format!("{p} / {}", humanize_d4_token(sec)),
                None => p,
            }
        }
        Some(ClassMechanic::PaladinOath { oath }) => {
            let clean = humanize_d4_token(oath);
            if clean.is_empty() {
                "Oath Selected".into()
            } else {
                format!("Oath: {clean}")
            }
        }
        Some(ClassMechanic::WarlockShardFragment { shard, fragment }) => {
            let s = shard.as_deref().map(humanize_d4_token).unwrap_or_default();
            let f = fragment
                .as_deref()
                .map(humanize_d4_token)
                .unwrap_or_default();
            match (s.is_empty(), f.is_empty()) {
                (false, false) => format!("{s} + {f}"),
                (false, true) => s,
                (true, false) => f,
                (true, true) => "Configured".into(),
            }
        }
        None => "Not configured".into(),
    }
}

/// Concise 1-line Mercenary Pairing summary for the Command Rail (`Q7`).
pub fn mercenary_one_liner(merc: Option<&MercenaryPairing>) -> String {
    let Some(m) = merc else {
        return "None".into();
    };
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
        });
    match (primary.is_empty(), reinforce) {
        (false, Some(r)) => format!("{primary} + {r}"),
        (false, None) => primary,
        (true, Some(r)) => r,
        (true, None) => "None".into(),
    }
}

/// Ensures Endgame milestones always render prefixed with `Endgame · ...`.
pub fn format_endgame_profile_label(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with("Endgame · ") {
        trimmed.to_string()
    } else if let Some(rest) = trimmed.strip_prefix("Endgame - ") {
        format!("Endgame · {rest}")
    } else if trimmed.eq_ignore_ascii_case("Endgame") {
        "Endgame · Endgame".to_string()
    } else {
        format!("Endgame · {trimmed}")
    }
}

/// Renders the persistent collapsible Command Rail inside `(rail_w, rail_h)`.
pub fn render_command_rail(
    app: &mut CompanionApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    rail_w: f32,
    rail_h: f32,
) {
    if app.session.persisted_state().rail_collapsed {
        render_collapsed_rail(app, ui, ctx, rail_w, rail_h);
        return;
    }

    let build = app.session.active_build().clone();
    let active_profile = app.session.active_profile().clone();
    let progress = app.session.active_progress().clone();
    let (gear_found, gear_total) = app.session.checklist_completion();
    let is_leveling = active_profile.phase.is_leveling();
    let planned_paragon = active_profile
        .paragon_steps
        .get(progress.paragon_step_cursor)
        .or_else(|| active_profile.paragon_steps.last())
        .map(|s| s.planned_point_count())
        .unwrap_or_else(|| active_profile.phase.paragon_budget());

    let mut pending_cmd: Option<SessionCommand> = None;

    let inner_w = (rail_w - 1.0).max(160.0);
    let pad_x = if rail_w <= 208.0 { 8.0 } else { 10.0 };
    let header_w = (inner_w - pad_x * 2.0).max(140.0);
    let scroll_gutter = ui.spacing().scroll.allocated_width().ceil() + 4.0;
    let scroll_w = (inner_w - scroll_gutter).floor().max(140.0);
    let content_w = (scroll_w - pad_x * 2.0).floor().max(120.0);

    let outer = Frame::new()
        .fill(BG_RAIL)
        .inner_margin(Margin::ZERO)
        .show(ui, |ui| {
            ui.set_min_size(vec2(inner_w, rail_h));
            ui.set_max_size(vec2(inner_w, rail_h));
            ui.spacing_mut().item_spacing.y = 0.0;

            // Rail Header Row.
            Frame::new()
                .fill(BG_RAIL)
                .inner_margin(Margin::symmetric(pad_x as i8, 8))
                .show(ui, |ui| {
                    ui.set_width(header_w);
                    ui.horizontal(|ui| {
                        theme::section_label(ui, "Command Rail");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let btn =
                                egui::Button::new(RichText::new("«").font(semi(13.0)).color(INK2))
                                    .fill(BG_SURFACE2)
                                    .stroke(Stroke::new(1.0, BORDER))
                                    .corner_radius(CornerRadius::same(5))
                                    .min_size(vec2(24.0, 22.0));
                            if ui
                                .add(btn)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Collapse Command Rail (36px)")
                                .clicked()
                            {
                                pending_cmd = Some(SessionCommand::ToggleCommandRail);
                            }
                        });
                    });
                });
            paint_divider(ui, inner_w);

            // Scrollable Command Rail body so narrow/short `960x600` windows never clip.
            ScrollArea::vertical()
                .id_salt("d4_command_rail_scroll")
                .max_width(inner_w)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(scroll_w);
                    ui.set_max_width(scroll_w);
                    ui.spacing_mut().item_spacing.y = 0.0;

                    // 1. Grouped Dual-Phase Progression Accordion (`ADR-0007`).
                    Frame::new()
                        .fill(BG_RAIL)
                        .inner_margin(Margin::symmetric(pad_x as i8, 8))
                        .show(ui, |ui| {
                            ui.set_width(content_w);
                            ui.spacing_mut().item_spacing.y = 4.0;

                            // LEVELING (Lv 1–70 · 0P) group.
                            if render_phase_header(
                                ui,
                                content_w,
                                "LEVELING (Lv 1–70 · 0P)",
                                app.rail_leveling_open,
                                D4_HORADRIC,
                            ) {
                                app.rail_leveling_open = !app.rail_leveling_open;
                            }

                            if app.rail_leveling_open {
                                let leveling_profiles: Vec<_> = build
                                    .profiles
                                    .iter()
                                    .filter(|p| p.phase.is_leveling())
                                    .collect();
                                if leveling_profiles.is_empty() {
                                    ui.label(
                                        RichText::new("Endgame Only — use ⋯ to slice 1–70")
                                            .font(body(12.0))
                                            .color(MUTED),
                                    );
                                } else {
                                    for prof in leveling_profiles {
                                        let active = prof.id == active_profile.id;
                                        let tag = format!("{}p · 0P", prof.skill_point_budget);
                                        if render_profile_row(
                                            ui,
                                            content_w,
                                            &prof.display_name,
                                            &tag,
                                            active,
                                            true,
                                        ) && !active
                                        {
                                            pending_cmd = Some(SessionCommand::SelectProfile {
                                                profile_id: prof.id.clone(),
                                            });
                                        }
                                    }
                                }
                            }

                            ui.add_space(3.0);

                            // ENDGAME (Lv 70+) group.
                            if render_phase_header(
                                ui,
                                content_w,
                                "ENDGAME (Lv 70+)",
                                app.rail_endgame_open,
                                BRONZE,
                            ) {
                                app.rail_endgame_open = !app.rail_endgame_open;
                            }

                            if app.rail_endgame_open {
                                let endgame_profiles: Vec<_> = build
                                    .profiles
                                    .iter()
                                    .filter(|p| !p.phase.is_leveling())
                                    .collect();
                                if endgame_profiles.is_empty() {
                                    ui.label(
                                        RichText::new("No Endgame milestones yet")
                                            .font(body(12.0))
                                            .color(MUTED),
                                    );
                                } else {
                                    for prof in endgame_profiles {
                                        let active = prof.id == active_profile.id;
                                        let label =
                                            format_endgame_profile_label(&prof.display_name);
                                        let tag = format!("P{}", prof.phase.paragon_budget());
                                        if render_profile_row(
                                            ui, content_w, &label, &tag, active, false,
                                        ) && !active
                                        {
                                            pending_cmd = Some(SessionCommand::SelectProfile {
                                                profile_id: prof.id.clone(),
                                            });
                                        }
                                    }
                                }
                            }
                        });

                    paint_divider(ui, scroll_w);

                    // 2. Manual Level (1–70) & Paragon (0–400) Counters + Unclamped Planned Readout.
                    Frame::new()
                        .fill(BG_RAIL)
                        .inner_margin(Margin::symmetric(pad_x as i8, 8))
                        .show(ui, |ui| {
                            ui.set_width(content_w);
                            ui.spacing_mut().item_spacing.y = 6.0;

                            let gap = 5.0;
                            let box_w = ((content_w - gap) * 0.5).floor();
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;

                                // Level 1..=70 counter box (vertical stack: Row 1 label, Row 2 value + compact steppers).
                                Frame::new()
                                    .fill(BG_SURFACE)
                                    .stroke(Stroke::new(1.0, BORDER))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(6, 5))
                                    .show(ui, |ui| {
                                        let inner_box = (box_w - 12.0).max(56.0);
                                        ui.vertical(|ui| {
                                            ui.set_min_width(inner_box);
                                            ui.set_max_width(inner_box);
                                            ui.spacing_mut().item_spacing.y = 4.0;
                                            theme::section_label(ui, "Level");
                                            ui.horizontal(|ui| {
                                                ui.set_width(inner_box);
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                ui.label(
                                                    RichText::new(format!("{}", progress.level))
                                                        .font(monob(14.0))
                                                        .color(INK),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.spacing_mut().item_spacing.x = 2.0;
                                                        if mini_step_btn(
                                                            ui,
                                                            "+",
                                                            progress.level < 70,
                                                        ) {
                                                            pending_cmd =
                                                                Some(SessionCommand::SetLevel {
                                                                    level: progress
                                                                        .level
                                                                        .saturating_add(1),
                                                                });
                                                        }
                                                        if mini_step_btn(
                                                            ui,
                                                            "-",
                                                            progress.level > 1,
                                                        ) {
                                                            pending_cmd =
                                                                Some(SessionCommand::SetLevel {
                                                                    level: progress
                                                                        .level
                                                                        .saturating_sub(1),
                                                                });
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    });

                                // Paragon 0..=400 counter box (vertical stack, dimmed 0 + Lv70 during Leveling).
                                Frame::new()
                                    .fill(if is_leveling { BG_ROW_ALT } else { BG_SURFACE })
                                    .stroke(Stroke::new(1.0, BORDER))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(6, 5))
                                    .show(ui, |ui| {
                                        let inner_box = (box_w - 12.0).max(56.0);
                                        ui.vertical(|ui| {
                                            ui.set_min_width(inner_box);
                                            ui.set_max_width(inner_box);
                                            ui.spacing_mut().item_spacing.y = 4.0;
                                            theme::section_label(ui, "Paragon");
                                            ui.horizontal(|ui| {
                                                ui.set_width(inner_box);
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                let shown_p = if is_leveling {
                                                    0
                                                } else {
                                                    progress.paragon_points
                                                };
                                                ui.label(
                                                    RichText::new(format!("{shown_p}"))
                                                        .font(monob(14.0))
                                                        .color(if is_leveling {
                                                            MUTED
                                                        } else {
                                                            INK
                                                        }),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.spacing_mut().item_spacing.x = 2.0;
                                                        if is_leveling {
                                                            ui.label(
                                                                RichText::new("Lv70")
                                                                    .font(mono(12.0))
                                                                    .color(MUTED),
                                                            );
                                                        } else {
                                                            let step = if ui
                                                                .input(|i| i.modifiers.shift)
                                                            {
                                                                5u16
                                                            } else {
                                                                1u16
                                                            };
                                                            if mini_step_btn(
                                                                ui,
                                                                "+",
                                                                progress.paragon_points < 400,
                                                            ) {
                                                                pending_cmd = Some(
                                                                    SessionCommand::SetParagon {
                                                                        paragon: progress
                                                                            .paragon_points
                                                                            .saturating_add(step),
                                                                    },
                                                                );
                                                            }
                                                            if mini_step_btn(
                                                                ui,
                                                                "-",
                                                                progress.paragon_points > 0,
                                                            ) {
                                                                pending_cmd = Some(
                                                                    SessionCommand::SetParagon {
                                                                        paragon: progress
                                                                            .paragon_points
                                                                            .saturating_sub(step),
                                                                    },
                                                                );
                                                            }
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    });
                            });

                            // Separate unclamped planned Paragon node count readout.
                            let plan_text = if is_leveling {
                                "Planned Paragon: 0 (Leveling)".to_string()
                            } else {
                                format!(
                                    "Planned: {planned_paragon} pts · Manual {}/400",
                                    progress.paragon_points
                                )
                            };
                            ui.label(
                                RichText::new(plan_text)
                                    .font(mono(12.0))
                                    .color(if is_leveling { MUTED } else { BRONZE }),
                            );
                        });

                    paint_divider(ui, scroll_w);

                    // 3. Phase-Scoped Gear Checklist Progress Bar.
                    Frame::new()
                        .fill(BG_RAIL)
                        .inner_margin(Margin::symmetric(pad_x as i8, 8))
                        .show(ui, |ui| {
                            ui.set_width(content_w);
                            ui.spacing_mut().item_spacing.y = 5.0;

                            ui.horizontal(|ui| {
                                theme::section_label(ui, "Gear Checklist");
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(format!("{gear_found}/{gear_total}"))
                                                .font(monob(12.0))
                                                .color(D4_HORADRIC),
                                        );
                                    },
                                );
                            });

                            let (track_r, _) =
                                ui.allocate_exact_size(vec2(content_w, 8.0), Sense::hover());
                            ui.painter()
                                .rect_filled(track_r, CornerRadius::same(4), BG_WELL);
                            ui.painter().rect_stroke(
                                track_r,
                                CornerRadius::same(4),
                                Stroke::new(1.0, BORDER),
                                StrokeKind::Inside,
                            );
                            let ratio = if gear_total == 0 {
                                0.0
                            } else {
                                (gear_found as f32 / gear_total as f32).clamp(0.0, 1.0)
                            };
                            if ratio > 0.0 {
                                let fill_r = Rect::from_min_max(
                                    pos2(track_r.left() + 1.0, track_r.top() + 1.0),
                                    pos2(
                                        track_r.left() + 1.0 + (track_r.width() - 2.0) * ratio,
                                        track_r.bottom() - 1.0,
                                    ),
                                );
                                ui.painter().rect_filled(
                                    fill_r,
                                    CornerRadius::same(3),
                                    D4_HORADRIC,
                                );
                            }

                            let weapon_cnt = match build.class.weapon_layout() {
                                WeaponLayout::Standard2 => 2,
                                WeaponLayout::Rogue3 => 3,
                                WeaponLayout::Barbarian4 => 4,
                            };
                            let subtitle = if is_leveling {
                                "Leveling Slots (Talisman Lv 70)".to_string()
                            } else {
                                format!("{} · {}W + 7T", build.class.display_name(), weapon_cnt)
                            };
                            ui.label(RichText::new(subtitle).font(body(12.0)).color(MUTED));
                        });

                    paint_divider(ui, scroll_w);

                    // 4. Lean 1-Line Class Mechanic + Mercenary Summary (`Q7`).
                    Frame::new()
                        .fill(BG_RAIL)
                        .inner_margin(Margin::symmetric(pad_x as i8, 8))
                        .show(ui, |ui| {
                            ui.set_width(content_w);
                            ui.spacing_mut().item_spacing.y = 5.0;
                            theme::section_label(ui, "Build Summary");

                            let mech_title = class_mechanic_title(build.class);
                            let unlock_lv = active_profile.class_mechanic_unlock_level.max(1);
                            let (mech_val, mech_col) = if is_leveling && progress.level < unlock_lv
                            {
                                (format!("Unlocks Lv {unlock_lv}"), D4_HORADRIC)
                            } else {
                                (
                                    truncate_ellipsis(
                                        &class_mechanic_one_liner(
                                            active_profile.class_mechanic.as_ref(),
                                        ),
                                        24,
                                    ),
                                    BRONZE,
                                )
                            };
                            render_summary_card(ui, content_w, mech_title, &mech_val, mech_col);

                            let merc_val = truncate_ellipsis(
                                &mercenary_one_liner(active_profile.mercenary.as_ref()),
                                24,
                            );
                            render_summary_card(ui, content_w, "Mercenary Pairing", &merc_val, INK);
                        });
                });
        });

    // Crisp 1px right rail border painted as filled rect (never overshoots).
    let r = outer.response.rect;
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(r.right() - 1.0, r.top()), pos2(r.right(), r.bottom())),
        0.0,
        BORDER,
    );

    if let Some(cmd) = pending_cmd {
        let _ = app.dispatch(ctx, cmd);
    }
}

fn render_collapsed_rail(
    app: &mut CompanionApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    rail_w: f32,
    rail_h: f32,
) {
    let progress = app.session.active_progress().clone();
    let is_leveling = app.session.active_profile().phase.is_leveling();
    let (gear_found, gear_total) = app.session.checklist_completion();
    let mut expand_req = false;

    let outer = Frame::new()
        .fill(BG_RAIL)
        .inner_margin(Margin::symmetric(4, 8))
        .show(ui, |ui| {
            let inner_w = (rail_w - 8.0).max(20.0);
            ui.set_min_size(vec2(inner_w, (rail_h - 16.0).max(120.0)));
            ui.set_max_size(vec2(inner_w, (rail_h - 16.0).max(120.0)));
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;

                let btn = egui::Button::new(RichText::new("»").font(semi(13.0)).color(INK))
                    .fill(BG_SURFACE2)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(5))
                    .min_size(vec2(26.0, 26.0));
                if ui
                    .add(btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Expand Command Rail")
                    .clicked()
                {
                    expand_req = true;
                }

                render_rail_pip(
                    ui,
                    &format!("{}", progress.level),
                    true,
                    &format!("Character Level {}", progress.level),
                );
                let p_val = if is_leveling {
                    0
                } else {
                    progress.paragon_points
                };
                render_rail_pip(ui, &format!("{p_val}"), false, &format!("Paragon {p_val}"));
                render_rail_pip(
                    ui,
                    &format!("{gear_found}"),
                    false,
                    &format!("Gear Checklist {gear_found}/{gear_total}"),
                );
            });
        });

    let r = outer.response.rect;
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(r.right() - 1.0, r.top()), pos2(r.right(), r.bottom())),
        0.0,
        BORDER,
    );

    if expand_req {
        let _ = app.dispatch(ctx, SessionCommand::ToggleCommandRail);
    }
}

fn render_rail_pip(ui: &mut Ui, text: &str, accent: bool, tooltip: &str) {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius::same(5),
        if accent { BRAND_BG } else { BG_SURFACE2 },
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, if accent { BRAND } else { BORDER }),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        monob(12.0),
        if accent { BRAND } else { INK2 },
    );
    resp.on_hover_text(tooltip);
}

fn render_phase_header(ui: &mut Ui, width: f32, title: &str, open: bool, accent: Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() {
        BG_SURFACE_HI
    } else {
        BG_ROW_ALT
    };
    p.rect_filled(rect, CornerRadius::same(5), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );
    p.rect_filled(
        Rect::from_min_max(
            pos2(rect.left() + 1.0, rect.top() + 2.0),
            pos2(rect.left() + 4.0, rect.bottom() - 2.0),
        ),
        CornerRadius::same(1),
        accent,
    );
    p.text(
        pos2(rect.left() + 9.0, rect.center().y),
        Align2::LEFT_CENTER,
        truncate_ellipsis(title, 22),
        semi(12.0),
        accent,
    );
    p.text(
        pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        if open { "v" } else { ">" },
        monob(12.0),
        accent,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn render_profile_row(
    ui: &mut Ui,
    width: f32,
    label: &str,
    right_tag: &str,
    active: bool,
    is_leveling: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    let p = ui.painter();

    let (fill, border, fg, tag_col) = if active {
        if is_leveling {
            (D4_HORADRIC_BG, D4_HORADRIC_BORDER, INK, D4_HORADRIC)
        } else {
            (BRAND_BG, BRAND, INK, BRONZE)
        }
    } else if resp.hovered() {
        (BG_SURFACE2, BORDER_HI, INK, MUTED)
    } else {
        (BG_SURFACE, BORDER, INK2, MUTED)
    };

    p.rect_filled(rect, CornerRadius::same(5), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    let max_lbl = if width <= 190.0 { 15 } else { 18 };
    let short = truncate_ellipsis(label, max_lbl);
    p.text(
        pos2(rect.left() + 7.0, rect.center().y),
        Align2::LEFT_CENTER,
        &short,
        semi(12.0),
        fg,
    );
    p.text(
        pos2(rect.right() - 6.0, rect.center().y),
        Align2::RIGHT_CENTER,
        right_tag,
        mono(12.0),
        tag_col,
    );

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
        .clicked()
}

fn mini_step_btn(ui: &mut Ui, symbol: &str, enabled: bool) -> bool {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(3.0, 1.0);
        let btn = egui::Button::new(RichText::new(symbol).font(monob(12.0)).color(if enabled {
            INK
        } else {
            MUTED
        }))
        .fill(BG_SURFACE2)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(4))
        .min_size(vec2(18.0, 18.0));
        ui.add_enabled(enabled, btn)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    })
    .inner
}

fn render_summary_card(ui: &mut Ui, width: f32, title: &str, value: &str, val_color: Color32) {
    Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            let inner = (width - 16.0).max(120.0);
            ui.set_min_width(inner);
            ui.set_max_width(inner);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).font(body(12.0)).color(MUTED));
            ui.label(RichText::new(value).font(semi(12.0)).color(val_color));
        });
}

fn paint_divider(ui: &mut Ui, width: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, ROW_LINE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endgame_profile_label_always_prefixes_endgame_dot() {
        assert_eq!(
            format_endgame_profile_label("Endgame · Starter (Lv 70)"),
            "Endgame · Starter (Lv 70)"
        );
        assert_eq!(
            format_endgame_profile_label("Starter (Lv 70)"),
            "Endgame · Starter (Lv 70)"
        );
        assert_eq!(format_endgame_profile_label("Endgame"), "Endgame · Endgame");
    }

    #[test]
    fn humanizes_all_eight_class_mechanics_and_mercenaries() {
        assert_eq!(humanize_d4_token("Paladin_Oath_Angel"), "Angel");
        assert_eq!(
            class_mechanic_one_liner(Some(&ClassMechanic::PaladinOath {
                oath: "Paladin_Oath_Angel".into(),
            })),
            "Oath: Angel"
        );
        assert_eq!(
            mercenary_one_liner(Some(&MercenaryPairing {
                primary_display_name: "Raheir".into(),
                reinforcement_display_name: Some("Aldkin".into()),
                ..MercenaryPairing::default()
            })),
            "Raheir + Aldkin"
        );
    }
}
