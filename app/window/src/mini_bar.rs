//! Always-on-Top Compact Mini-Bar (`540x46` default) for single-monitor play.
//!
//! Displays:
//! - Locked `S3` icon badge
//! - Active **Progression Profile**
//! - Manual **Level** (`1–70`) and **Paragon** (`0–400`, muted `0P` during Leveling) counters
//! - Next **Skill** or **Paragon** cue (single-NEXT contract)
//! - 1-click **Loot Filter** copy button
//! - `Expand` button returning to Full window mode
//!
//! All mutations route strictly through `CompanionSession::apply` / `SessionEffect`.

use eframe::egui::{
    self, Align2, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use nem_diablo4_core::{AppTab, LootFilterPreset, SessionCommand, load_embedded_catalog};

use crate::app::CompanionApp;
use crate::theme::{
    self, BG_RAIL, BG_SURFACE_HI, BG_SURFACE2, BG_WELL, BORDER, BORDER_HI, BRAND, BRAND_BG,
    D4_HORADRIC, D4_HORADRIC_BG, D4_HORADRIC_BORDER, INK, INK2, MUTED, mono, semi,
    truncate_ellipsis,
};
use crate::window_mode::WindowMode;

/// Resolves the concise next Skill or Paragon cue for the Mini-Bar.
pub fn resolve_minibar_next_cue(app: &CompanionApp) -> (String, String, AppTab) {
    let catalog = load_embedded_catalog();
    let profile = app.session.active_profile();
    let is_leveling = profile.phase.is_leveling();

    if is_leveling {
        if let Some(next_skill) = app.session.next_skill_node() {
            let skill_name = catalog
                .class_skill_tree(app.session.active_build().class)
                .and_then(|t| {
                    t.nodes
                        .iter()
                        .find(|n| n.id.to_string() == next_skill.node_id)
                })
                .map(|n| n.name.clone())
                .unwrap_or_else(|| next_skill.node_id.clone());
            return (
                format!("NEXT: {skill_name}"),
                format!(
                    "Next Skill Point (#{}, rank {}): {skill_name} — click to expand Skill Tree",
                    next_skill.point_index + 1,
                    next_skill.target_rank
                ),
                AppTab::SkillTree,
            );
        }
        return (
            "Skills Done".to_string(),
            "All skill points in this Leveling Stage are allocated.".to_string(),
            AppTab::SkillTree,
        );
    }

    if let Some(next_paragon) = app.session.next_paragon_target(catalog) {
        let node_label = catalog
            .paragon_board(&next_paragon.board_id)
            .and_then(|b| {
                b.node_at(next_paragon.row, next_paragon.col)
                    .and_then(|nid| catalog.paragon_node(nid))
                    .map(|n| n.name.clone())
            })
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("({}, {})", next_paragon.row, next_paragon.col));
        return (
            format!("NEXT: {node_label}"),
            format!(
                "Next Paragon Node on {}: {node_label} ({}, {}) — click to expand Paragon",
                next_paragon.board_id, next_paragon.row, next_paragon.col
            ),
            AppTab::Paragon,
        );
    }

    if let Some(next_skill) = app.session.next_skill_node() {
        let skill_name = catalog
            .class_skill_tree(app.session.active_build().class)
            .and_then(|t| {
                t.nodes
                    .iter()
                    .find(|n| n.id.to_string() == next_skill.node_id)
            })
            .map(|n| n.name.clone())
            .unwrap_or_else(|| next_skill.node_id.clone());
        return (
            format!("NEXT: {skill_name}"),
            format!("Next Skill Point: {skill_name}"),
            AppTab::SkillTree,
        );
    }

    (
        "Step Done".to_string(),
        "Active Endgame Skill & Paragon steps are complete.".to_string(),
        AppTab::Paragon,
    )
}

/// Resolves the active Loot Filter preset for the Mini-Bar's 1-click copy action.
pub fn resolve_minibar_loot_filter(app: &CompanionApp) -> Option<LootFilterPreset> {
    let build = app.session.active_build();
    let custom = &app.session.persisted_state().custom_loot_filters;
    if let Some(sel_id) = &app.gear_trade_ui.selected_filter_id {
        if let Some(p) = build.loot_filters.iter().find(|f| &f.id == sel_id) {
            return Some(p.clone());
        }
        if let Some(p) = custom.iter().find(|f| &f.id == sel_id) {
            return Some(p.clone());
        }
    }
    build
        .loot_filters
        .first()
        .cloned()
        .or_else(|| custom.first().cloned())
}

