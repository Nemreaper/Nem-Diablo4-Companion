//! Fixed `52px` Nem-Obsidian top navigation bar for `Nem Diablo 4 Companion`.
//!
//! Layout contract (`03-Design.md` Sec 1.3 & Sec 5.2, Ticket 04):
//! - Locked `28x28` `S3 — Horned Roman-IV Brand` PNG icon lockup (`6px` radius)
//! - Uniform solid `#F3F3F3` `16px Bahnschrift Bold` title `Nem Diablo 4 Companion`
//! - Recessed Build Switcher (caps at `130px` ellipsis below `1120px`)
//! - `⋯` Loadout Menu (`Rename`, `Duplicate`, `Export JSON`, `Import JSON`,
//!   `Delete`, `Restore Starters`, `Attach Companion Guide`, and
//!   `Generate 1-70 Skill Slices` on Endgame-only packs)
//! - `+ Import` trigger for user-initiated Maxroll imports
//! - Recessed `#090909` 4-tab pill well (`1. Build Guide`..`4. Gear & Trade`,
//!   compacting below `1120px` to `1. Guide`, `2. Skills`, `3. Paragon`, `4. Gear`)
//! - Quiet right-hand `Mini-Bar` and Settings gear buttons
//! - Zero 5-color rainbow bar

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Margin, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, pos2, vec2,
};
use nem_diablo4_core::{AppTab, SessionCommand};

use crate::app::{ActiveModal, CompanionApp};
use crate::theme::{
    self, BG_INPUT, BG_SURFACE_HI, BG_SURFACE2, BG_TOPBAR, BG_WELL, BORDER, BORDER_HI, BRAND,
    BRAND_BG, INK, INK2, MUTED, body, display, semi, truncate_ellipsis,
};
use crate::window_mode::{RAIL_BREAKPOINT_W, TOPBAR_HEIGHT};
use crate::{APP_DISPLAY_NAME, APP_VERSION};

