//! Tab 2 (`2. Skill Tree`) offline interactive vector canvas and permanently
//! docked right-hand Skill Step Ledger (`276px` at `>=1120px`, `240px` below,
//! zero floating canvas overlays).

use std::collections::{BTreeMap, HashMap};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};
use nem_diablo4_core::{
    CatalogSkillNode, CatalogSkillTree, SessionCommand, SkillTreeStep, hit_test_skill_node,
    load_embedded_catalog,
};

use crate::app::CompanionApp;
use crate::canvas_camera::CanvasCamera;
use crate::theme::{
    self, BG_INPUT, BG_PANEL_HEADER, BG_SURFACE2, BG_VOID, BG_WELL, BORDER, BORDER_HI, BRAND,
    BRAND_BG, BRONZE, D4_GREATER_AFFIX, D4_HORADRIC, D4_HORADRIC_BG, D4_HORADRIC_BORDER, D4_RARE,
    D4_RARE_BG, D4_RARE_BORDER, INK, INK2, MUTED, ROW_LINE, body, display, mono, monob, semi,
    truncate_ellipsis,
};
use crate::window_mode::{RAIL_BREAKPOINT_W, compute_ledger_width};

const SKILL_MIN_ZOOM: f32 = 0.02;
const SKILL_MAX_ZOOM: f32 = 0.45;
const SKILL_FOCUS_ZOOM: f32 = 0.14;

/// Persistent per-session UI state for Tab 2 (`2. Skill Tree`).
#[derive(Debug, Clone, Default)]
pub struct SkillTreeUiState {
    pub camera: CanvasCamera,
    pub search_query: String,
    pub last_canvas_rect: Option<Rect>,
}

impl SkillTreeUiState {
    /// Projects a world-space Skill Tree coordinate into the last painted screen position.
    pub fn screen_pos_for_world(&self, world: (f32, f32)) -> Option<Pos2> {
        let rect = self.last_canvas_rect?;
        if !self.camera.initialized {
            return None;
        }
        Some(self.camera.world_to_screen(rect, world))
    }
}

/// Computes world bounding box `(min_x, min_y, max_x, max_y)` for a class skill tree.
fn compute_tree_bounds(tree: &CatalogSkillTree) -> Option<(f32, f32, f32, f32)> {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for node in &tree.nodes {
        if node.x.is_finite() && node.y.is_finite() {
            min_x = min_x.min(node.x);
            min_y = min_y.min(node.y);
            max_x = max_x.max(node.x);
            max_y = max_y.max(node.y);
        }
    }

    if !min_x.is_finite() || !max_x.is_finite() || max_x <= min_x || max_y <= min_y {
        return None;
    }
    // Add modest node-radius margin around extreme nodes.
    let pad = 260.0;
    Some((min_x - pad, min_y - pad, max_x + pad, max_y + pad))
}

/// Computes effective target ranks capped strictly to the active profile's point budget.
fn budget_capped_target_ranks(step: &SkillTreeStep, budget: u8) -> BTreeMap<String, u8> {
    if step.allocations.is_empty() {
        return step.target_ranks.clone();
    }
    let limit = if budget == 0 {
        step.allocations.len()
    } else {
        usize::from(budget)
    };
    let mut ranks = BTreeMap::new();
    for node_id in step.allocations.iter().take(limit) {
        let entry = ranks.entry(node_id.clone()).or_insert(0u8);
        *entry = entry.saturating_add(1);
    }
    ranks
}

fn clean_skill_desc(raw: &str) -> String {
    let cleaned = nem_diablo4_core::sanitize_d4_display_text(raw);
    truncate_ellipsis(&cleaned, 240)
}

