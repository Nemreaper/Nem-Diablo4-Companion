//! Tab 3 (`3. Paragon`) Leveling phase gate (`is_leveling()`), read-only
//! Endgame Paragon preview, stitched rotated `21x21` 5-board Paragon canvas
//! with facing-gate connectors & Glyph Manhattan diamond overlay, and
//! permanently docked right-hand 5-Board Paragon Ledger (`276px` / `240px`).

use std::collections::BTreeSet;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};
use nem_diablo4_core::{
    CatalogParagonBoard, CompiledD4Catalog, NextParagonTarget, PARAGON_BOARD_SIZE,
    PARAGON_CELL_STEP, ParagonBoardPlacement, ParagonStep, ParagonWorldLayout, PlacedParagonBoard,
    ProgressionProfile, SessionCommand, compute_paragon_world_layout, glyph_radius_cells,
    hit_test_paragon_cell, load_embedded_catalog, paragon_cell_world_center, rotate_paragon_cell,
};

use crate::app::CompanionApp;
use crate::canvas_camera::CanvasCamera;
use crate::command_rail::{format_endgame_profile_label, humanize_d4_token};
use crate::theme::{
    self, BG_PANEL_HEADER, BG_RAIL, BG_SURFACE2, BG_VOID, BG_WELL, BORDER, BORDER_HI, BRAND,
    BRAND_BG, BRONZE, D4_GLYPH, D4_GLYPH_BG, D4_GLYPH_BORDER, D4_HORADRIC, D4_HORADRIC_BG,
    D4_HORADRIC_BORDER, D4_LEGENDARY, D4_LEGENDARY_BG, D4_MAGIC, D4_MAGIC_BG, D4_RARE, D4_RARE_BG,
    INK, INK2, MUTED, ROW_LINE, body, display, mono, monob, semi, truncate_ellipsis,
};
use crate::window_mode::{RAIL_BREAKPOINT_W, compute_ledger_width};

const PARAGON_MIN_ZOOM: f32 = 0.12;
const PARAGON_MAX_ZOOM: f32 = 3.2;

/// Persistent per-session UI state for Tab 3 (`3. Paragon`).
#[derive(Debug, Clone)]
pub struct ParagonUiState {
    pub camera: CanvasCamera,
    pub show_glyph_radius: bool,
    pub selected_board_id: Option<String>,
    pub last_canvas_rect: Option<Rect>,
    pub last_layout: Option<ParagonWorldLayout>,
}

impl Default for ParagonUiState {
    fn default() -> Self {
        Self {
            camera: CanvasCamera::default(),
            show_glyph_radius: true,
            selected_board_id: None,
            last_canvas_rect: None,
            last_layout: None,
        }
    }
}

impl ParagonUiState {
    /// Projects an unrotated `(board_id, row, col)` cell into its last painted screen position.
    pub fn screen_pos_for_cell(&self, board_id: &str, row: u8, col: u8) -> Option<Pos2> {
        let rect = self.last_canvas_rect?;
        let layout = self.last_layout.as_ref()?;
        if !self.camera.initialized {
            return None;
        }
        let placed = layout.boards.iter().find(|b| b.board_id == board_id)?;
        let world = paragon_cell_world_center(placed, row, col).ok()?;
        Some(self.camera.world_to_screen(rect, world))
    }
}

fn glyph_radius_tier_label(radius: u8) -> &'static str {
    match radius {
        5.. => "Lv 46+ (R5)",
        4 => "Lv 15+ (R4)",
        _ => "Base (R3)",
    }
}

fn board_display_name(board_id: &str, catalog: &CompiledD4Catalog) -> String {
    catalog
        .paragon_board(board_id)
        .map(|b| b.name.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| humanize_d4_token(board_id))
}

fn glyph_display_name(glyph_id: Option<&str>, catalog: &CompiledD4Catalog) -> String {
    let Some(gid) = glyph_id.filter(|s| !s.trim().is_empty()) else {
        return "Unassigned Glyph".to_string();
    };
    catalog
        .paragon_glyph(gid)
        .map(|g| g.name.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| humanize_d4_token(gid))
}

fn find_board_glyph_socket(board_id: &str, catalog: &CompiledD4Catalog) -> Option<(u8, u8)> {
    let board = catalog.paragon_board(board_id)?;
    let width = usize::from(board.width.max(1));
    for (&idx, node_id) in &board.cells {
        if catalog.paragon_node(node_id).is_some_and(|n| n.is_socket) {
            let r = u8::try_from(usize::from(idx) / width).ok()?;
            let c = u8::try_from(usize::from(idx) % width).ok()?;
            if r < PARAGON_BOARD_SIZE && c < PARAGON_BOARD_SIZE {
                return Some((r, c));
            }
        }
    }
    None
}

fn switch_to_endgame_cta_label(endgame: &ProgressionProfile) -> String {
    let label = format_endgame_profile_label(&endgame.display_name);
    if label.starts_with("Endgame · Starter") {
        "Switch to Endgame · Starter".to_string()
    } else {
        format!("Switch to {}", truncate_ellipsis(&label, 22))
    }
}