/// Renders the fixed `52px` top navigation bar.
pub fn render_top_bar(app: &mut CompanionApp, ui: &mut Ui, ctx: &egui::Context) {
    let total_w = ui.available_width().floor().max(320.0);
    let compact = total_w < RAIL_BREAKPOINT_W;

    let builds: Vec<(String, String, bool)> = app
        .session
        .persisted_state()
        .builds
        .iter()
        .map(|b| (b.id.clone(), b.name.clone(), b.is_endgame_only))
        .collect();
    let active_build_id = app.session.active_build().id.clone();
    let active_build_name = app.session.active_build().name.clone();
    let active_is_endgame_only = app.session.active_build().is_endgame_only;
    let can_delete = builds.len() > 1;
    let active_tab = app.session.active_tab();

    let mut pending_cmd: Option<SessionCommand> = None;
    let mut open_modal: Option<ActiveModal> = None;
    let mut export_json_req = false;
    let mut toggle_minibar_req = false;
    let mut toggle_settings_req = false;

    let (bar_rect, _) = ui.allocate_exact_size(vec2(total_w, TOPBAR_HEIGHT), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(bar_rect, 0.0, BG_TOPBAR);
    // Crisp 1px bottom border (filled rect avoids stroke cap overshoot past viewport edge).
    painter.rect_filled(
        Rect::from_min_max(
            pos2(bar_rect.left(), bar_rect.bottom() - 1.0),
            pos2(bar_rect.right(), bar_rect.bottom()),
        ),
        0.0,
        BORDER,
    );

    let pad_x = if compact { 8.0 } else { 14.0 };
    let inner_rect = Rect::from_min_max(
        pos2(bar_rect.left() + pad_x, bar_rect.top()),
        pos2(bar_rect.right() - pad_x, bar_rect.bottom() - 1.0),
    );

    ui.scope_builder(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
        ui.set_clip_rect(bar_rect.intersect(ui.clip_rect()));
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = if compact { 5.0 } else { 8.0 };

            // Top-left locked 28x28 S3 PNG icon lockup (6px corner radius).
            paint_s3_brand_icon(app, ui, ctx);

            // Uniform solid #F3F3F3 16px Bahnschrift Bold app title (never orange-tinted).
            ui.label(RichText::new(APP_DISPLAY_NAME).font(display(16.0)).color(INK))
                .on_hover_text(format!("{APP_DISPLAY_NAME} v{APP_VERSION}"));

            // Build Switcher (caps at 130px ellipsis below 1120px).
            let combo_w = if compact { 126.0 } else { 200.0 };
            let max_chars = if compact { 15 } else { 26 };
            let display_build = truncate_ellipsis(&active_build_name, max_chars);
            let combo_resp = ui
                .scope(|ui| {
                    let v = ui.visuals_mut();
                    v.widgets.inactive.bg_fill = BG_INPUT;
                    v.widgets.inactive.weak_bg_fill = BG_INPUT;
                    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_HI);
                    egui::ComboBox::from_id_salt("d4_topbar_build_switcher")
                        .selected_text(RichText::new(&display_build).font(semi(13.0)).color(INK))
                        .width(combo_w)
                        .show_ui(ui, |ui| {
                            for (id, name, is_eg_only) in &builds {
                                let is_active = *id == active_build_id;
                                let label = if *is_eg_only {
                                    format!("{name} [Endgame Only]")
                                } else {
                                    name.clone()
                                };
                                if ui
                                    .selectable_label(
                                        is_active,
                                        RichText::new(label).font(semi(13.0)),
                                    )
                                    .clicked()
                                    && !is_active
                                {
                                    pending_cmd = Some(SessionCommand::SelectBuild {
                                        build_id: id.clone(),
                                    });
                                }
                            }
                        })
                })
                .inner;
            if display_build != active_build_name {
                combo_resp.response.on_hover_text(&active_build_name);
            }

            // Quiet `⋯` Loadout Menu.
            ui.scope(|ui| {
                let v = ui.visuals_mut();
                v.widgets.inactive.bg_fill = BG_SURFACE2;
                v.widgets.inactive.weak_bg_fill = BG_SURFACE2;
                v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
                ui.menu_button(RichText::new("⋯").font(semi(14.0)).color(INK2), |ui| {
                    ui.set_min_width(208.0);
                    if ui.button(RichText::new("Rename").font(semi(13.0))).clicked() {
                        open_modal = Some(ActiveModal::RenameBuild {
                            build_id: active_build_id.clone(),
                            name_input: active_build_name.clone(),
                            error: None,
                        });
                        ui.close();
                    }
                    if ui
                        .button(RichText::new("Duplicate").font(semi(13.0)))
                        .clicked()
                    {
                        pending_cmd = Some(SessionCommand::DuplicateBuild {
                            build_id: active_build_id.clone(),
                        });
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .button(RichText::new("Export JSON").font(semi(13.0)))
                        .clicked()
                    {
                        export_json_req = true;
                        ui.close();
                    }
                    if ui
                        .button(RichText::new("Import JSON").font(semi(13.0)))
                        .clicked()
                    {
                        open_modal = Some(ActiveModal::ImportJson {
                            json_input: String::new(),
                            error: None,
                        });
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .button(RichText::new("Attach Companion Guide").font(semi(13.0)))
                        .clicked()
                    {
                        open_modal = Some(ActiveModal::AttachCompanion {
                            target_build_id: active_build_id.clone(),
                            target_build_name: active_build_name.clone(),
                            url_input: String::new(),
                            error: None,
                            status: None,
                        });
                        ui.close();
                    }
                    if active_is_endgame_only
                        && ui
                            .button(RichText::new("Generate 1-70 Skill Slices").font(semi(13.0)))
                            .clicked()
                    {
                        pending_cmd = Some(SessionCommand::GenerateLevelingSlices {
                            build_id: active_build_id.clone(),
                        });
                        ui.close();
                    }
                    ui.separator();
                    let del_resp = ui.add_enabled(
                        can_delete,
                        egui::Button::new(RichText::new("Delete").font(semi(13.0))),
                    );
                    if del_resp.clicked() {
                        open_modal = Some(ActiveModal::ConfirmDelete {
                            build_id: active_build_id.clone(),
                            build_name: active_build_name.clone(),
                            error: None,
                        });
                        ui.close();
                    }
                    if !can_delete {
                        del_resp.on_disabled_hover_text("Cannot delete the last remaining build");
                    }
                    if ui
                        .button(RichText::new("Restore Starters").font(semi(13.0)))
                        .clicked()
                    {
                        pending_cmd = Some(SessionCommand::RestoreStarters);
                        ui.close();
                    }
                })
                .response
                .on_hover_text("Loadout Menu (Rename, Duplicate, Export/Import JSON, Attach Guide, Delete, Restore)");
            });

            // Quiet `+ Import` trigger (user-initiated Maxroll import).
            let import_btn = egui::Button::new(
                RichText::new("+ Import")
                    .font(semi(if compact { 12.0 } else { 13.0 }))
                    .color(INK2),
            )
            .fill(BG_SURFACE2)
            .stroke(Stroke::new(1.0, BORDER_HI))
            .corner_radius(CornerRadius::same(6))
            .min_size(vec2(0.0, 30.0));
            if ui
                .add(import_btn)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Import Maxroll Diablo IV Planner or Build Guide URL")
                .clicked()
            {
                open_modal = Some(ActiveModal::ImportMaxroll {
                    url_input: String::new(),
                    error: None,
                    status: None,
                });
            }

            // Recessed `#090909` 4-Tab Pill Well (`Ctrl+1..4`).
            let tab_specs: [(AppTab, &str); 4] = if compact {
                [
                    (AppTab::BuildGuide, "1. Guide"),
                    (AppTab::SkillTree, "2. Skills"),
                    (AppTab::Paragon, "3. Paragon"),
                    (AppTab::GearAndTrade, "4. Gear"),
                ]
            } else {
                [
                    (AppTab::BuildGuide, "1. Build Guide"),
                    (AppTab::SkillTree, "2. Skill Tree"),
                    (AppTab::Paragon, "3. Paragon"),
                    (AppTab::GearAndTrade, "4. Gear & Trade"),
                ]
            };

            Frame::new()
                .fill(BG_WELL)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = if compact { 2.0 } else { 3.0 };
                        for (tab, label) in tab_specs {
                            if render_tab_pill(ui, label, active_tab == tab, compact) {
                                pending_cmd = Some(SessionCommand::SetActiveTab { tab });
                            }
                        }
                    });
                });

            // Quiet Top-Right Utility Controls (`Mini-Bar` + Settings Gear).
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = if compact { 4.0 } else { 6.0 };

                if render_settings_gear_button(ui, app.settings_popover_open).clicked() {
                    toggle_settings_req = true;
                }

                let minibar_active = app.window_mode.is_minibar();
                let mb_btn = egui::Button::new(
                    RichText::new("Mini-Bar")
                        .font(semi(if compact { 12.0 } else { 13.0 }))
                        .color(if minibar_active { INK } else { MUTED }),
                )
                .fill(if minibar_active { BRAND_BG } else { BG_SURFACE2 })
                .stroke(Stroke::new(1.0, if minibar_active { BRAND } else { BORDER }))
                .corner_radius(CornerRadius::same(6))
                .min_size(vec2(0.0, 30.0));
                if ui
                    .add(mb_btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Toggle Always-on-Top Compact Mini-Bar (540x46)")
                    .clicked()
                {
                    toggle_minibar_req = true;
                }
            });
        });
    });

    if let Some(cmd) = pending_cmd {
        let _ = app.dispatch(ctx, cmd);
    }
    if let Some(modal) = open_modal {
        app.active_modal = Some(modal);
        app.settings_popover_open = false;
    }
    if export_json_req {
        app.export_active_build_json(ctx);
    }
    if toggle_minibar_req {
        app.toggle_window_mode(ctx);
    }
    if toggle_settings_req {
        app.settings_popover_open = !app.settings_popover_open;
    }
}