/// Renders the single-row Always-on-Top Compact Mini-Bar (`540x46` default).
pub fn render_mini_bar(app: &mut CompanionApp, ui: &mut Ui, ctx: &egui::Context) {
    let total_w = ui.available_width().floor().max(480.0);
    let total_h = ui.available_height().floor().max(42.0);

    let build_name = app.session.active_build().name.clone();
    let profile_name = app.session.active_profile().display_name.clone();
    let is_leveling = app.session.active_profile().phase.is_leveling();
    let level = app.session.active_progress().level;
    let paragon = app.session.active_progress().paragon_points;

    let (cue_text, cue_tip, cue_tab) = resolve_minibar_next_cue(app);
    let active_filter = resolve_minibar_loot_filter(app);

    let mut pending_cmd: Option<SessionCommand> = None;
    let mut expand_to_tab: Option<AppTab> = None;
    let mut expand_req = false;

    let (bar_rect, _) = ui.allocate_exact_size(vec2(total_w, total_h), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(bar_rect, 0.0, BG_RAIL);
    painter.rect_filled(
        Rect::from_min_max(
            pos2(bar_rect.left(), bar_rect.bottom() - 1.0),
            pos2(bar_rect.right(), bar_rect.bottom()),
        ),
        0.0,
        BORDER,
    );

    let inner_rect = Rect::from_min_max(
        pos2(bar_rect.left() + 6.0, bar_rect.top()),
        pos2(bar_rect.right() - 6.0, bar_rect.bottom() - 1.0),
    );

    ui.scope_builder(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
        ui.set_clip_rect(bar_rect.intersect(ui.clip_rect()));
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            // 1. Compact 24x24 locked S3 icon badge.
            if app.brand_icon_tex.is_none() {
                app.brand_icon_tex = theme::load_brand_icon_texture(ctx);
            }
            let icon_size = vec2(24.0, 24.0);
            if let Some(tex) = &app.brand_icon_tex {
                let img = egui::Image::new((tex.id(), icon_size))
                    .corner_radius(CornerRadius::same(5))
                    .fit_to_exact_size(icon_size);
                ui.add(img).on_hover_text(&build_name);
            } else {
                let (r, resp) = ui.allocate_exact_size(icon_size, Sense::hover());
                ui.painter()
                    .rect_filled(r, CornerRadius::same(5), theme::ICON_HELLFIRE_CRIMSON);
                resp.on_hover_text(&build_name);
            }

            // 2. Active Progression Profile pill (fixed compact width so 540px never overflows).
            let short_profile = compact_profile_label(&profile_name);
            let prof_w = 72.0;
            let (prof_rect, prof_resp) = ui.allocate_exact_size(vec2(prof_w, 28.0), Sense::hover());
            ui.painter()
                .rect_filled(prof_rect, CornerRadius::same(6), BG_WELL);
            ui.painter().rect_stroke(
                prof_rect,
                CornerRadius::same(6),
                Stroke::new(1.0, BORDER),
                StrokeKind::Inside,
            );
            ui.painter().text(
                prof_rect.center(),
                Align2::CENTER_CENTER,
                truncate_ellipsis(&short_profile, 9),
                semi(12.0),
                INK,
            );
            prof_resp.on_hover_text(format!("{build_name} — {profile_name}"));

            // 3. Manual Level stepper (`-` / `Lv N` / `+`).
            if mini_stepper_btn(ui, "-", level > 1, "Decrease character level").clicked() {
                pending_cmd = Some(SessionCommand::SetLevel {
                    level: level.saturating_sub(1).max(1),
                });
            }
            paint_counter_chip(ui, &format!("Lv{level}"), 38.0, INK, "Manual Level (1–70)");
            if mini_stepper_btn(ui, "+", level < 70, "Increase character level").clicked() {
                pending_cmd = Some(SessionCommand::SetLevel {
                    level: (level + 1).min(70),
                });
            }

            // 4. Manual Paragon counter (`0P` muted during Leveling; `-` / `P N` / `+` in Endgame).
            if is_leveling {
                paint_counter_chip(
                    ui,
                    "0P",
                    28.0,
                    MUTED,
                    "Paragon unlocks at Level 70 (currently Leveling · 0 Paragon)",
                );
            } else {
                if mini_stepper_btn(ui, "-", paragon > 0, "Decrease Paragon counter").clicked() {
                    pending_cmd = Some(SessionCommand::SetParagon {
                        paragon: paragon.saturating_sub(1),
                    });
                }
                paint_counter_chip(
                    ui,
                    &format!("P{paragon}"),
                    42.0,
                    INK2,
                    "Manual Paragon counter (0–400)",
                );
                if mini_stepper_btn(ui, "+", paragon < 400, "Increase Paragon counter").clicked() {
                    pending_cmd = Some(SessionCommand::SetParagon {
                        paragon: (paragon + 1).min(400),
                    });
                }
            }

            // Reserve exact right-hand widths for Filter copy + Expand buttons.
            let filter_btn_w = 56.0;
            let expand_btn_w = 64.0;
            let trailing_w = filter_btn_w + expand_btn_w + 10.0;
            let cue_w = (ui.available_width() - trailing_w).floor().max(64.0);
            let max_cue_chars = ((cue_w - 12.0) / 6.8).floor().max(7.0) as usize;
            let cue_display = truncate_ellipsis(&cue_text, max_cue_chars);

            // 5. Next Skill / Paragon Cue pill (clicks expand directly to that canvas tab).
            let (cue_rect, cue_resp) = ui.allocate_exact_size(vec2(cue_w, 28.0), Sense::click());
            let cue_hovered = cue_resp.hovered();
            ui.painter().rect_filled(
                cue_rect,
                CornerRadius::same(6),
                if cue_hovered {
                    BG_SURFACE_HI
                } else {
                    D4_HORADRIC_BG
                },
            );
            ui.painter().rect_stroke(
                cue_rect,
                CornerRadius::same(6),
                Stroke::new(1.0, D4_HORADRIC_BORDER),
                StrokeKind::Inside,
            );
            ui.painter().text(
                pos2(cue_rect.left() + 6.0, cue_rect.center().y),
                Align2::LEFT_CENTER,
                cue_display,
                semi(12.0),
                D4_HORADRIC,
            );
            if cue_resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(&cue_tip)
                .clicked()
            {
                expand_to_tab = Some(cue_tab);
            }

            // 6. 1-Click Loot Filter Copy button.
            let has_filter = active_filter.is_some();
            let filter_tip = match &active_filter {
                Some(f) => format!("Copy Loot Filter '{}' to clipboard", f.name),
                None => "No Loot Filter available on this build — add a Custom Filter on Tab 4"
                    .to_string(),
            };
            let filter_btn = egui::Button::new(
                RichText::new("Filter")
                    .font(semi(12.0))
                    .color(if has_filter { INK } else { MUTED }),
            )
            .fill(if has_filter { BG_SURFACE2 } else { BG_WELL })
            .stroke(Stroke::new(
                1.0,
                if has_filter { BORDER_HI } else { BORDER },
            ))
            .corner_radius(CornerRadius::same(6));
            let f_resp = ui
                .add_enabled_ui(has_filter, |ui| {
                    ui.add_sized(vec2(filter_btn_w, 28.0), filter_btn)
                })
                .inner
                .on_hover_text(&filter_tip)
                .on_disabled_hover_text(&filter_tip);
            if f_resp.clicked()
                && let Some(f) = &active_filter
            {
                pending_cmd = Some(SessionCommand::CopyLootFilter {
                    preset_id: f.id.clone(),
                });
            }

            // 7. `Expand` button returning to Full desktop mode.
            let expand_btn = egui::Button::new(RichText::new("Expand").font(semi(12.0)).color(INK))
                .fill(BRAND_BG)
                .stroke(Stroke::new(1.0, BRAND))
                .corner_radius(CornerRadius::same(6));
            if ui
                .add_sized(vec2(expand_btn_w, 28.0), expand_btn)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Expand back to full desktop window mode")
                .clicked()
            {
                expand_req = true;
            }
        });
    });

    if let Some(cmd) = pending_cmd {
        let _ = app.dispatch(ctx, cmd);
    }
    if let Some(tab) = expand_to_tab {
        let _ = app.dispatch(ctx, SessionCommand::SetActiveTab { tab });
        app.set_window_mode(ctx, WindowMode::Full);
    } else if expand_req {
        app.set_window_mode(ctx, WindowMode::Full);
    }
}

fn compact_profile_label(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("Endgame · ") {
        let clean = rest.split('(').next().map(str::trim).unwrap_or(rest);
        format!("EG·{clean}")
    } else {
        trimmed.to_string()
    }
}

fn mini_stepper_btn(ui: &mut Ui, label: &str, enabled: bool, tip: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).font(mono(12.0)).color(if enabled {
        INK
    } else {
        MUTED
    }))
    .fill(BG_SURFACE2)
    .stroke(Stroke::new(1.0, BORDER))
    .corner_radius(CornerRadius::same(4))
    .min_size(vec2(18.0, 26.0));
    let resp = ui.add_enabled(enabled, btn);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip)
    } else {
        resp.on_disabled_hover_text(tip)
    }
}

fn paint_counter_chip(ui: &mut Ui, text: &str, width: f32, color: egui::Color32, tip: &str) {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(5), BG_WELL);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        mono(12.0),
        color,
    );
    resp.on_hover_text(tip);
}