/// Renders Tab 3 (`3. Paragon`) honoring `ADR-0007` and `B15`:
/// - Gates the Leveling lock banner strictly on `active_profile.phase.is_leveling()`
///   (never on `paragon_budget == 0`).
/// - Supports Read-Only Endgame Preview during Leveling (hidden when no Endgame profile exists).
/// - Renders empty Endgame Paragon state cleanly with zero panics when `paragon_steps.is_empty()`
///   or `step.boards.is_empty()`.
pub fn render_paragon_tab(
    app: &mut CompanionApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    window_w: f32,
    work_w: f32,
    work_h: f32,
) {
    let catalog = load_embedded_catalog();
    let build = app.session.active_build().clone();
    let active_profile = app.session.active_profile().clone();
    let preview_profile = app.session.preview_endgame_profile().cloned();
    let progress = app.session.active_progress().clone();

    // STRICTLY keyed on `is_leveling()`, NEVER on `paragon_budget == 0` (`B2`, `B15`).
    let is_leveling = active_profile.phase.is_leveling();
    let is_preview = is_leveling && progress.preview_endgame_paragon && preview_profile.is_some();

    if is_leveling && !is_preview {
        app.paragon_ui.last_canvas_rect = None;
        app.paragon_ui.last_layout = None;
        render_leveling_lock_banner(
            app,
            ui,
            ctx,
            work_w,
            work_h,
            &active_profile,
            preview_profile.as_ref(),
            catalog,
        );
        return;
    }

    let effective_profile = if is_preview {
        preview_profile
            .as_ref()
            .expect("preview_profile checked above")
    } else {
        &active_profile
    };

    let step_idx = if effective_profile.paragon_steps.is_empty() {
        0
    } else {
        progress
            .paragon_step_cursor
            .min(effective_profile.paragon_steps.len() - 1)
    };
    let active_step = effective_profile.paragon_steps.get(step_idx).cloned();
    let layout = active_step
        .as_ref()
        .map(|s| compute_paragon_world_layout(s, catalog))
        .unwrap_or_default();
    let next_target = app.session.next_paragon_target_with_layout(&layout);

    // Ensure selected board points to a valid board in the active step (if any).
    if let Some(step) = &active_step {
        let valid_sel = app
            .paragon_ui
            .selected_board_id
            .as_deref()
            .is_some_and(|sid| step.boards.iter().any(|b| b.board_id == sid));
        if !valid_sel {
            app.paragon_ui.selected_board_id = step.boards.first().map(|b| b.board_id.clone());
        }
    } else {
        app.paragon_ui.selected_board_id = None;
    }

    let ledger_w = compute_ledger_width(window_w);
    let gap = if window_w >= RAIL_BREAKPOINT_W {
        10.0
    } else {
        8.0
    };
    let canvas_panel_w = (work_w - gap - ledger_w).floor().max(220.0);

    let mut pending_cmd: Option<SessionCommand> = None;
    let mut blocked_preview_click = false;
    let mut request_fit_all = false;
    let mut center_board_id: Option<String> = None;
    let mut focus_cell: Option<(String, u8, u8)> = None;

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // -----------------------------------------------------------------
        // LEFT: Stitched Rotated 5-Board Paragon Canvas (or Empty Endgame State)
        // -----------------------------------------------------------------
        ui.allocate_ui_with_layout(
            vec2(canvas_panel_w, work_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_size(vec2(canvas_panel_w, work_h));
                ui.set_max_size(vec2(canvas_panel_w, work_h));

                theme::panel_frame().show(ui, |ui| {
                    let inner_w = (canvas_panel_w - 2.0).max(200.0);
                    let inner_h = (work_h - 2.0).max(200.0);
                    ui.set_min_size(vec2(inner_w, inner_h));
                    ui.set_max_size(vec2(inner_w, inner_h));
                    ui.spacing_mut().item_spacing.y = 0.0;

                    // Docked Read-Only Preview Banner (sits cleanly above canvas, never floats over nodes).
                    if is_preview {
                        render_preview_banner(
                            ui,
                            inner_w,
                            &active_profile,
                            effective_profile,
                            &mut pending_cmd,
                        );
                    }

                    // Docked Canvas Header Bar.
                    let planned_pts = active_step
                        .as_ref()
                        .map(ParagonStep::planned_point_count)
                        .unwrap_or(0);
                    let board_count = layout.boards.len();
                    let header_title = format!(
                        "{} · {} Board(s)",
                        format_endgame_profile_label(&effective_profile.display_name),
                        board_count
                    );
                    let title_max = if inner_w < 540.0 { 22 } else { 36 };
                    Frame::new()
                        .fill(BG_PANEL_HEADER)
                        .corner_radius(if is_preview {
                            CornerRadius::ZERO
                        } else {
                            CornerRadius {
                                nw: 9,
                                ne: 9,
                                sw: 0,
                                se: 0,
                            }
                        })
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_min_width((inner_w - 20.0).max(160.0));
                            ui.set_max_width((inner_w - 20.0).max(160.0));
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(truncate_ellipsis(&header_title, title_max))
                                        .font(display(15.0))
                                        .color(INK),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        if layout.world_bounds.is_some()
                                            && theme::ghost_button(ui, "Fit", 24.0, true)
                                                .on_hover_text("Auto-fit all active Paragon boards")
                                                .clicked()
                                        {
                                            request_fit_all = true;
                                        }
                                        theme::tag_badge(
                                            ui,
                                            &format!("Planned {planned_pts}P"),
                                            BRAND,
                                            BRAND_BG,
                                            BRAND,
                                        );
                                    },
                                );
                            });
                        });

                    let (div_r, _) = ui.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
                    ui.painter().rect_filled(div_r, 0.0, ROW_LINE);

                    let canvas_h = ui.available_height().max(120.0);

                    // Empty Endgame Paragon state (`B15`: skips auto-fit cleanly, zero panics, no Leveling banner).
                    if active_step.is_none() || layout.world_bounds.is_none() || layout.boards.is_empty() {
                        app.paragon_ui.last_canvas_rect = None;
                        app.paragon_ui.last_layout = Some(layout.clone());
                        render_empty_endgame_paragon_stage(
                            ui,
                            inner_w,
                            canvas_h,
                            effective_profile,
                            active_step.as_ref(),
                        );
                    } else if let Some(step) = &active_step {
                        let (canvas_rect, resp) =
                            ui.allocate_exact_size(vec2(inner_w, canvas_h), Sense::click_and_drag());
                        app.paragon_ui.last_canvas_rect = Some(canvas_rect);
                        app.paragon_ui.last_layout = Some(layout.clone());

                        let fit_key = format!(
                            "{}:{}:{}:{}",
                            build.id,
                            effective_profile.id,
                            step_idx,
                            layout.boards.len()
                        );
                        if !app.paragon_ui.camera.initialized
                            || app.paragon_ui.camera.fit_key != fit_key
                            || request_fit_all
                        {
                            // Auto-fit formula from 03-Design.md Sec 5.2 (16px padding on each side = 32px total).
                            if app.paragon_ui.camera.fit_bounds(
                                canvas_rect,
                                layout.world_bounds,
                                16.0,
                                PARAGON_MIN_ZOOM,
                                PARAGON_MAX_ZOOM,
                            ) {
                                app.paragon_ui.camera.fit_key = fit_key;
                            }
                        }

                        // Click-drag pan.
                        if resp.dragged() {
                            app.paragon_ui.camera.pan_by_screen_delta(resp.drag_delta());
                        }

                        // Cursor-centered scroll-wheel zoom.
                        if resp.hovered() {
                            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
                            if scroll_y.abs() > 0.1 {
                                let factor = (1.0 + scroll_y * 0.0025).clamp(0.75, 1.35);
                                let cursor = ui
                                    .input(|i| i.pointer.hover_pos())
                                    .unwrap_or_else(|| canvas_rect.center());
                                app.paragon_ui.camera.zoom_at_screen_pos(
                                    canvas_rect,
                                    cursor,
                                    factor,
                                    PARAGON_MIN_ZOOM,
                                    PARAGON_MAX_ZOOM,
                                );
                            }
                        }

                        // World-space hit-testing via `nem_diablo4_core::hit_test_paragon_cell`.
                        let hovered_cell = resp
                            .hover_pos()
                            .filter(|p| canvas_rect.contains(*p))
                            .and_then(|pos| {
                                let world = app.paragon_ui.camera.screen_to_world(canvas_rect, pos);
                                hit_test_paragon_cell(&layout, world)
                            });

                        if resp.clicked()
                            && let Some(click_pos) = resp.interact_pointer_pos()
                            && canvas_rect.contains(click_pos)
                        {
                            let world = app
                                .paragon_ui
                                .camera
                                .screen_to_world(canvas_rect, click_pos);
                            if let Some((board_id, row, col)) = hit_test_paragon_cell(&layout, world) {
                                app.paragon_ui.selected_board_id = Some(board_id.clone());
                                let is_interactive_cell = step
                                    .boards
                                    .iter()
                                    .find(|b| b.board_id == board_id)
                                    .is_some_and(|b| b.unrotated_cells.contains(&(row, col)))
                                    || catalog
                                        .paragon_board(&board_id)
                                        .and_then(|b| b.node_at(row, col))
                                        .is_some();
                                if is_interactive_cell {
                                    if is_preview {
                                        blocked_preview_click = true;
                                    } else {
                                        pending_cmd = Some(SessionCommand::ToggleParagonNode {
                                            board_id,
                                            row,
                                            col,
                                        });
                                    }
                                }
                            }
                        }

                        // Paint stitched rotated 5-board Paragon canvas.
                        paint_paragon_canvas(
                            ui,
                            canvas_rect,
                            step,
                            &layout,
                            catalog,
                            &app.paragon_ui.camera,
                            &progress.allocated_paragon_nodes,
                            next_target.as_ref(),
                            app.paragon_ui.selected_board_id.as_deref(),
                            hovered_cell.as_ref(),
                            app.paragon_ui.show_glyph_radius,
                        );

                        // Hover tooltip via `hit_test_paragon_cell`.
                        if let Some((hb_id, hr, hc)) = hovered_cell.as_ref() {
                            let cat_board = catalog.paragon_board(hb_id);
                            let cat_node = cat_board
                                .and_then(|b| b.node_at(*hr, *hc))
                                .and_then(|nid| catalog.paragon_node(nid));
                            let placement = step.boards.iter().find(|b| b.board_id == *hb_id);
                            let is_planned =
                                placement.is_some_and(|b| b.unrotated_cells.contains(&(*hr, *hc)));
                            let is_allocated = progress
                                .allocated_paragon_nodes
                                .contains(&(hb_id.clone(), *hr, *hc));
                            if cat_node.is_some() || is_planned {
                                let b_name = board_display_name(hb_id, catalog);
                                let b_idx = layout
                                    .boards
                                    .iter()
                                    .find(|b| b.board_id == *hb_id)
                                    .map(|b| b.step_index + 1)
                                    .unwrap_or(1);
                                let n_name = cat_node
                                    .map(nem_diablo4_core::CatalogParagonNode::display_name)
                                    .unwrap_or_else(|| "Paragon Node".to_string());
                                let (kind_label, kind_color) =
                                    paragon_node_kind_and_color(cat_node);
                                let desc = cat_node
                                    .map(|n| {
                                        let cleaned = nem_diablo4_core::catalog::strip_d4_markup(
                                            &n.description,
                                        );
                                        truncate_ellipsis(
                                            &cleaned
                                                .split_whitespace()
                                                .collect::<Vec<_>>()
                                                .join(" "),
                                            220,
                                        )
                                    })
                                    .unwrap_or_default();
                                let glyph_info = if cat_node.is_some_and(|n| n.is_socket) {
                                    placement.and_then(|p| {
                                        p.glyph_id.as_deref().map(|gid| {
                                            format!(
                                                "Socketed Glyph: {} · {}",
                                                glyph_display_name(Some(gid), catalog),
                                                glyph_radius_tier_label(p.glyph_radius)
                                            )
                                        })
                                    })
                                } else {
                                    None
                                };
                                resp.clone().on_hover_cursor(if is_preview {
                                    egui::CursorIcon::Default
                                } else {
                                    egui::CursorIcon::PointingHand
                                });
                                if !resp.dragged() {
                                    egui::Tooltip::always_open(
                                        ctx.clone(),
                                        resp.layer_id,
                                        ui.scope_id().with("d4_paragon_cell_hover_tooltip"),
                                        egui::PopupAnchor::Pointer,
                                    )
                                    .show(|ui| {
                                        ui.set_max_width(300.0);
                                        ui.spacing_mut().item_spacing.y = 4.0;
                                        ui.label(
                                            RichText::new(format!("B{b_idx}: {b_name}"))
                                                .font(mono(12.0))
                                                .color(MUTED),
                                        );
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(n_name)
                                                    .font(semi(14.0))
                                                    .color(kind_color),
                                            );
                                            theme::tag_badge(
                                                ui,
                                                kind_label,
                                                kind_color,
                                                BG_WELL,
                                                BORDER,
                                            );
                                        });
                                        let status_str = if is_allocated {
                                            "Allocated"
                                        } else if is_planned {
                                            "Planned"
                                        } else {
                                            "Optional"
                                        };
                                        ui.label(
                                            RichText::new(format!(
                                                "Unrotated ({hr}, {hc}) · {status_str}"
                                            ))
                                            .font(mono(12.0))
                                            .color(INK2),
                                        );
                                        if let Some(gi) = &glyph_info {
                                            ui.label(
                                                RichText::new(gi).font(semi(12.0)).color(D4_GLYPH),
                                            );
                                        }
                                        if !desc.is_empty() {
                                            ui.label(
                                                RichText::new(desc).font(body(12.0)).color(INK2),
                                            );
                                        }
                                        ui.label(
                                            RichText::new(if is_preview {
                                                "Read-only preview — switch to Endgame to toggle nodes"
                                            } else {
                                                "Click node to toggle allocation"
                                            })
                                            .font(body(12.0))
                                            .color(MUTED),
                                        );
                                    });
                                }
                            } else if resp.dragged() {
                                resp.on_hover_cursor(egui::CursorIcon::Grabbing);
                            } else {
                                resp.on_hover_cursor(egui::CursorIcon::Grab);
                            }
                        } else if resp.dragged() {
                            resp.on_hover_cursor(egui::CursorIcon::Grabbing);
                        } else {
                            resp.on_hover_cursor(egui::CursorIcon::Grab);
                        }
                    }
                });
            },
        );

        // -----------------------------------------------------------------
        // RIGHT: Permanently Docked 5-Board Paragon Ledger (276px / 240px)
        // -----------------------------------------------------------------
        ui.allocate_ui_with_layout(
            vec2(ledger_w, work_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_size(vec2(ledger_w, work_h));
                ui.set_max_size(vec2(ledger_w, work_h));

                render_paragon_ledger(
                    ui,
                    ledger_w,
                    work_h,
                    effective_profile,
                    active_step.as_ref(),
                    step_idx,
                    &layout,
                    catalog,
                    &progress.allocated_paragon_nodes,
                    next_target.as_ref(),
                    is_preview,
                    &mut app.paragon_ui.show_glyph_radius,
                    &mut app.paragon_ui.selected_board_id,
                    &mut pending_cmd,
                    &mut request_fit_all,
                    &mut center_board_id,
                    &mut focus_cell,
                );
            },
        );
    });

    // Apply requested camera centering actions cleanly against the last canvas rect.
    if let Some(canvas_rect) = app.paragon_ui.last_canvas_rect {
        if request_fit_all {
            let _ = app.paragon_ui.camera.fit_bounds(
                canvas_rect,
                layout.world_bounds,
                16.0,
                PARAGON_MIN_ZOOM,
                PARAGON_MAX_ZOOM,
            );
        } else if let Some(bid) = center_board_id
            && let Some(placed) = layout.boards.iter().find(|b| b.board_id == bid)
        {
            let _ = app.paragon_ui.camera.fit_bounds(
                canvas_rect,
                Some(placed.bounds),
                24.0,
                PARAGON_MIN_ZOOM,
                PARAGON_MAX_ZOOM,
            );
        } else if let Some((bid, r, c)) = focus_cell
            && let Some(placed) = layout.boards.iter().find(|b| b.board_id == bid)
            && let Ok(world) = paragon_cell_world_center(placed, r, c)
        {
            let target_zoom = app.paragon_ui.camera.zoom.max(1.0);
            app.paragon_ui.camera.center_on(world, Some(target_zoom));
        }
    }

    if blocked_preview_click {
        app.show_toast(
            "Read-only Endgame preview active — click Switch to Endgame to track Paragon.",
            false,
        );
    }

    if let Some(cmd) = pending_cmd {
        let _ = app.dispatch(ctx, cmd);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_leveling_lock_banner(
    app: &mut CompanionApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    work_w: f32,
    work_h: f32,
    active_profile: &ProgressionProfile,
    preview_endgame: Option<&ProgressionProfile>,
    catalog: &CompiledD4Catalog,
) {
    let mut pending_cmd: Option<SessionCommand> = None;

    theme::panel_frame().show(ui, |ui| {
        let inner_w = (work_w - 2.0).max(200.0);
        let inner_h = (work_h - 2.0).max(200.0);
        ui.set_min_size(vec2(inner_w, inner_h));
        ui.set_max_size(vec2(inner_w, inner_h));

        let bg_rect = ui.max_rect();
        ui.painter()
            .rect_filled(bg_rect, CornerRadius::same(9), BG_VOID);

        let card_w = (inner_w - 32.0).clamp(320.0, 560.0);
        ui.vertical_centered(|ui| {
            let top_pad = ((inner_h - 290.0) * 0.45).max(16.0);
            ui.add_space(top_pad);

            let resp = Frame::new()
                .fill(BG_RAIL)
                .stroke(Stroke::new(1.0, BORDER_HI))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(18))
                .show(ui, |ui| {
                    ui.set_min_width((card_w - 36.0).max(280.0));
                    ui.set_max_width((card_w - 36.0).max(280.0));
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;

                        theme::tag_badge(
                            ui,
                            &format!(
                                "Currently Leveling ({}) · 0 Paragon",
                                active_profile.display_name
                            ),
                            D4_HORADRIC,
                            D4_HORADRIC_BG,
                            D4_HORADRIC_BORDER,
                        );

                        ui.label(
                            RichText::new("Paragon Unlocks at Level 70")
                                .font(display(22.0))
                                .color(INK),
                        );

                        let summary_copy = if let Some(eg) = preview_endgame {
                            let first_step = eg.paragon_steps.first();
                            let board_cnt = first_step.map(|s| s.boards.len()).unwrap_or(0);
                            let pts = eg.phase.paragon_budget();
                            format!(
                                "During Level 1–70 progression, focus on your incremental Skill Tree points, Codex Aspects, and early Tempering. Your Endgame Paragon path ({board_cnt} boards, {pts}P planned) is loaded and ready for Level 70."
                            )
                        } else {
                            "During Level 1–70 progression, focus on your incremental Skill Tree points, Codex Aspects, and early Tempering. Attach an Endgame Companion Guide from the Loadout Menu when ready for Level 70."
                                .to_string()
                        };
                        ui.label(RichText::new(summary_copy).font(body(13.0)).color(INK2));

                        if let Some(eg) = preview_endgame
                            && let Some(step) = eg.paragon_steps.first()
                            && !step.boards.is_empty()
                        {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
                                for (i, bd) in step.boards.iter().take(3).enumerate() {
                                    let bname = board_display_name(&bd.board_id, catalog);
                                    let gname = glyph_display_name(bd.glyph_id.as_deref(), catalog);
                                    theme::tag_badge(
                                        ui,
                                        &format!(
                                            "B{}: {} · {}",
                                            i + 1,
                                            truncate_ellipsis(&bname, 18),
                                            truncate_ellipsis(&gname, 12)
                                        ),
                                        INK2,
                                        BG_SURFACE2,
                                        BORDER,
                                    );
                                }
                            });
                        }

                        // Preview Endgame Paragon toggle button is shown ONLY when `preview_endgame_profile()` is `Some`.
                        if let Some(eg) = preview_endgame {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                                if theme::primary_button(ui, "Preview Endgame Paragon ->", true)
                                    .on_hover_text(
                                        "Inspect the Endgame Paragon boards in read-only mode without leaving your Leveling stage",
                                    )
                                    .clicked()
                                {
                                    pending_cmd = Some(SessionCommand::SetPreviewEndgameParagon {
                                        enabled: true,
                                    });
                                }
                                let cta = switch_to_endgame_cta_label(eg);
                                if theme::ghost_button(ui, &cta, 30.0, true).clicked() {
                                    pending_cmd = Some(SessionCommand::SelectProfile {
                                        profile_id: eg.id.clone(),
                                    });
                                }
                            });
                        }
                    });
                })
                .response;

            // Subtle emerald top accent bar matching Click 2 locked prototype screenshot.
            let top_bar = Rect::from_min_max(
                pos2(resp.rect.left() + 8.0, resp.rect.top() + 1.0),
                pos2(resp.rect.right() - 8.0, resp.rect.top() + 3.0),
            );
            ui.painter()
                .rect_filled(top_bar, CornerRadius::same(1), D4_HORADRIC);
        });
    });

    if let Some(cmd) = pending_cmd {
        let _ = app.dispatch(ctx, cmd);
    }
}