/// Renders Tab 2 (`2. Skill Tree`): full-area pan/zoom vector Skill Tree canvas
/// beside the permanently docked right-hand Skill Step Ledger (`276px` / `240px`).
pub fn render_skill_tree_tab(
    app: &mut CompanionApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    window_w: f32,
    work_w: f32,
    work_h: f32,
) {
    let catalog = load_embedded_catalog();
    let build = app.session.active_build().clone();
    let profile = app.session.active_profile().clone();
    let progress = app.session.active_progress().clone();
    let next_target = app.session.next_skill_node();
    let refund_count = app.session.skill_refund_count();

    let active_step_idx = if profile.skill_steps.is_empty() {
        0
    } else {
        progress
            .skill_step_cursor
            .min(profile.skill_steps.len() - 1)
    };
    let active_step = profile.skill_steps.get(active_step_idx).cloned();
    let budget = if profile.skill_point_budget > 0 {
        profile.skill_point_budget
    } else {
        active_step
            .as_ref()
            .map(|s| u8::try_from(s.allocations.len().min(usize::from(u8::MAX))).unwrap_or(u8::MAX))
            .unwrap_or(0)
    };

    let target_ranks = active_step
        .as_ref()
        .map(|s| budget_capped_target_ranks(s, budget))
        .unwrap_or_default();

    let allocated_in_budget: usize = target_ranks
        .iter()
        .map(|(nid, &target)| {
            let alloc = progress
                .allocated_skill_nodes
                .get(nid)
                .copied()
                .unwrap_or(0);
            usize::from(alloc.min(target))
        })
        .sum();
    let total_budget_points: usize = target_ranks.values().map(|&r| usize::from(r)).sum();

    let tree = catalog.class_skill_tree(build.class);
    let node_by_id: HashMap<String, &CatalogSkillNode> = tree
        .map(|t| t.nodes.iter().map(|n| (n.id.to_string(), n)).collect())
        .unwrap_or_default();

    let ledger_w = compute_ledger_width(window_w);
    let gap = if window_w >= RAIL_BREAKPOINT_W {
        10.0
    } else {
        8.0
    };
    let canvas_panel_w = (work_w - gap - ledger_w).floor().max(220.0);

    let mut pending_cmd: Option<SessionCommand> = None;
    let mut focus_world: Option<(f32, f32)> = None;
    let mut request_fit = false;

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // -----------------------------------------------------------------
        // LEFT: Vector Skill Tree Canvas Panel (zero floating overlays)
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

                    // Docked Canvas Header Bar (sits above canvas, never overlaps nodes).
                    let title_str = format!(
                        "{} Skill Tree · {}",
                        build.class.display_name(),
                        profile.display_name
                    );
                    theme::panel_header_row(ui, inner_w, 10, 7, &title_str, |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if theme::ghost_button(ui, "Fit", 24.0, true)
                            .on_hover_text("Reset Skill Tree zoom & center")
                            .clicked()
                        {
                            request_fit = true;
                        }
                        let budget_label =
                            format!("{allocated_in_budget}/{total_budget_points} ({budget}p Cap)");
                        let (bfg, bbg, bbd) = if profile.phase.is_leveling() {
                            (D4_HORADRIC, D4_HORADRIC_BG, D4_HORADRIC_BORDER)
                        } else {
                            (BRAND, BRAND_BG, BRAND)
                        };
                        theme::tag_badge(ui, &budget_label, bfg, bbg, bbd);
                        if refund_count > 0 {
                            theme::tag_badge(
                                ui,
                                &format!("Refunds: {refund_count}"),
                                D4_RARE,
                                D4_RARE_BG,
                                D4_RARE_BORDER,
                            );
                        }
                    });

                    // Full-height interactive vector canvas viewport.
                    let canvas_h = ui.available_height().max(120.0);
                    let (canvas_rect, resp) =
                        ui.allocate_exact_size(vec2(inner_w, canvas_h), Sense::click_and_drag());
                    app.skill_tree_ui.last_canvas_rect = Some(canvas_rect);

                    if let Some(tree) = tree {
                        let fit_key = format!("{}:{:?}", build.id, build.class);
                        if !app.skill_tree_ui.camera.initialized
                            || app.skill_tree_ui.camera.fit_key != fit_key
                            || request_fit
                        {
                            let bounds = compute_tree_bounds(tree);
                            if app.skill_tree_ui.camera.fit_bounds(
                                canvas_rect,
                                bounds,
                                20.0,
                                SKILL_MIN_ZOOM,
                                SKILL_MAX_ZOOM,
                            ) {
                                app.skill_tree_ui.camera.fit_key = fit_key;
                            }
                        }

                        // Click-drag pan.
                        if resp.dragged() {
                            app.skill_tree_ui
                                .camera
                                .pan_by_screen_delta(resp.drag_delta());
                        }

                        // Cursor-centered scroll-wheel zoom.
                        if resp.hovered() {
                            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
                            if scroll_y.abs() > 0.1 {
                                let factor = (1.0 + scroll_y * 0.0025).clamp(0.75, 1.35);
                                let cursor = ui
                                    .input(|i| i.pointer.hover_pos())
                                    .unwrap_or_else(|| canvas_rect.center());
                                app.skill_tree_ui.camera.zoom_at_screen_pos(
                                    canvas_rect,
                                    cursor,
                                    factor,
                                    SKILL_MIN_ZOOM,
                                    SKILL_MAX_ZOOM,
                                );
                            }
                        }

                        // Hit-testing via `nem_diablo4_core::hit_test_skill_node`.
                        let zoom = app.skill_tree_ui.camera.zoom.max(SKILL_MIN_ZOOM);
                        let hit_radius = (135.0_f32).max(20.0 / zoom);
                        let hover_node_id = resp
                            .hover_pos()
                            .filter(|p| canvas_rect.contains(*p))
                            .and_then(|pos| {
                                let world =
                                    app.skill_tree_ui.camera.screen_to_world(canvas_rect, pos);
                                hit_test_skill_node(tree, world, hit_radius)
                            });

                        if resp.clicked()
                            && let Some(click_pos) = resp.interact_pointer_pos()
                            && canvas_rect.contains(click_pos)
                        {
                            let world = app
                                .skill_tree_ui
                                .camera
                                .screen_to_world(canvas_rect, click_pos);
                            if let Some(clicked_id) = hit_test_skill_node(tree, world, hit_radius) {
                                pending_cmd = Some(SessionCommand::ToggleSkillNode {
                                    node_id: clicked_id,
                                });
                            }
                        }

                        // Paint background, subtle grid, cornered edges, nodes, and single NEXT badge.
                        paint_skill_tree_canvas(
                            ui,
                            canvas_rect,
                            tree,
                            &app.skill_tree_ui.camera,
                            &target_ranks,
                            &progress.allocated_skill_nodes,
                            next_target.as_ref().map(|t| t.node_id.as_str()),
                            hover_node_id.as_deref(),
                            app.skill_tree_ui.search_query.trim(),
                        );

                        // Hover cursor & instant tooltip (skill name, rank, level req, description).
                        if let Some(hid) = hover_node_id.as_deref()
                            && let Some(node) = node_by_id.get(hid)
                        {
                            let alloc = progress
                                .allocated_skill_nodes
                                .get(hid)
                                .copied()
                                .unwrap_or(0);
                            let target = target_ranks.get(hid).copied().unwrap_or(0);
                            let is_next = next_target.as_ref().is_some_and(|t| t.node_id == hid);
                            let desc = clean_skill_desc(&node.description);
                            resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
                            if !resp.dragged() {
                                egui::Tooltip::always_open(
                                    ctx.clone(),
                                    resp.layer_id,
                                    ui.scope_id().with("d4_skill_node_hover_tooltip"),
                                    egui::PopupAnchor::Pointer,
                                )
                                .show(|ui| {
                                    ui.set_max_width(300.0);
                                    ui.spacing_mut().item_spacing.y = 4.0;
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&node.name).font(semi(14.0)).color(INK),
                                        );
                                        if is_next {
                                            theme::tag_badge(
                                                ui,
                                                "NEXT TARGET",
                                                D4_HORADRIC,
                                                D4_HORADRIC_BG,
                                                D4_HORADRIC_BORDER,
                                            );
                                        }
                                    });
                                    let rank_line = if target > 0 {
                                        format!(
                                            "Rank {alloc}/{target} (Max {}) · Req Lv {}",
                                            node.max_ranks.max(target),
                                            node.required_level.max(1)
                                        )
                                    } else {
                                        format!(
                                            "Rank {alloc}/{} · Req Lv {}",
                                            node.max_ranks.max(1),
                                            node.required_level.max(1)
                                        )
                                    };
                                    ui.label(
                                        RichText::new(rank_line).font(mono(12.0)).color(BRONZE),
                                    );
                                    if !desc.is_empty() {
                                        ui.label(RichText::new(desc).font(body(12.0)).color(INK2));
                                    }
                                    ui.label(
                                        RichText::new("Click node to toggle allocated rank")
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
                    } else {
                        let p = ui.painter_at(canvas_rect);
                        p.rect_filled(canvas_rect, 0.0, BG_VOID);
                        p.text(
                            canvas_rect.center(),
                            Align2::CENTER_CENTER,
                            "Skill tree catalog unavailable for this class.",
                            body(14.0),
                            MUTED,
                        );
                    }
                });
            },
        );

        // -----------------------------------------------------------------
        // RIGHT: Permanently Docked Skill Step Ledger (276px / 240px)
        // -----------------------------------------------------------------
        ui.allocate_ui_with_layout(
            vec2(ledger_w, work_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_size(vec2(ledger_w, work_h));
                ui.set_max_size(vec2(ledger_w, work_h));

                render_skill_step_ledger(
                    ui,
                    ledger_w,
                    work_h,
                    &build,
                    &profile,
                    &progress.allocated_skill_nodes,
                    active_step.as_ref(),
                    active_step_idx,
                    budget,
                    next_target.as_ref(),
                    refund_count,
                    &node_by_id,
                    &mut app.skill_tree_ui.search_query,
                    &mut pending_cmd,
                    &mut focus_world,
                );
            },
        );
    });

    if let Some(world) = focus_world {
        let target_zoom = app.skill_tree_ui.camera.zoom.max(SKILL_FOCUS_ZOOM);
        app.skill_tree_ui.camera.center_on(world, Some(target_zoom));
    }

    if let Some(cmd) = pending_cmd {
        let _ = app.dispatch(ctx, cmd);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_skill_tree_canvas(
    ui: &mut Ui,
    canvas_rect: Rect,
    tree: &CatalogSkillTree,
    camera: &CanvasCamera,
    target_ranks: &BTreeMap<String, u8>,
    allocated: &BTreeMap<String, u8>,
    next_node_id: Option<&str>,
    hovered_node_id: Option<&str>,
    search_query: &str,
) {
    let p = ui.painter().with_clip_rect(canvas_rect);

    // 1. Deep Obsidian backdrop + subtle subtle achromatic grid.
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
    let grid_step = 32.0_f32;
    let grid_stroke = Stroke::new(1.0, Color32::from_rgb(0x14, 0x14, 0x14));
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

    let q_lower = search_query.to_ascii_lowercase();

    // 2. Cornered/bend vector edges (`connections[].corners`).
    for conn in &tree.connections {
        let (Some(n1), Some(n2)) = (
            tree.nodes.get(conn.from_index),
            tree.nodes.get(conn.to_index),
        ) else {
            continue;
        };
        let id1 = n1.id.to_string();
        let id2 = n2.id.to_string();
        let alloc1 = allocated.get(&id1).copied().unwrap_or(0) > 0;
        let alloc2 = allocated.get(&id2).copied().unwrap_or(0) > 0;
        let plan1 = target_ranks.contains_key(&id1) || n1.is_root;
        let plan2 = target_ranks.contains_key(&id2) || n2.is_root;

        let (stroke_color, stroke_w) = if alloc1 && alloc2 {
            (BRAND, 2.4)
        } else if plan1
            && plan2
            && (target_ranks.contains_key(&id1) || target_ranks.contains_key(&id2))
        {
            (Color32::from_rgb(0x6B, 0x52, 0x3D), 1.8)
        } else {
            (Color32::from_rgb(0x23, 0x23, 0x23), 1.2)
        };

        let mut pts = Vec::with_capacity(conn.corners.len() + 2);
        pts.push(camera.world_to_screen(canvas_rect, (n1.x, n1.y)));
        for &(cx, cy) in &conn.corners {
            pts.push(camera.world_to_screen(canvas_rect, (cx, cy)));
        }
        pts.push(camera.world_to_screen(canvas_rect, (n2.x, n2.y)));
        p.add(egui::Shape::line(pts, Stroke::new(stroke_w, stroke_color)));
    }

    // 3. Nodes (hubs, out-of-budget, planned, allocated, search match, hover).
    let mut next_screen_callout: Option<(Pos2, f32, &CatalogSkillNode)> = None;

    for node in &tree.nodes {
        let screen = camera.world_to_screen(canvas_rect, (node.x, node.y));
        if !canvas_rect.expand(80.0).contains(screen) {
            continue;
        }
        let id_str = node.id.to_string();
        let alloc = allocated.get(&id_str).copied().unwrap_or(0);
        let target = target_ranks.get(&id_str).copied().unwrap_or(0);
        let is_planned = target > 0;
        let is_taken = alloc > 0;
        let is_next = next_node_id == Some(id_str.as_str());
        let is_hover = hovered_node_id == Some(id_str.as_str());
        let is_search_match = !q_lower.is_empty()
            && (node.name.to_ascii_lowercase().contains(&q_lower)
                || node.description.to_ascii_lowercase().contains(&q_lower));

        let world_r = if node.is_root && node.max_ranks == 0 {
            62.0
        } else if node.max_ranks >= 5 {
            106.0
        } else {
            84.0
        };
        let screen_r = (world_r * camera.zoom).clamp(
            if is_next {
                9.0
            } else if is_planned || is_taken || is_search_match {
                5.5
            } else {
                3.2
            },
            26.0,
        );

        let (fill, border_col, border_w) = if is_next {
            (D4_HORADRIC_BG, D4_HORADRIC, 2.4)
        } else if is_taken {
            (BRAND_BG, BRAND, 2.2)
        } else if is_search_match {
            (Color32::from_rgb(0x26, 0x20, 0x0D), D4_GREATER_AFFIX, 2.2)
        } else if is_planned {
            (
                Color32::from_rgb(0x1C, 0x1C, 0x1C),
                Color32::from_rgb(0x7A, 0x7A, 0x7A),
                1.6,
            )
        } else if node.is_root && node.max_ranks == 0 {
            (
                Color32::from_rgb(0x15, 0x15, 0x15),
                Color32::from_rgb(0x2D, 0x2D, 0x2D),
                1.0,
            )
        } else {
            (
                Color32::from_rgb(0x12, 0x12, 0x12),
                Color32::from_rgb(0x2C, 0x2C, 0x2C),
                1.0,
            )
        };

        if is_search_match {
            p.circle_stroke(screen, screen_r + 4.5, Stroke::new(1.8, D4_GREATER_AFFIX));
        }
        if is_hover {
            p.circle_stroke(screen, screen_r + 3.0, Stroke::new(1.8, INK));
        }

        p.circle_filled(screen, screen_r, fill);
        p.circle_stroke(screen, screen_r, Stroke::new(border_w, border_col));

        // Draw rank text when node is large enough to hold a 12px label cleanly.
        if screen_r >= 13.0 && (is_planned || is_taken || is_next) {
            let rank_txt = if target > 0 {
                format!("{alloc}/{target}")
            } else {
                format!("{alloc}")
            };
            p.text(
                screen,
                Align2::CENTER_CENTER,
                rank_txt,
                monob(12.0),
                if is_taken || is_next { INK } else { INK2 },
            );
        }

        // Draw skill name label below node when zoomed in or search-matched (strictly >=12px).
        let show_label =
            is_search_match || is_hover || (screen_r >= 12.0 && (is_planned || is_taken));
        if show_label && !is_next {
            p.text(
                pos2(screen.x, screen.y + screen_r + 10.0),
                Align2::CENTER_CENTER,
                truncate_ellipsis(&node.name, 18),
                semi(12.0),
                if is_search_match {
                    D4_GREATER_AFFIX
                } else if is_taken {
                    INK
                } else {
                    INK2
                },
            );
        }

        if is_next {
            next_screen_callout = Some((screen, screen_r, node));
        }
    }

    // 4. Strictly ONE `NEXT` ring highlight + pill badge painted on top so it is never obscured.
    if let Some((screen, screen_r, node)) = next_screen_callout {
        p.circle_stroke(screen, screen_r + 6.0, Stroke::new(2.0, D4_HORADRIC));
        p.circle_stroke(
            screen,
            screen_r + 10.0,
            Stroke::new(1.0, D4_HORADRIC_BORDER),
        );

        let badge_w = 46.0;
        let badge_h = 20.0;
        let badge_center_y = (screen.y - screen_r - 18.0)
            .clamp(canvas_rect.top() + 14.0, canvas_rect.bottom() - 14.0);
        let badge_center_x = screen
            .x
            .clamp(canvas_rect.left() + 28.0, canvas_rect.right() - 28.0);
        let badge_rect =
            Rect::from_center_size(pos2(badge_center_x, badge_center_y), vec2(badge_w, badge_h));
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

        let label_y = (screen.y + screen_r + 12.0).min(canvas_rect.bottom() - 10.0);
        p.text(
            pos2(badge_center_x, label_y),
            Align2::CENTER_CENTER,
            truncate_ellipsis(&node.name, 20),
            semi(12.0),
            D4_HORADRIC,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_skill_step_ledger(
    ui: &mut Ui,
    ledger_w: f32,
    work_h: f32,
    build: &nem_diablo4_core::BuildPack,
    profile: &nem_diablo4_core::ProgressionProfile,
    allocated: &BTreeMap<String, u8>,
    active_step: Option<&SkillTreeStep>,
    active_step_idx: usize,
    budget: u8,
    next_target: Option<&nem_diablo4_core::NextSkillTarget>,
    refund_count: usize,
    node_by_id: &HashMap<String, &CatalogSkillNode>,
    search_query: &mut String,
    pending_cmd: &mut Option<SessionCommand>,
    focus_world: &mut Option<(f32, f32)>,
) {
    theme::panel_frame().show(ui, |ui| {
        let inner_w = (ledger_w - 2.0).max(200.0);
        let inner_h = (work_h - 2.0).max(200.0);
        ui.set_min_size(vec2(inner_w, inner_h));
        ui.set_max_size(vec2(inner_w, inner_h));
        ui.spacing_mut().item_spacing.y = 0.0;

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
                    ui.label(RichText::new("Skill Step Ledger").font(display(15.0)).color(INK));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::tag_badge(
                            ui,
                            &format!("{budget}p Cap"),
                            INK2,
                            BG_WELL,
                            BORDER,
                        );
                    });
                });
            });
        let (div1, _) = ui.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
        ui.painter().rect_filled(div1, 0.0, ROW_LINE);

        let footer_h = 46.0;
        let body_h = (inner_h - 40.0 - footer_h - 2.0).max(80.0);
        let pad_x = if ledger_w <= 244.0 { 8.0 } else { 10.0 };
        let scroll_gutter = ui.spacing().scroll.allocated_width().ceil() + 4.0;
        let content_w = (inner_w - pad_x * 2.0 - scroll_gutter).floor().max(150.0);

        // Scrollable Ledger Body.
        ScrollArea::vertical()
            .id_salt("d4_tab2_skill_ledger_scroll")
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

                        // 1. Skill Search Input.
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let clear_w = if search_query.is_empty() { 0.0 } else { 28.0 };
                            let input_w = (content_w - clear_w - 4.0).max(120.0);
                            ui.add_sized(
                                vec2(input_w, 26.0),
                                egui::TextEdit::singleline(search_query)
                                    .hint_text("Filter skills...")
                                    .font(body(13.0))
                                    .background_color(BG_INPUT),
                            );
                            if !search_query.is_empty()
                                && theme::ghost_button(ui, "X", 26.0, true).clicked()
                            {
                                search_query.clear();
                            }
                        });

                        let q_lower = search_query.trim().to_ascii_lowercase();
                        if !q_lower.is_empty() {
                            let mut matches: Vec<&CatalogSkillNode> = node_by_id
                                .values()
                                .copied()
                                .filter(|n| {
                                    !n.is_root
                                        && (n.name.to_ascii_lowercase().contains(&q_lower)
                                            || n.description.to_ascii_lowercase().contains(&q_lower))
                                })
                                .collect();
                            matches.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
                            ui.label(
                                RichText::new(format!("{} matching node(s)", matches.len()))
                                    .font(mono(12.0))
                                    .color(D4_GREATER_AFFIX),
                            );
                            for m in matches.into_iter().take(6) {
                                if theme::ghost_button(
                                    ui,
                                    &truncate_ellipsis(&m.name, 24),
                                    24.0,
                                    true,
                                )
                                .clicked()
                                {
                                    *focus_world = Some((m.x, m.y));
                                }
                            }
                        }

                        // 2. Pinned Single `NEXT` Pickup Card.
                        theme::callout_card(ui, D4_HORADRIC, |ui| {
                            ui.spacing_mut().item_spacing.y = 5.0;
                            theme::section_label(ui, "Single Next Pickup (Point 1+)");
                            if let Some(target) = next_target {
                                let node = node_by_id.get(&target.node_id).copied();
                                let skill_name = node
                                    .map(|n| n.name.as_str())
                                    .unwrap_or(target.node_id.as_str());
                                ui.label(
                                    RichText::new(format!(
                                        "{} (Rank {}/{})",
                                        truncate_ellipsis(skill_name, 22),
                                        target.current_rank,
                                        target.target_rank
                                    ))
                                    .font(semi(14.0))
                                    .color(D4_HORADRIC),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "Point #{} of {budget}p stage budget",
                                        target.point_index + 1
                                    ))
                                    .font(mono(12.0))
                                    .color(INK2),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
                                    let take_lbl = format!(
                                        "Take {}",
                                        truncate_ellipsis(
                                            skill_name,
                                            if ledger_w <= 244.0 { 10 } else { 14 }
                                        )
                                    );
                                    if theme::primary_button(ui, &take_lbl, true).clicked() {
                                        *pending_cmd = Some(SessionCommand::ToggleSkillNode {
                                            node_id: target.node_id.clone(),
                                        });
                                    }
                                    if let Some(n) = node
                                        && theme::ghost_button(ui, "Focus", 30.0, true).clicked()
                                    {
                                        *focus_world = Some((n.x, n.y));
                                    }
                                });
                            } else {
                                ui.label(
                                    RichText::new("Stage Budget Complete")
                                        .font(semi(14.0))
                                        .color(D4_HORADRIC),
                                );
                                ui.label(
                                    RichText::new("All planned points in this snapshot are taken.")
                                        .font(body(12.0))
                                        .color(MUTED),
                                );
                            }
                        });

                        // 3. Respec Refund Readout (when `skill_refund_count() > 0`).
                        if refund_count > 0 {
                            Frame::new()
                                .fill(D4_RARE_BG)
                                .stroke(Stroke::new(1.0, D4_RARE_BORDER))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    ui.set_width((content_w - 16.0).max(150.0));
                                    ui.label(
                                        RichText::new(format!(
                                            "Respec Refunds: {refund_count} rank(s)"
                                        ))
                                        .font(semi(13.0))
                                        .color(D4_RARE),
                                    );
                                    ui.label(
                                        RichText::new(
                                            "Extra ranks above active step snapshot. Use Mark Step Taken to replace.",
                                        )
                                        .font(body(12.0))
                                        .color(INK2),
                                    );
                                });
                        }

                        // 4. Step Cursor Scrubber + Ordered Steps / Leveling Slices List.
                        if profile.skill_steps.len() > 1 {
                            theme::section_label(ui, "Step Cursor");
                            let total_steps = profile.skill_steps.len();
                            render_step_scrubber_row(
                                ui,
                                content_w,
                                active_step_idx,
                                total_steps,
                                "Step",
                                |new_idx| {
                                    *pending_cmd = Some(SessionCommand::SetSkillStepCursor {
                                        step_idx: new_idx,
                                    });
                                },
                            );
                            for (idx, st) in profile.skill_steps.iter().enumerate() {
                                let selected = idx == active_step_idx;
                                let pts = st.allocations.len();
                                if render_ledger_step_row(
                                    ui,
                                    content_w,
                                    &st.display_name,
                                    &format!("{pts}p"),
                                    selected,
                                    profile.phase.is_leveling(),
                                ) {
                                    *pending_cmd =
                                        Some(SessionCommand::SetSkillStepCursor { step_idx: idx });
                                }
                            }
                        } else if profile.phase.is_leveling() {
                            let lvl_profiles: Vec<&nem_diablo4_core::ProgressionProfile> = build
                                .profiles
                                .iter()
                                .filter(|p| p.phase.is_leveling())
                                .collect();
                            if !lvl_profiles.is_empty() {
                                theme::section_label(ui, "Leveling Stage Cursor");
                                let cur_idx = lvl_profiles
                                    .iter()
                                    .position(|p| p.id == profile.id)
                                    .unwrap_or(0);
                                render_step_scrubber_row(
                                    ui,
                                    content_w,
                                    cur_idx,
                                    lvl_profiles.len(),
                                    "Stage",
                                    |new_idx| {
                                        if let Some(target_p) = lvl_profiles.get(new_idx) {
                                            *pending_cmd = Some(SessionCommand::SelectProfile {
                                                profile_id: target_p.id.clone(),
                                            });
                                        }
                                    },
                                );
                                for p in &lvl_profiles {
                                    let selected = p.id == profile.id;
                                    if render_ledger_step_row(
                                        ui,
                                        content_w,
                                        &p.display_name,
                                        &format!("{}p", p.skill_point_budget),
                                        selected,
                                        true,
                                    ) {
                                        *pending_cmd = Some(SessionCommand::SelectProfile {
                                            profile_id: p.id.clone(),
                                        });
                                    }
                                }
                            }
                        } else {
                            theme::section_label(ui, "Active Skill Step");
                            render_step_scrubber_row(ui, content_w, 0, 1, "Step", |_| {});
                        }

                        // 5. Ordered Step Allocation Queue (capped to active budget).
                        if let Some(step) = active_step {
                            theme::section_label(ui, "Ordered Pickups");
                            let mut seen_ranks: BTreeMap<&str, u8> = BTreeMap::new();
                            let limit = if budget == 0 {
                                step.allocations.len()
                            } else {
                                usize::from(budget)
                            };
                            for (idx, nid) in step.allocations.iter().take(limit).enumerate() {
                                let req_rank = {
                                    let e = seen_ranks.entry(nid.as_str()).or_insert(0);
                                    *e = e.saturating_add(1);
                                    *e
                                };
                                let node = node_by_id.get(nid).copied();
                                let name = node.map(|n| n.name.as_str()).unwrap_or(nid.as_str());
                                if !q_lower.is_empty()
                                    && !name.to_ascii_lowercase().contains(&q_lower)
                                {
                                    continue;
                                }
                                let current = allocated.get(nid).copied().unwrap_or(0);
                                let taken = current >= req_rank;
                                let is_next_pt = next_target.is_some_and(|t| t.point_index == idx);
                                let row_lbl = format!(
                                    "#{} {}",
                                    idx + 1,
                                    truncate_ellipsis(name, if ledger_w <= 244.0 { 15 } else { 19 })
                                );
                                let right_lbl = if taken {
                                    format!("R{req_rank} OK")
                                } else if is_next_pt {
                                    format!("-> R{req_rank}")
                                } else {
                                    format!("R{req_rank}")
                                };
                                if render_ordered_pickup_row(
                                    ui,
                                    content_w,
                                    &row_lbl,
                                    &right_lbl,
                                    taken,
                                    is_next_pt,
                                ) {
                                    if let Some(n) = node {
                                        *focus_world = Some((n.x, n.y));
                                    }
                                    *pending_cmd = Some(SessionCommand::ToggleSkillNode {
                                        node_id: nid.clone(),
                                    });
                                }
                            }
                        }
                    });
            });

        // Pinned Footer: `Mark Step Taken` + `Reset`.
        let footer_w = (inner_w - pad_x * 2.0).max(160.0);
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
            .inner_margin(Margin::symmetric(pad_x as i8, 8))
            .show(ui, |ui| {
                ui.set_min_width(footer_w);
                ui.set_max_width(footer_w);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if theme::primary_button(ui, "Mark Step Taken", true)
                        .on_hover_text("Replace allocated ranks with this step snapshot")
                        .clicked()
                    {
                        *pending_cmd = Some(SessionCommand::MarkSkillStepTaken);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::ghost_button(ui, "Reset", 30.0, true)
                            .on_hover_text("Clear all allocated skill ranks")
                            .clicked()
                        {
                            *pending_cmd = Some(SessionCommand::ResetSkillAllocations);
                        }
                    });
                });
            });
    });
}