fn paint_s3_brand_icon(app: &mut CompanionApp, ui: &mut Ui, ctx: &egui::Context) {
    if app.brand_icon_tex.is_none() {
        app.brand_icon_tex = theme::load_brand_icon_texture(ctx);
    }
    let size = vec2(28.0, 28.0);
    if let Some(tex) = &app.brand_icon_tex {
        let img = egui::Image::new((tex.id(), size))
            .corner_radius(CornerRadius::same(6))
            .fit_to_exact_size(size);
        let resp = ui.add(img);
        resp.on_hover_text(format!("{APP_DISPLAY_NAME} v{APP_VERSION}"));
    } else {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), theme::ICON_HELLFIRE_CRIMSON);
        resp.on_hover_text(format!("{APP_DISPLAY_NAME} v{APP_VERSION}"));
    }
}

fn render_tab_pill(ui: &mut Ui, label: &str, active: bool, compact: bool) -> bool {
    let font = semi(if compact { 12.0 } else { 14.0 });
    let pad_x = if compact { 6.0 } else { 11.0 };
    let galley = ui
        .fonts_mut(|f| f.layout_no_wrap(label.to_string(), font, if active { INK } else { MUTED }));
    let width = (galley.size().x + pad_x * 2.0).ceil();
    let height = 30.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();

    let fill = if active {
        BRAND_BG
    } else if hovered {
        BG_SURFACE_HI
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, CornerRadius::same(6), fill);

    let text_color = if active {
        INK
    } else if hovered {
        INK2
    } else {
        MUTED
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        semi(if compact { 12.0 } else { 14.0 }),
        text_color,
    );

    if active {
        let bar = Rect::from_min_max(
            pos2(rect.left() + 4.0, rect.bottom() - 2.0),
            pos2(rect.right() - 4.0, rect.bottom()),
        );
        painter.rect_filled(bar, CornerRadius::same(1), BRAND);
    }

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("Switch to {label}"))
        .clicked()
}