fn render_preview_banner(
    ui: &mut Ui,
    inner_w: f32,
    active_leveling: &ProgressionProfile,
    preview_endgame: &ProgressionProfile,
    pending_cmd: &mut Option<SessionCommand>,
) {
    let compact = inner_w < 560.0;
    Frame::new()
        .fill(BRAND_BG)
        .corner_radius(CornerRadius {
            nw: 9,
            ne: 9,
            sw: 0,
            se: 0,
        })
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_min_width((inner_w - 20.0).max(160.0));
            ui.set_max_width((inner_w - 20.0).max(160.0));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                let msg = if compact {
                    format!("READ-ONLY PREVIEW ({})", active_leveling.display_name)
                } else {
                    format!(
                        "READ-ONLY ENDGAME PREVIEW · Active Stage: {} (0 Paragon)",
                        active_leveling.display_name
                    )
                };
                ui.label(RichText::new(msg).font(semi(12.0)).color(BRAND));
                let cta = switch_to_endgame_cta_label(preview_endgame);
                if theme::primary_button(ui, &cta, true).clicked() {
                    *pending_cmd = Some(SessionCommand::SelectProfile {
                        profile_id: preview_endgame.id.clone(),
                    });
                }
                if theme::ghost_button(ui, "Exit Preview", 26.0, true).clicked() {
                    *pending_cmd =
                        Some(SessionCommand::SetPreviewEndgameParagon { enabled: false });
                }
            });
        });
    let (div_r, _) = ui.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
    ui.painter().rect_filled(div_r, 0.0, BRAND);
}