fn render_step_scrubber_row(
    ui: &mut Ui,
    width: f32,
    current_idx: usize,
    total: usize,
    kind: &str,
    mut on_change: impl FnMut(usize),
) {
    let can_prev = current_idx > 0;
    let can_next = current_idx + 1 < total;
    ui.horizontal(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.x = 6.0;
        if theme::ghost_button(ui, "<", 24.0, can_prev).clicked() && can_prev {
            on_change(current_idx - 1);
        }
        ui.label(
            RichText::new(format!("{kind} {} / {}", current_idx + 1, total.max(1)))
                .font(mono(12.0))
                .color(INK2),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::ghost_button(ui, ">", 24.0, can_next).clicked() && can_next {
                on_change(current_idx + 1);
            }
        });
    });
}

fn render_ledger_step_row(
    ui: &mut Ui,
    width: f32,
    label: &str,
    right_tag: &str,
    selected: bool,
    is_leveling: bool,
) -> bool {
    let (fill, border, fg) = if selected {
        if is_leveling {
            (D4_HORADRIC_BG, D4_HORADRIC_BORDER, D4_HORADRIC)
        } else {
            (BRAND_BG, BRAND, INK)
        }
    } else {
        (BG_SURFACE2, BORDER, INK2)
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(6), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(
            1.0,
            if resp.hovered() && !selected {
                BORDER_HI
            } else {
                border
            },
        ),
        StrokeKind::Inside,
    );
    p.text(
        pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        truncate_ellipsis(label, if width <= 230.0 { 18 } else { 22 }),
        semi(12.0),
        fg,
    );
    p.text(
        pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        right_tag,
        mono(12.0),
        if selected { fg } else { MUTED },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn render_ordered_pickup_row(
    ui: &mut Ui,
    width: f32,
    label: &str,
    right_tag: &str,
    taken: bool,
    is_next: bool,
) -> bool {
    let (fill, border, fg) = if is_next {
        (D4_HORADRIC_BG, D4_HORADRIC, D4_HORADRIC)
    } else if taken {
        (BRAND_BG, Color32::from_rgb(0x5A, 0x3A, 0x22), INK)
    } else {
        (BG_WELL, BORDER, INK2)
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 25.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(5), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(
            1.0,
            if resp.hovered() && !is_next {
                BORDER_HI
            } else {
                border
            },
        ),
        StrokeKind::Inside,
    );
    p.text(
        pos2(rect.left() + 7.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        body(12.0),
        fg,
    );
    p.text(
        pos2(rect.right() - 7.0, rect.center().y),
        Align2::RIGHT_CENTER,
        right_tag,
        monob(12.0),
        if is_next {
            D4_HORADRIC
        } else if taken {
            BRAND
        } else {
            MUTED
        },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