fn render_settings_gear_button(ui: &mut Ui, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();

    let fill = if active {
        BRAND_BG
    } else if hovered {
        BG_SURFACE_HI
    } else {
        BG_SURFACE2
    };
    let border = if active {
        BRAND
    } else if hovered {
        BORDER_HI
    } else {
        BORDER
    };
    let icon_col = if active || hovered { INK } else { MUTED };

    painter.rect_filled(rect, CornerRadius::same(6), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    // Crisp vector 8-tooth gear centered inside 30x30 button.
    let c = rect.center();
    let r_outer = 7.5;
    let r_ring = 5.2;
    let r_inner = 2.2;
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
        let p0 = pos2(c.x + r_ring * ang.cos(), c.y + r_ring * ang.sin());
        let p1 = pos2(c.x + r_outer * ang.cos(), c.y + r_outer * ang.sin());
        painter.line_segment([p0, p1], Stroke::new(1.8, icon_col));
    }
    painter.circle_stroke(c, r_ring, Stroke::new(1.6, icon_col));
    painter.circle_stroke(c, r_inner, Stroke::new(1.4, icon_col));

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Settings & Trade Template")
}

/// Renders the optional top startup warning banner (`RecoveredFromBackup`,
/// `DoubleCorrupt`, `ReadError`, or `IncompatibleNewerSchema` read-only safety block).
pub fn render_startup_warning_banner(app: &mut CompanionApp, ui: &mut Ui) {
    let Some(msg) = app.startup_warning.clone() else {
        return;
    };
    let is_read_error = matches!(
        app.storage_block_reason,
        Some(crate::app::StorageBlockReason::ReadError(_))
    );
    let (bg, border, fg) = if app.storage_write_blocked {
        (theme::D4_DANGER_BG, theme::D4_DANGER, theme::D4_DANGER)
    } else {
        (theme::D4_RARE_BG, theme::D4_RARE_BORDER, theme::D4_RARE)
    };
    let mut retry_req = false;
    let mut reset_req = false;
    let mut dismiss_req = false;

    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .inner_margin(Margin::symmetric(14, 6))
        .show(ui, |ui| {
            let content_w = ui.available_width().max(200.0);
            ui.set_min_width(content_w);
            ui.set_max_width(content_w);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                ui.label(RichText::new(msg).font(body(12.0)).color(fg));
                if is_read_error {
                    if theme::ghost_button(ui, "Retry Load", 24.0, true).clicked() {
                        retry_req = true;
                    }
                    if theme::ghost_button(ui, "Reset to Defaults", 24.0, true).clicked() {
                        reset_req = true;
                    }
                } else if !app.storage_write_blocked
                    && theme::ghost_button(ui, "Dismiss", 24.0, true).clicked()
                {
                    dismiss_req = true;
                }
            });
        });

    if retry_req {
        app.retry_load_state();
    } else if reset_req {
        app.reset_after_read_error();
    } else if dismiss_req {
        app.startup_warning = None;
    }
}