fn render_empty_endgame_paragon_stage(
    ui: &mut Ui,
    inner_w: f32,
    canvas_h: f32,
    profile: &ProgressionProfile,
    active_step: Option<&ParagonStep>,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(inner_w, canvas_h), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 9,
            se: 9,
        },
        BG_VOID,
    );

    let card_w = (inner_w - 32.0).clamp(240.0, 460.0);
    let card_rect = Rect::from_center_size(rect.center(), vec2(card_w, 172.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
        Frame::new()
            .fill(BG_RAIL)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_width((card_w - 32.0).max(200.0));
                ui.set_max_width((card_w - 32.0).max(200.0));
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    theme::tag_badge(
                        ui,
                        &format!(
                            "{} · 0 Planned Boards",
                            truncate_ellipsis(
                                &format_endgame_profile_label(&profile.display_name),
                                24
                            )
                        ),
                        MUTED,
                        BG_SURFACE2,
                        BORDER,
                    );
                    ui.label(
                        RichText::new("No Paragon Boards Configured")
                            .font(display(18.0))
                            .color(INK),
                    );
                    let detail = if let Some(step) = active_step {
                        format!(
                            "Active step '{}' contains 0 placed Paragon boards. Switch Paragon steps or import an updated Maxroll planner.",
                            step.display_name
                        )
                    } else {
                        "This Endgame milestone has no Paragon steps attached yet (0 planned Paragon points)."
                            .to_string()
                    };
                    ui.label(RichText::new(detail).font(body(13.0)).color(INK2));
                });
            });
    });
}

fn paragon_node_kind_and_color(
    cat_node: Option<&nem_diablo4_core::CatalogParagonNode>,
) -> (&'static str, Color32) {
    let Some(n) = cat_node else {
        return ("Normal", INK2);
    };
    if n.is_socket {
        ("Glyph Socket", D4_GLYPH)
    } else if n.is_start {
        ("Start", D4_HORADRIC)
    } else if n.is_gate {
        ("Gate", BRONZE)
    } else {
        match n.rarity {
            4 => ("Legendary", D4_LEGENDARY),
            3 => ("Rare", D4_RARE),
            2 => ("Magic", D4_MAGIC),
            _ => ("Normal", INK2),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_paragon_canvas(
    ui: &mut Ui,
    canvas_rect: Rect,
    step: &ParagonStep,
    layout: &ParagonWorldLayout,
    catalog: &CompiledD4Catalog,
    camera: &CanvasCamera,
    allocated: &BTreeSet<(String, u8, u8)>,
    next_target: Option<&NextParagonTarget>,
    selected_board_id: Option<&str>,
    hovered_cell: Option<&(String, u8, u8)>,
    show_glyph_radius: bool,
) {
    let p = ui.painter().with_clip_rect(canvas_rect);

    // 1. Deep Obsidian backdrop + subtle grid.
    p.rect_filled(
        canvas_rect,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 9,
            se: 9,
        },
        BG_VOID,
    );
    let grid_step = 32.0;
    let grid_stroke = Stroke::new(1.0, Color32::from_rgb(0x13, 0x13, 0x13));
    let mut gx = canvas_rect.left() + grid_step;
    while gx < canvas_rect.right() {
        p.line_segment(
            [pos2(gx, canvas_rect.top()), pos2(gx, canvas_rect.bottom())],
            grid_stroke,
        );
        gx += grid_step;
    }
    let mut gy = canvas_rect.top() + grid_step;
    while gy < canvas_rect.bottom() {
        p.line_segment(
            [pos2(canvas_rect.left(), gy), pos2(canvas_rect.right(), gy)],
            grid_stroke,
        );
        gy += grid_step;
    }

    let cell_px = (PARAGON_CELL_STEP * camera.zoom).max(2.0);

    // 2. Facing-gate attachment `ParagonBoardConnector` bridges (supports branching & linear layouts).
    for conn in &layout.connectors {
        let Some(from_b) = layout.boards.iter().find(|b| b.board_id == conn.from_board) else {
            continue;
        };
        let Some(to_b) = layout.boards.iter().find(|b| b.board_id == conn.to_board) else {
            continue;
        };
        let (Ok(w1), Ok(w2)) = (
            paragon_cell_world_center(from_b, conn.from_cell.0, conn.from_cell.1),
            paragon_cell_world_center(to_b, conn.to_cell.0, conn.to_cell.1),
        ) else {
            continue;
        };
        let s1 = camera.world_to_screen(canvas_rect, w1);
        let s2 = camera.world_to_screen(canvas_rect, w2);
        let both_taken =
            allocated.contains(&(conn.from_board.clone(), conn.from_cell.0, conn.from_cell.1))
                && allocated.contains(&(conn.to_board.clone(), conn.to_cell.0, conn.to_cell.1));
        let bridge_col = if both_taken { BRAND } else { BRONZE };
        p.line_segment(
            [s1, s2],
            Stroke::new((cell_px * 0.34).clamp(2.2, 6.0), bridge_col),
        );
        let cap_r = (cell_px * 0.28).clamp(2.5, 5.0);
        p.circle_filled(s1, cap_r, bridge_col);
        p.circle_filled(s2, cap_r, bridge_col);
    }

    // 3. Stitched rotated 21x21 Paragon boards.
    let mut next_callout_pos: Option<Pos2> = None;

    for placed in &layout.boards {
        let Some(placement) = step.boards.iter().find(|b| b.board_id == placed.board_id) else {
            continue;
        };

        let tl = camera.world_to_screen(canvas_rect, (placed.bounds.0, placed.bounds.1));
        let br = camera.world_to_screen(canvas_rect, (placed.bounds.2, placed.bounds.3));
        let board_rect = Rect::from_min_max(tl, br);
        if !board_rect.intersects(canvas_rect.expand(40.0)) {
            continue;
        }

        let is_selected = selected_board_id == Some(placed.board_id.as_str());
        let is_next_board = next_target.is_some_and(|t| t.board_id == placed.board_id);
        let all_board_taken = !placement.unrotated_cells.is_empty()
            && placement
                .unrotated_cells
                .iter()
                .all(|&(r, c)| allocated.contains(&(placed.board_id.clone(), r, c)));

        let border_col = if is_selected {
            BRAND
        } else if is_next_board {
            D4_HORADRIC
        } else if all_board_taken {
            Color32::from_rgb(0x6B, 0x3E, 0x17)
        } else {
            BORDER
        };
        let border_w = if is_selected || is_next_board {
            2.0
        } else {
            1.2
        };

        p.rect_filled(board_rect, CornerRadius::same(6), BG_RAIL);
        p.rect_stroke(
            board_rect,
            CornerRadius::same(6),
            Stroke::new(border_w, border_col),
            StrokeKind::Inside,
        );

        let cat_board = catalog.paragon_board(&placed.board_id);

        // 3a. Toggleable Glyph Manhattan diamond radius overlay (`3/4/5`).
        if show_glyph_radius
            && let Some((sock_r, sock_c)) = find_board_glyph_socket(&placed.board_id, catalog)
        {
            paint_glyph_radius_overlay(
                &p,
                canvas_rect,
                camera,
                placed,
                sock_r,
                sock_c,
                placed.glyph_radius.clamp(3, 5),
                cell_px,
            );
        }

        // 3b. Orthogonal intra-board planned path links.
        paint_board_planned_edges(
            &p,
            canvas_rect,
            camera,
            placed,
            placement,
            allocated,
            cell_px,
        );

        // 3c. Crisp Normal / Magic / Rare / Legendary / Gate / Glyph-socket / Start cells.
        paint_board_cells(
            &p,
            canvas_rect,
            camera,
            placed,
            placement,
            cat_board,
            catalog,
            allocated,
            hovered_cell,
            cell_px,
        );

        // 3d. Board Title Label (strictly >= 12.0px, clamped cleanly above the board frame).
        let b_name = board_display_name(&placed.board_id, catalog);
        let title_text = format!(
            "B{}: {} ({}°)",
            placed.step_index + 1,
            truncate_ellipsis(&b_name, 16),
            placed.rotation_deg
        );
        let title_pos = pos2(
            board_rect
                .left()
                .clamp(canvas_rect.left() + 4.0, canvas_rect.right() - 120.0),
            (board_rect.top() - 8.0).clamp(canvas_rect.top() + 10.0, canvas_rect.bottom() - 10.0),
        );
        p.text(
            title_pos,
            Align2::LEFT_CENTER,
            title_text,
            semi(12.0),
            if is_selected { INK } else { INK2 },
        );

        if let Some(nt) = next_target
            && nt.board_id == placed.board_id
            && let Ok(world) = paragon_cell_world_center(placed, nt.row, nt.col)
        {
            next_callout_pos = Some(camera.world_to_screen(canvas_rect, world));
        }
    }

    // 4. Strictly ONE `NEXT` callout badge via `next_paragon_target_with_layout(&layout)`.
    if let Some(screen) = next_callout_pos {
        let ring_r = (cell_px * 0.72).clamp(6.0, 22.0);
        p.circle_stroke(screen, ring_r, Stroke::new(2.2, D4_HORADRIC));
        p.circle_stroke(screen, ring_r + 3.5, Stroke::new(1.2, D4_HORADRIC_BORDER));

        let badge_w = 46.0;
        let badge_h = 20.0;
        let bx = screen
            .x
            .clamp(canvas_rect.left() + 26.0, canvas_rect.right() - 26.0);
        let by =
            (screen.y - ring_r - 14.0).clamp(canvas_rect.top() + 14.0, canvas_rect.bottom() - 14.0);
        let badge_rect = Rect::from_center_size(pos2(bx, by), vec2(badge_w, badge_h));
        p.rect_filled(badge_rect, CornerRadius::same(4), D4_HORADRIC_BG);
        p.rect_stroke(
            badge_rect,
            CornerRadius::same(4),
            Stroke::new(1.2, D4_HORADRIC),
            StrokeKind::Inside,
        );
        p.text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            "NEXT",
            monob(12.0),
            D4_HORADRIC,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_glyph_radius_overlay(
    p: &egui::Painter,
    canvas_rect: Rect,
    camera: &CanvasCamera,
    placed: &PlacedParagonBoard,
    socket_r: u8,
    socket_c: u8,
    radius: u8,
    cell_px: f32,
) {
    let covered = glyph_radius_cells(socket_r, socket_c, radius);
    let fill_col = Color32::from_rgba_unmultiplied(0xE1, 0x1D, 0x48, 34);
    for (r, c) in covered {
        if let Ok(world) = paragon_cell_world_center(placed, r, c) {
            let s = camera.world_to_screen(canvas_rect, world);
            let cell_r = Rect::from_center_size(s, vec2(cell_px * 0.92, cell_px * 0.92));
            p.rect_filled(cell_r, CornerRadius::same(2), fill_col);
        }
    }

    // Crisp Manhattan diamond perimeter outline around the rotated socket center.
    if let Ok((rot_r, rot_c)) = rotate_paragon_cell(socket_r, socket_c, placed.rotation_deg) {
        let (min_x, min_y, max_x, max_y) = placed.bounds;
        let cx = min_x + (f32::from(rot_c) + 0.5) * PARAGON_CELL_STEP;
        let cy = min_y + (f32::from(rot_r) + 0.5) * PARAGON_CELL_STEP;
        let d = (f32::from(radius) + 0.5) * PARAGON_CELL_STEP;
        let corners_world = [
            (cx, (cy - d).clamp(min_y, max_y)),
            ((cx + d).clamp(min_x, max_x), cy),
            (cx, (cy + d).clamp(min_y, max_y)),
            ((cx - d).clamp(min_x, max_x), cy),
        ];
        let mut poly: Vec<Pos2> = corners_world
            .into_iter()
            .map(|w| camera.world_to_screen(canvas_rect, w))
            .collect();
        if let Some(&first) = poly.first() {
            poly.push(first);
            p.add(egui::Shape::line(poly, Stroke::new(1.5, D4_GLYPH)));
        }
    }
}

fn paint_board_planned_edges(
    p: &egui::Painter,
    canvas_rect: Rect,
    camera: &CanvasCamera,
    placed: &PlacedParagonBoard,
    placement: &ParagonBoardPlacement,
    allocated: &BTreeSet<(String, u8, u8)>,
    cell_px: f32,
) {
    let line_w = (cell_px * 0.22).clamp(1.2, 3.6);
    for &(r, c) in &placement.unrotated_cells {
        for (nr, nc) in [(r + 1, c), (r, c + 1)] {
            if nr < PARAGON_BOARD_SIZE
                && nc < PARAGON_BOARD_SIZE
                && placement.unrotated_cells.contains(&(nr, nc))
                && let (Ok(w1), Ok(w2)) = (
                    paragon_cell_world_center(placed, r, c),
                    paragon_cell_world_center(placed, nr, nc),
                )
            {
                let taken_both = allocated.contains(&(placed.board_id.clone(), r, c))
                    && allocated.contains(&(placed.board_id.clone(), nr, nc));
                let col = if taken_both {
                    BRAND
                } else {
                    Color32::from_rgb(0x6B, 0x4E, 0x35)
                };
                p.line_segment(
                    [
                        camera.world_to_screen(canvas_rect, w1),
                        camera.world_to_screen(canvas_rect, w2),
                    ],
                    Stroke::new(line_w, col),
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_board_cells(
    p: &egui::Painter,
    canvas_rect: Rect,
    camera: &CanvasCamera,
    placed: &PlacedParagonBoard,
    placement: &ParagonBoardPlacement,
    cat_board: Option<&CatalogParagonBoard>,
    catalog: &CompiledD4Catalog,
    allocated: &BTreeSet<(String, u8, u8)>,
    hovered_cell: Option<&(String, u8, u8)>,
    cell_px: f32,
) {
    for r in 0..PARAGON_BOARD_SIZE {
        for c in 0..PARAGON_BOARD_SIZE {
            let cat_node = cat_board
                .and_then(|b| b.node_at(r, c))
                .and_then(|nid| catalog.paragon_node(nid));
            let is_planned = placement.unrotated_cells.contains(&(r, c));
            let is_allocated = allocated.contains(&(placed.board_id.clone(), r, c));

            if cat_node.is_none() && !is_planned && !is_allocated {
                continue;
            }

            let Ok(world) = paragon_cell_world_center(placed, r, c) else {
                continue;
            };
            let screen = camera.world_to_screen(canvas_rect, world);
            if !canvas_rect.expand(24.0).contains(screen) {
                continue;
            }

            let is_hovered = hovered_cell
                .is_some_and(|(hb, hr, hc)| hb == &placed.board_id && *hr == r && *hc == c);

            let is_socket = cat_node.is_some_and(|n| n.is_socket);
            let is_start = cat_node.is_some_and(|n| n.is_start);
            let is_gate = cat_node.is_some_and(|n| n.is_gate);
            let rarity = cat_node.map(|n| n.rarity).unwrap_or(0);

            let (base_fill, base_stroke, size_mult) = if is_socket {
                (D4_GLYPH_BG, D4_GLYPH, 0.44)
            } else if is_start {
                (D4_HORADRIC_BG, D4_HORADRIC, 0.42)
            } else if is_gate {
                (Color32::from_rgb(0x26, 0x1A, 0x0E), BRONZE, 0.40)
            } else {
                match rarity {
                    4 => (D4_LEGENDARY_BG, D4_LEGENDARY, 0.43),
                    3 => (D4_RARE_BG, D4_RARE, 0.37),
                    2 => (D4_MAGIC_BG, D4_MAGIC, 0.32),
                    _ => {
                        if is_planned || is_allocated {
                            (Color32::from_rgb(0x26, 0x26, 0x26), INK2, 0.28)
                        } else {
                            (
                                Color32::from_rgb(0x18, 0x18, 0x18),
                                Color32::from_rgb(0x2C, 0x2C, 0x2C),
                                0.21,
                            )
                        }
                    }
                }
            };

            let rad = (cell_px * size_mult).clamp(1.6, 12.0);
            let fill = if is_allocated {
                if is_socket || is_start || is_gate || rarity >= 3 {
                    base_fill
                } else {
                    BRAND_BG
                }
            } else if is_planned || is_socket || is_start || is_gate || rarity >= 3 {
                base_fill
            } else {
                Color32::from_rgb(0x16, 0x16, 0x16)
            };

            let stroke_col = if is_hovered {
                INK
            } else if is_allocated {
                BRAND
            } else if is_planned || is_socket || is_start || is_gate || rarity >= 3 {
                base_stroke
            } else {
                Color32::from_rgb(0x2A, 0x2A, 0x2A)
            };
            let stroke_w = if is_hovered {
                2.0
            } else if is_allocated || is_socket || is_start || rarity == 4 {
                1.6
            } else {
                1.0
            };

            if is_socket || rarity == 4 {
                // Diamond glyph socket / legendary node.
                let pts = vec![
                    pos2(screen.x, screen.y - rad * 1.15),
                    pos2(screen.x + rad * 1.15, screen.y),
                    pos2(screen.x, screen.y + rad * 1.15),
                    pos2(screen.x - rad * 1.15, screen.y),
                ];
                p.add(egui::Shape::convex_polygon(
                    pts,
                    fill,
                    Stroke::new(stroke_w, stroke_col),
                ));
            } else if is_start || is_gate {
                let sq = Rect::from_center_size(screen, vec2(rad * 1.9, rad * 1.9));
                p.rect_filled(sq, CornerRadius::same(2), fill);
                p.rect_stroke(
                    sq,
                    CornerRadius::same(2),
                    Stroke::new(stroke_w, stroke_col),
                    StrokeKind::Inside,
                );
            } else {
                p.circle_filled(screen, rad, fill);
                p.circle_stroke(screen, rad, Stroke::new(stroke_w, stroke_col));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_paragon_ledger(
    ui: &mut Ui,
    ledger_w: f32,
    work_h: f32,
    effective_profile: &ProgressionProfile,
    active_step: Option<&ParagonStep>,
    step_idx: usize,
    layout: &ParagonWorldLayout,
    catalog: &CompiledD4Catalog,
    allocated: &BTreeSet<(String, u8, u8)>,
    next_target: Option<&NextParagonTarget>,
    is_preview: bool,
    show_glyph_radius: &mut bool,
    selected_board_id: &mut Option<String>,
    pending_cmd: &mut Option<SessionCommand>,
    request_fit_all: &mut bool,
    center_board_id: &mut Option<String>,
    focus_cell: &mut Option<(String, u8, u8)>,
) {
    theme::panel_frame().show(ui, |ui| {
        let inner_w = (ledger_w - 2.0).max(200.0);
        let inner_h = (work_h - 2.0).max(200.0);
        ui.set_min_size(vec2(inner_w, inner_h));
        ui.set_max_size(vec2(inner_w, inner_h));
        ui.spacing_mut().item_spacing.y = 0.0;

        let planned_total = active_step
            .map(ParagonStep::planned_point_count)
            .unwrap_or(0);

        // Docked Ledger Header.
        Frame::new()
            .fill(BG_PANEL_HEADER)
            .corner_radius(CornerRadius {
                nw: 9,
                ne: 9,
                sw: 0,
                se: 0,
            })
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_min_width((inner_w - 20.0).max(160.0));
                ui.set_max_width((inner_w - 20.0).max(160.0));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("5-Board Paragon Ledger")
                            .font(display(15.0))
                            .color(INK),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::tag_badge(ui, &format!("{planned_total}P"), BRAND, BRAND_BG, BRAND);
                    });
                });
            });
        let (div1, _) = ui.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
        ui.painter().rect_filled(div1, 0.0, ROW_LINE);

        let footer_h = 80.0;
        let body_h = (inner_h - 40.0 - footer_h - 2.0).max(80.0);
        let pad_x = if ledger_w <= 244.0 { 8.0 } else { 10.0 };
        let scroll_gutter = ui.spacing().scroll.allocated_width().ceil() + 4.0;
        let content_w = (inner_w - pad_x * 2.0 - scroll_gutter).floor().max(150.0);

        // Scrollable Ledger Body.
        ScrollArea::vertical()
            .id_salt("d4_tab3_paragon_ledger_scroll")
            .max_width(inner_w)
            .max_height(body_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(pad_x as i8, 8))
                    .show(ui, |ui| {
                        ui.set_min_width(content_w);
                        ui.set_max_width(content_w);
                        ui.spacing_mut().item_spacing.y = 8.0;

                        // 1. Glyph Radius Overlay Toggle.
                        ui.horizontal(|ui| {
                            theme::section_label(ui, "Glyph Radius Overlay");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let on = *show_glyph_radius;
                                    let btn = egui::Button::new(
                                        RichText::new(if on { "ON" } else { "OFF" })
                                            .font(monob(12.0))
                                            .color(if on { D4_GLYPH } else { MUTED }),
                                    )
                                    .fill(if on { D4_GLYPH_BG } else { BG_SURFACE2 })
                                    .stroke(Stroke::new(
                                        1.0,
                                        if on { D4_GLYPH_BORDER } else { BORDER },
                                    ))
                                    .corner_radius(CornerRadius::same(5))
                                    .min_size(vec2(46.0, 24.0));
                                    if ui
                                        .add(btn)
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        *show_glyph_radius = !*show_glyph_radius;
                                    }
                                },
                            );
                        });

                        // 2. Paragon Step Scrubber (when profile has multiple steps, e.g. Spiritborn 7-step).
                        if effective_profile.paragon_steps.len() > 1 {
                            let total = effective_profile.paragon_steps.len();
                            let can_prev = step_idx > 0;
                            let can_next = step_idx + 1 < total;
                            theme::section_label(ui, "Paragon Step");
                            ui.horizontal(|ui| {
                                ui.set_width(content_w);
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if theme::ghost_button(ui, "<", 24.0, can_prev).clicked()
                                    && can_prev
                                {
                                    *pending_cmd = Some(SessionCommand::SetParagonStepCursor {
                                        step_idx: step_idx - 1,
                                    });
                                }
                                let step_name = active_step
                                    .map(|s| s.display_name.as_str())
                                    .unwrap_or("Step");
                                ui.label(
                                    RichText::new(format!(
                                        "{}/{} {}",
                                        step_idx + 1,
                                        total,
                                        truncate_ellipsis(step_name, 14)
                                    ))
                                    .font(mono(12.0))
                                    .color(INK2),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if theme::ghost_button(ui, ">", 24.0, can_next).clicked()
                                            && can_next
                                        {
                                            *pending_cmd =
                                                Some(SessionCommand::SetParagonStepCursor {
                                                    step_idx: step_idx + 1,
                                                });
                                        }
                                    },
                                );
                            });
                        }

                        // 3. 1-Click `B1..B5` Board Centering Chips.
                        if !layout.boards.is_empty() {
                            theme::section_label(ui, "Center Board");
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
                                if theme::ghost_button(ui, "All", 24.0, true).clicked() {
                                    *request_fit_all = true;
                                }
                                for placed in &layout.boards {
                                    let is_sel = selected_board_id.as_deref()
                                        == Some(placed.board_id.as_str());
                                    let chip_lbl = format!("B{}", placed.step_index + 1);
                                    let btn = egui::Button::new(
                                        RichText::new(&chip_lbl)
                                            .font(monob(12.0))
                                            .color(if is_sel { INK } else { INK2 }),
                                    )
                                    .fill(if is_sel { BRAND_BG } else { BG_SURFACE2 })
                                    .stroke(Stroke::new(1.0, if is_sel { BRAND } else { BORDER }))
                                    .corner_radius(CornerRadius::same(5))
                                    .min_size(vec2(34.0, 24.0));
                                    if ui
                                        .add(btn)
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text(format!(
                                            "Center on B{}: {}",
                                            placed.step_index + 1,
                                            board_display_name(&placed.board_id, catalog)
                                        ))
                                        .clicked()
                                    {
                                        *selected_board_id = Some(placed.board_id.clone());
                                        *center_board_id = Some(placed.board_id.clone());
                                    }
                                }
                            });
                        }

                        // 4. Pinned Single `NEXT` Paragon Pickup Card.
                        theme::callout_card(ui, D4_HORADRIC, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            theme::section_label(ui, "Single Next Paragon Node");
                            if let Some(nt) = next_target {
                                let b_name = board_display_name(&nt.board_id, catalog);
                                let node_name = catalog
                                    .paragon_board(&nt.board_id)
                                    .and_then(|b| b.node_at(nt.row, nt.col))
                                    .and_then(|nid| catalog.paragon_node(nid))
                                    .map(nem_diablo4_core::CatalogParagonNode::display_name)
                                    .unwrap_or_else(|| "Paragon Node".to_string());
                                ui.label(
                                    RichText::new(format!(
                                        "B{}: {}",
                                        nt.step_index + 1,
                                        truncate_ellipsis(&node_name, 20)
                                    ))
                                    .font(semi(13.0))
                                    .color(D4_HORADRIC),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} ({}, {})",
                                        truncate_ellipsis(&b_name, 16),
                                        nt.row,
                                        nt.col
                                    ))
                                    .font(mono(12.0))
                                    .color(INK2),
                                );
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if theme::primary_button(ui, "Take Next", !is_preview).clicked()
                                    {
                                        *pending_cmd = Some(SessionCommand::ToggleParagonNode {
                                            board_id: nt.board_id.clone(),
                                            row: nt.row,
                                            col: nt.col,
                                        });
                                    }
                                    if theme::ghost_button(ui, "Focus", 30.0, true).clicked() {
                                        *selected_board_id = Some(nt.board_id.clone());
                                        *focus_cell = Some((nt.board_id.clone(), nt.row, nt.col));
                                    }
                                });
                            } else if layout.boards.is_empty() {
                                ui.label(
                                    RichText::new("No planned Paragon nodes")
                                        .font(body(12.0))
                                        .color(MUTED),
                                );
                            } else {
                                ui.label(
                                    RichText::new("All Planned Nodes Taken")
                                        .font(semi(13.0))
                                        .color(D4_HORADRIC),
                                );
                            }
                        });

                        // 5. Ordered 5-Board Cards (rotation, Glyph level/radius, planned point count).
                        if let Some(step) = active_step {
                            theme::section_label(ui, &format!("Boards ({})", step.boards.len()));
                            for (idx, bd) in step.boards.iter().enumerate() {
                                let is_sel =
                                    selected_board_id.as_deref() == Some(bd.board_id.as_str());
                                let b_name = board_display_name(&bd.board_id, catalog);
                                let g_name = glyph_display_name(bd.glyph_id.as_deref(), catalog);
                                let g_tier = glyph_radius_tier_label(bd.glyph_radius);
                                let planned_cnt = bd.unrotated_cells.len();
                                let taken_cnt = bd
                                    .unrotated_cells
                                    .iter()
                                    .filter(|&&(r, c)| {
                                        allocated.contains(&(bd.board_id.clone(), r, c))
                                    })
                                    .count();
                                let board_done = planned_cnt > 0 && taken_cnt == planned_cnt;

                                let card_resp = Frame::new()
                                    .fill(if is_sel { BRAND_BG } else { BG_SURFACE2 })
                                    .stroke(Stroke::new(
                                        1.0,
                                        if is_sel {
                                            BRAND
                                        } else if board_done {
                                            D4_HORADRIC_BORDER
                                        } else {
                                            BORDER
                                        },
                                    ))
                                    .corner_radius(CornerRadius::same(7))
                                    .inner_margin(Margin::symmetric(8, 6))
                                    .show(ui, |ui| {
                                        ui.set_min_width((content_w - 16.0).max(150.0));
                                        ui.set_max_width((content_w - 16.0).max(150.0));
                                        ui.spacing_mut().item_spacing.y = 3.0;
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "B{}. {}",
                                                    idx + 1,
                                                    truncate_ellipsis(
                                                        &b_name,
                                                        if ledger_w <= 244.0 { 13 } else { 17 }
                                                    )
                                                ))
                                                .font(semi(13.0))
                                                .color(INK),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    theme::tag_badge(
                                                        ui,
                                                        &format!("{}°", bd.rotation_deg),
                                                        if board_done {
                                                            D4_HORADRIC
                                                        } else {
                                                            MUTED
                                                        },
                                                        if board_done {
                                                            D4_HORADRIC_BG
                                                        } else {
                                                            BG_WELL
                                                        },
                                                        if board_done {
                                                            D4_HORADRIC_BORDER
                                                        } else {
                                                            BORDER
                                                        },
                                                    );
                                                },
                                            );
                                        });
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {}",
                                                truncate_ellipsis(&g_name, 15),
                                                g_tier
                                            ))
                                            .font(body(12.0))
                                            .color(D4_GLYPH),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{taken_cnt}/{planned_cnt} pts{}",
                                                if board_done { " · Taken" } else { "" }
                                            ))
                                            .font(mono(12.0))
                                            .color(if board_done { D4_HORADRIC } else { INK2 }),
                                        );
                                    })
                                    .response;

                                let interact = ui.interact(
                                    card_resp.rect,
                                    ui.scope_id().with("paragon_board_card").with(&bd.board_id),
                                    Sense::click(),
                                );
                                if interact
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    *selected_board_id = Some(bd.board_id.clone());
                                    *center_board_id = Some(bd.board_id.clone());
                                }
                            }
                        }
                    });
            });

        // Pinned Footer: `Mark Board Taken`, `Mark Step Taken`, and `Reset`.
        let (div2, _) = ui.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
        ui.painter().rect_filled(div2, 0.0, ROW_LINE);
        Frame::new()
            .fill(BG_PANEL_HEADER)
            .corner_radius(CornerRadius {
                nw: 0,
                ne: 0,
                sw: 9,
                se: 9,
            })
            .inner_margin(Margin::symmetric(pad_x as i8, 7))
            .show(ui, |ui| {
                ui.set_min_width(content_w);
                ui.set_max_width(content_w);
                ui.spacing_mut().item_spacing.y = 5.0;

                let has_selected_board = selected_board_id.is_some() && !layout.boards.is_empty();
                let can_mutate = !is_preview && !layout.boards.is_empty();
                let board_btn = ui.add_sized(
                    vec2(content_w, 28.0),
                    egui::Button::new(RichText::new("Mark Board Taken").font(semi(13.0)).color(
                        if can_mutate && has_selected_board {
                            theme::INK_ON_BRAND
                        } else {
                            theme::INK_DIM
                        },
                    ))
                    .fill(if can_mutate && has_selected_board {
                        BRAND
                    } else {
                        theme::BG_SURFACE_HI
                    })
                    .stroke(Stroke::new(
                        1.0,
                        if can_mutate && has_selected_board {
                            BRAND
                        } else {
                            BORDER
                        },
                    ))
                    .corner_radius(CornerRadius::same(6)),
                );
                if can_mutate
                    && has_selected_board
                    && board_btn
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    && let Some(bid) = selected_board_id.clone()
                {
                    *pending_cmd = Some(SessionCommand::MarkParagonBoardTaken { board_id: bid });
                }

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if theme::ghost_button(ui, "Mark Step Taken", 28.0, can_mutate).clicked() {
                        *pending_cmd = Some(SessionCommand::MarkParagonStepTaken);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::ghost_button(ui, "Reset", 28.0, !is_preview).clicked() {
                            *pending_cmd = Some(SessionCommand::ResetParagonAllocations);
                        }
                    });
                });
            });
    });
}
