//! Tab 4 (`4. Gear & Trade`) locked `Hybrid B+A` layout:
//! - Single-row full-width top **Loot Filter Preset** copy strip (bundled Maxroll
//!   `Light / Medium / Strict`, `0`-filter empty state, custom presets, 1-click
//!   `Copy Code`, char count readout, Add/Edit/Delete modal trigger, and
//!   `>=1120px` in-game import hint).
//! - Responsive 50/50 split pairing the class-adaptive spatial **Paper Doll** +
//!   inline 7-slot **Talisman & Charms** tray with the stacked 3-section
//!   phase-aware **Slot Inspector** (`Target Item` -> `diablo.trade` Deep-Link
//!   CTA & 1-Click Affix Copy Chips -> Phase-Scoped Interactive `SlotChecklist`).

use std::collections::BTreeMap;

use eframe::egui::{
    self, Align2, CornerRadius, Frame, Margin, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, pos2, scroll_area::ScrollBarVisibility, vec2,
};
use nem_diablo4_core::{
    ChecklistFlag, ClassId, CompiledD4Catalog, GearSlotId, ItemRarity, LootFilterPreset,
    PaperDollSlotId, ProgressionProfile, SessionCommand, SlotChecklist, TalismanSlotId,
    TargetAffix, TargetItem, TradeMode, TradeRealm, WeaponLayout, build_trade_deep_link,
    load_embedded_catalog,
};

use crate::app::{ActiveModal, CompanionApp};
use crate::command_rail::format_endgame_profile_label;
use crate::paper_doll::{
    ARMOR_JEWELRY_ROWS, summarize_sockets, summarize_talisman_sets, talisman_short_label,
    weapon_section_label, weapon_slot_rows,
};
use crate::tab_guide::{clean_aspect_summary, gear_slot_label, paper_doll_slot_label};
use crate::theme::{
    self, BG_INPUT, BG_RAIL, BG_ROW_ALT, BG_SURFACE, BG_SURFACE_HI, BG_SURFACE2, BG_WELL, BORDER,
    BORDER_HI, BRAND, BRAND_BG, BRONZE, D4_GREATER_AFFIX, D4_HORADRIC, D4_HORADRIC_BG,
    D4_HORADRIC_BORDER, D4_LEGENDARY, D4_LEGENDARY_BG, D4_LEGENDARY_BORDER, D4_MAGIC, D4_MAGIC_BG,
    D4_MAGIC_BORDER, D4_MYTHIC, D4_MYTHIC_BG, D4_MYTHIC_BORDER, D4_UNIQUE, D4_UNIQUE_BG,
    D4_UNIQUE_BORDER, INK, INK_DIM, INK2, MUTED, body, display, mono, monob, rarity_colors, semi,
    truncate_ellipsis,
};
use crate::window_mode::RAIL_BREAKPOINT_W;

/// Persistent per-session UI state for Tab 4 (`4. Gear & Trade`).
#[derive(Debug, Clone, Default)]
pub struct GearTradeUiState {
    pub selected_filter_id: Option<String>,
    /// Key `(build_id, is_leveling_phase, slot)` for the local note draft buffer (`G3`).
    pub note_draft_key: Option<(String, bool, PaperDollSlotId)>,
    pub note_draft_text: String,
    pub note_dirty: bool,
}

fn switch_to_endgame_cta_label(endgame: &ProgressionProfile) -> String {
    let label = format_endgame_profile_label(&endgame.display_name);
    if label.starts_with("Endgame · Starter") {
        "Switch to Endgame · Starter".to_string()
    } else {
        format!("Switch to {}", truncate_ellipsis(&label, 22))
    }
}

fn rarity_label(rarity: ItemRarity) -> &'static str {
    match rarity {
        ItemRarity::Normal => "NORMAL",
        ItemRarity::Magic => "MAGIC",
        ItemRarity::Rare => "RARE",
        ItemRarity::Legendary => "LEGENDARY",
        ItemRarity::Unique => "UNIQUE",
        ItemRarity::Mythic => "MYTHIC",
    }
}

fn format_numeric_val(v: f64) -> String {
    if (v.fract()).abs() < 0.01 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}

fn format_affix_text(affix: &TargetAffix) -> String {
    let mut text = nem_diablo4_core::sanitize_d4_display_text(affix.display_text.trim());
    if text.contains("{value") {
        for (idx, val) in affix.values.iter().enumerate() {
            let placeholder = format!("{{value{}}}", idx + 1);
            if text.contains(&placeholder) {
                text = text.replace(&placeholder, &format_numeric_val(*val));
            }
        }
        while let Some(start) = text.find("{value") {
            if let Some(end_rel) = text[start..].find('}') {
                let end = start + end_rel + 1;
                text.replace_range(start..end, " ");
            } else {
                break;
            }
        }
        text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    text
}

/// Formats a tempered affix display line without ever duplicating a leading `+` or `-`.
pub fn format_tempered_affix_line(affix: &TargetAffix) -> String {
    let txt = format_affix_text(affix);
    let trimmed = txt.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with('+') || trimmed.starts_with('-') {
        trimmed.to_string()
    } else {
        format!("+ {trimmed}")
    }
}

/// Renders Tab 4 (`4. Gear & Trade`).
pub fn render_gear_trade_tab(
    app: &mut CompanionApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    window_w: f32,
    work_w: f32,
    work_h: f32,
) {
    let catalog = load_embedded_catalog();
    let compact = window_w < RAIL_BREAKPOINT_W;
    let strip_h = 40.0_f32;
    let gap_y = if compact { 6.0 } else { 8.0 };
    let body_h = (work_h - strip_h - gap_y).floor().max(180.0);

    ui.vertical(|ui| {
        ui.set_min_size(vec2(work_w, work_h));
        ui.set_max_size(vec2(work_w, work_h));
        ui.spacing_mut().item_spacing.y = gap_y;

        render_loot_filter_strip(app, ui, ctx, window_w, work_w, strip_h);

        let split_gap = if compact { 8.0 } else { 10.0 };
        let left_ratio = if compact { 0.49 } else { 0.50 };
        let left_w = ((work_w - split_gap) * left_ratio).floor().max(240.0);
        let right_w = (work_w - split_gap - left_w).floor().max(240.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = split_gap;

            // Left 50%: Class-adaptive spatial Paper Doll + inline 7-slot Talisman & Charms tray.
            ui.allocate_ui_with_layout(
                vec2(left_w, body_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_size(vec2(left_w, body_h));
                    ui.set_max_size(vec2(left_w, body_h));
                    render_paper_doll_panel(app, ui, ctx, catalog, compact, left_w, body_h);
                },
            );

            // Right 50%: Stacked 3-section phase-aware Slot Inspector (zero sub-tabs).
            ui.allocate_ui_with_layout(
                vec2(right_w, body_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_size(vec2(right_w, body_h));
                    ui.set_max_size(vec2(right_w, body_h));
                    render_slot_inspector_panel(app, ui, ctx, catalog, compact, right_w, body_h);
                },
            );
        });
    });
}

fn render_loot_filter_strip(
    app: &mut CompanionApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    window_w: f32,
    work_w: f32,
    strip_h: f32,
) {
    let bundled: Vec<LootFilterPreset> = app.session.active_build().loot_filters.clone();
    let custom: Vec<LootFilterPreset> = app.session.persisted_state().custom_loot_filters.clone();
    let show_import_hint = window_w >= RAIL_BREAKPOINT_W;

    let selected_preset: Option<LootFilterPreset> = app
        .gear_trade_ui
        .selected_filter_id
        .as_deref()
        .and_then(|id| {
            bundled
                .iter()
                .chain(custom.iter())
                .find(|f| f.id == id)
                .cloned()
        })
        .or_else(|| bundled.first().cloned())
        .or_else(|| custom.first().cloned());

    app.gear_trade_ui.selected_filter_id = selected_preset.as_ref().map(|f| f.id.clone());

    let mut pending_cmd: Option<SessionCommand> = None;
    let mut open_modal: Option<ActiveModal> = None;

    Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            let inner_w = (work_w - 22.0).max(200.0);
            let inner_h = (strip_h - 12.0).max(26.0);
            ui.set_min_size(vec2(inner_w, inner_h));
            ui.set_max_size(vec2(inner_w, inner_h));

            let has_selected = selected_preset.is_some();
            let char_count_text = selected_preset
                .as_ref()
                .map(|p| format!("{} chars", p.code.chars().count()))
                .unwrap_or_default();

            let label_w = 88.0_f32;
            let copy_w = if has_selected { 78.0 } else { 0.0 };
            let chars_w = if has_selected {
                (char_count_text.len() as f32 * 7.2 + 10.0).max(66.0)
            } else {
                0.0
            };
            let add_w = 78.0_f32;
            let hint_w = if show_import_hint { 286.0 } else { 0.0 };
            let reserved_right =
                copy_w + chars_w + add_w + hint_w + if has_selected { 24.0 } else { 10.0 };
            let chips_w = (inner_w - label_w - reserved_right - 12.0).max(80.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                ui.allocate_ui_with_layout(
                    vec2(label_w, inner_h),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new("LOOT FILTERS")
                                .font(semi(12.0))
                                .color(MUTED),
                        );
                    },
                );

                ui.allocate_ui_with_layout(
                    vec2(chips_w, inner_h),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_size(vec2(chips_w, inner_h));
                        ui.set_max_size(vec2(chips_w, inner_h));
                        ScrollArea::horizontal()
                            .id_salt("d4_tab4_loot_filter_chips")
                            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;

                                    if bundled.is_empty() {
                                        Frame::new()
                                            .fill(BG_WELL)
                                            .stroke(Stroke::new(1.0, BORDER))
                                            .corner_radius(CornerRadius::same(5))
                                            .inner_margin(Margin::symmetric(8, 3))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(
                                                        "No Maxroll filter bundled — use + Custom Filter",
                                                    )
                                                    .font(body(12.0))
                                                    .color(MUTED),
                                                );
                                            });
                                    } else {
                                        for preset in &bundled {
                                            let is_sel = app
                                                .gear_trade_ui
                                                .selected_filter_id
                                                .as_deref()
                                                == Some(preset.id.as_str());
                                            let btn = egui::Button::new(
                                                RichText::new(truncate_ellipsis(&preset.name, 18))
                                                    .font(semi(12.0))
                                                    .color(if is_sel { INK } else { INK2 }),
                                            )
                                            .fill(if is_sel { BRAND_BG } else { BG_SURFACE2 })
                                            .stroke(Stroke::new(
                                                1.0,
                                                if is_sel { BRAND } else { BORDER },
                                            ))
                                            .corner_radius(CornerRadius::same(5))
                                            .min_size(vec2(0.0, 26.0));
                                            if ui
                                                .add(btn)
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .on_hover_text(format!(
                                                    "Click to copy '{}' ({} chars)",
                                                    preset.name,
                                                    preset.code.chars().count()
                                                ))
                                                .clicked()
                                            {
                                                app.gear_trade_ui.selected_filter_id =
                                                    Some(preset.id.clone());
                                                pending_cmd = Some(SessionCommand::CopyLootFilter {
                                                    preset_id: preset.id.clone(),
                                                });
                                            }
                                        }
                                    }

                                    for preset in &custom {
                                        let is_sel = app
                                            .gear_trade_ui
                                            .selected_filter_id
                                            .as_deref()
                                            == Some(preset.id.as_str());
                                        let btn = egui::Button::new(
                                            RichText::new(truncate_ellipsis(&preset.name, 16))
                                                .font(semi(12.0))
                                                .color(if is_sel { D4_HORADRIC } else { INK2 }),
                                        )
                                        .fill(if is_sel {
                                            D4_HORADRIC_BG
                                        } else {
                                            BG_SURFACE2
                                        })
                                        .stroke(Stroke::new(
                                            1.0,
                                            if is_sel {
                                                D4_HORADRIC_BORDER
                                            } else {
                                                BORDER_HI
                                            },
                                        ))
                                        .corner_radius(CornerRadius::same(5))
                                        .min_size(vec2(0.0, 26.0));
                                        let resp = ui
                                            .add(btn)
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .on_hover_text(format!(
                                                "Custom filter '{}' ({} chars) — click to copy",
                                                preset.name,
                                                preset.code.chars().count()
                                            ));
                                        if resp.clicked() {
                                            app.gear_trade_ui.selected_filter_id =
                                                Some(preset.id.clone());
                                            pending_cmd = Some(SessionCommand::CopyLootFilter {
                                                preset_id: preset.id.clone(),
                                            });
                                        }

                                        let edit_btn = egui::Button::new(
                                            RichText::new("Edit").font(semi(12.0)).color(MUTED),
                                        )
                                        .fill(BG_WELL)
                                        .stroke(Stroke::new(1.0, BORDER))
                                        .corner_radius(CornerRadius::same(5))
                                        .min_size(vec2(0.0, 26.0));
                                        if ui
                                            .add(edit_btn)
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .on_hover_text(format!(
                                                "Edit or delete '{}'",
                                                preset.name
                                            ))
                                            .clicked()
                                        {
                                            open_modal = Some(ActiveModal::CustomLootFilter {
                                                preset_id: Some(preset.id.clone()),
                                                name_input: preset.name.clone(),
                                                code_input: preset.code.clone(),
                                                error: None,
                                            });
                                        }
                                    }
                                });
                            });
                    },
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    if show_import_hint {
                        ui.label(
                            RichText::new("Options > Gameplay > Open Loot Filter > Import")
                                .font(body(12.0))
                                .color(MUTED),
                        );
                    }

                    if theme::ghost_button(ui, "+ Custom", 26.0, true)
                        .on_hover_text("Add a custom Diablo IV Loot Filter preset")
                        .clicked()
                    {
                        open_modal = Some(ActiveModal::CustomLootFilter {
                            preset_id: None,
                            name_input: String::new(),
                            code_input: String::new(),
                            error: None,
                        });
                    }

                    if let Some(sel) = &selected_preset {
                        ui.label(
                            RichText::new(&char_count_text)
                                .font(mono(12.0))
                                .color(MUTED),
                        );
                        let copy_btn = egui::Button::new(
                            RichText::new("Copy Code")
                                .font(monob(12.0))
                                .color(theme::INK_ON_BRAND),
                        )
                        .fill(BRAND)
                        .stroke(Stroke::new(1.0, BRAND))
                        .corner_radius(CornerRadius::same(5))
                        .min_size(vec2(0.0, 26.0));
                        if ui
                            .add(copy_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(format!("Copy '{}' to clipboard", sel.name))
                            .clicked()
                        {
                            pending_cmd = Some(SessionCommand::CopyLootFilter {
                                preset_id: sel.id.clone(),
                            });
                        }
                    }
                });
            });
        });

    if let Some(cmd) = pending_cmd {
        let _ = app.dispatch(ctx, cmd);
    }
    if let Some(modal) = open_modal {
        app.active_modal = Some(modal);
    }
}

fn render_paper_doll_panel(
    app: &mut CompanionApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    catalog: &CompiledD4Catalog,
    compact: bool,
    panel_w: f32,
    panel_h: f32,
) {
    let class = app.session.active_build().class;
    let active_profile = app.session.active_profile().clone();
    let preview_profile = app.session.preview_endgame_profile().cloned();
    let progress = app.session.active_progress().clone();
    let selected_slot = app.session.selected_slot();

    let is_leveling = active_profile.phase.is_leveling();
    let is_preview = is_leveling && progress.preview_endgame_gear && preview_profile.is_some();

    let effective_profile = if is_preview {
        preview_profile.as_ref().unwrap_or(&active_profile)
    } else {
        &active_profile
    };
    let checklists: &BTreeMap<PaperDollSlotId, SlotChecklist> = if is_leveling && !is_preview {
        &progress.leveling_checklists
    } else {
        &progress.endgame_checklists
    };

    let weapon_cnt = match class.weapon_layout() {
        WeaponLayout::Standard2 => 2,
        WeaponLayout::Rogue3 => 3,
        WeaponLayout::Barbarian4 => 4,
    };

    let mut pending_cmd: Option<SessionCommand> = None;

    theme::panel_frame().show(ui, |ui| {
        let inner_w = (panel_w - 2.0).max(200.0);
        let inner_h = (panel_h - 2.0).max(180.0);
        ui.set_min_size(vec2(inner_w, inner_h));
        ui.set_max_size(vec2(inner_w, inner_h));
        ui.spacing_mut().item_spacing.y = 0.0;

        let badge_text = if is_preview {
            format!("Endgame Preview · {weapon_cnt}W + 7T")
        } else if is_leveling {
            format!("{} · iPwr ~500", active_profile.display_name)
        } else {
            format!(
                "{} · {weapon_cnt}W + 7T",
                truncate_ellipsis(
                    &format_endgame_profile_label(&active_profile.display_name),
                    if compact { 16 } else { 22 }
                )
            )
        };
        let (badge_fg, badge_bg, badge_bd) = if is_preview {
            (BRAND, BRAND_BG, BRAND)
        } else if is_leveling {
            (D4_HORADRIC, D4_HORADRIC_BG, D4_HORADRIC_BORDER)
        } else {
            (BRONZE, BRAND_BG, BRAND)
        };

        let doll_title = if inner_w < 420.0 {
            "Paper Doll & Talisman"
        } else {
            "Paper Doll & Talisman Tray"
        };
        render_panel_header(ui, inner_w, doll_title, |ui| {
            theme::tag_badge(ui, &badge_text, badge_fg, badge_bg, badge_bd);
        });

        if is_preview && let Some(eg) = &preview_profile {
            let cta = switch_to_endgame_cta_label(eg);
            Frame::new()
                .fill(BRAND_BG)
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width((inner_w - 20.0).max(160.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                        ui.label(
                            RichText::new("Read-Only Endgame Preview")
                                .font(semi(12.0))
                                .color(BRAND),
                        );
                        if theme::primary_button(ui, &cta, true).clicked() {
                            pending_cmd = Some(SessionCommand::SelectProfile {
                                profile_id: eg.id.clone(),
                            });
                        }
                        if theme::ghost_button(ui, "Exit Preview", 26.0, true).clicked() {
                            pending_cmd =
                                Some(SessionCommand::SetPreviewEndgameGear { enabled: false });
                        }
                    });
                });
            let (div_r, _) = ui.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
            ui.painter().rect_filled(div_r, 0.0, BRAND);
        }

        let scroll_gutter = ui.spacing().scroll.allocated_width().ceil();
        ScrollArea::vertical()
            .id_salt("d4_tab4_paper_doll_scroll")
            .max_width(inner_w)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let pad = if compact { 7 } else { 9 };
                Frame::new()
                    .fill(BG_RAIL)
                    .inner_margin(Margin::same(pad))
                    .show(ui, |ui| {
                        let stage_w = (inner_w - f32::from(pad) * 2.0 - scroll_gutter)
                            .floor()
                            .max(160.0);
                        ui.set_min_width(stage_w);
                        ui.set_max_width(stage_w);
                        ui.spacing_mut().item_spacing.y = if compact { 6.0 } else { 8.0 };

                        let grid_gap = if compact { 5.0 } else { 7.0 };
                        let card_h = if compact { 64.0 } else { 68.0 };

                        // 1. 8 Armor & Jewelry Slots in 3 Columns (ZERO filler 9th cell!).
                        let col3_w = ((stage_w - grid_gap * 2.0) / 3.0).floor().max(72.0);
                        for row in ARMOR_JEWELRY_ROWS {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = grid_gap;
                                for gear_slot in row.into_iter().flatten() {
                                    let slot_id = PaperDollSlotId::Gear(gear_slot);
                                    if render_gear_slot_card(
                                        ui,
                                        col3_w,
                                        card_h,
                                        gear_slot,
                                        effective_profile.target_items.get(&slot_id),
                                        checklists.get(&slot_id),
                                        selected_slot == slot_id,
                                        is_leveling && !is_preview,
                                    ) {
                                        pending_cmd =
                                            Some(SessionCommand::SelectSlot { slot: slot_id });
                                    }
                                }
                            });
                        }

                        // 2. Class-Adaptive Weapon Arsenal (2 Standard, 3 Rogue, or 4 Barbarian).
                        theme::section_label(ui, weapon_section_label(class));
                        let weapon_rows = weapon_slot_rows(class);
                        for row in weapon_rows {
                            let cols = row.len().max(1) as f32;
                            let w_card = ((stage_w - grid_gap * (cols - 1.0)) / cols)
                                .floor()
                                .max(72.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = grid_gap;
                                for &gear_slot in row {
                                    let slot_id = PaperDollSlotId::Gear(gear_slot);
                                    if render_gear_slot_card(
                                        ui,
                                        w_card,
                                        card_h,
                                        gear_slot,
                                        effective_profile.target_items.get(&slot_id),
                                        checklists.get(&slot_id),
                                        selected_slot == slot_id,
                                        is_leveling && !is_preview,
                                    ) {
                                        pending_cmd =
                                            Some(SessionCommand::SelectSlot { slot: slot_id });
                                    }
                                }
                            });
                        }

                        // 3. Inline 7-Slot Talisman & Charms Tray directly below Paper Doll.
                        render_talisman_tray(
                            ui,
                            stage_w,
                            compact,
                            effective_profile,
                            checklists,
                            catalog,
                            selected_slot,
                            is_leveling && !is_preview,
                            preview_profile.is_some(),
                            &mut pending_cmd,
                        );
                    });
            });
    });

    if let Some(cmd) = pending_cmd {
        let _ = app.dispatch(ctx, cmd);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_gear_slot_card(
    ui: &mut Ui,
    width: f32,
    height: f32,
    gear_slot: GearSlotId,
    target: Option<&TargetItem>,
    checklist: Option<&SlotChecklist>,
    selected: bool,
    is_leveling: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let p = ui.painter();

    let (rarity_ink, _rarity_bg, rarity_bd) = target
        .map(|it| rarity_colors(it.rarity))
        .unwrap_or((MUTED, BG_SURFACE2, BORDER));

    let fill = if selected {
        BRAND_BG
    } else if resp.hovered() {
        BG_SURFACE_HI
    } else {
        BG_ROW_ALT
    };
    let border_col = if selected {
        BRAND
    } else if resp.hovered() {
        BORDER_HI
    } else if target.is_some() {
        rarity_bd
    } else {
        BORDER
    };

    p.rect_filled(rect, CornerRadius::same(7), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0, border_col),
        StrokeKind::Inside,
    );

    if target.is_some() {
        let bar = Rect::from_min_max(
            pos2(rect.left() + 1.0, rect.top() + 2.0),
            pos2(rect.left() + 4.0, rect.bottom() - 2.0),
        );
        p.rect_filled(bar, CornerRadius::same(1), rarity_ink);
    }

    let left_x = rect.left() + 9.0;
    let right_x = rect.right() - 7.0;
    let slot_name = gear_slot_label(gear_slot);
    let display_slot_name = if width < 120.0 {
        match gear_slot {
            GearSlotId::DualWieldOff => "DW Off",
            GearSlotId::TwoHandBludgeoning => "2H Bludgeon",
            GearSlotId::TwoHandSlashing => "2H Slash",
            _ => slot_name,
        }
    } else {
        slot_name
    };

    let right_meta = if let Some(chk) = checklist
        && !is_leveling
        && chk.masterwork_rank > 0
    {
        (format!("MW{}", chk.masterwork_rank), BRONZE)
    } else if let Some(it) = target {
        let pwr = if is_leveling && (it.item_power == 0 || it.item_power > 750) {
            500
        } else if it.item_power > 0 {
            it.item_power
        } else {
            800
        };
        (format!("{pwr}"), MUTED)
    } else {
        ("—".to_string(), INK_DIM)
    };

    let slot_max_chars = if width < 118.0 {
        11
    } else if width < 145.0 {
        13
    } else {
        16
    };
    p.text(
        pos2(left_x, rect.top() + 13.0),
        Align2::LEFT_CENTER,
        truncate_ellipsis(display_slot_name, slot_max_chars),
        semi(12.0),
        MUTED,
    );
    p.text(
        pos2(right_x, rect.top() + 13.0),
        Align2::RIGHT_CENTER,
        &right_meta.0,
        mono(12.0),
        right_meta.1,
    );

    let item_title = target
        .map(|it| it.display_name.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("No Target");
    let title_max_chars = ((width - 18.0) / 7.2).floor().max(8.0) as usize;
    p.text(
        pos2(left_x, rect.top() + 33.0),
        Align2::LEFT_CENTER,
        truncate_ellipsis(item_title, title_max_chars),
        semi(12.0),
        if target.is_some() { INK } else { INK_DIM },
    );

    let found = checklist.is_some_and(|c| c.found);
    let aspect = checklist.is_some_and(|c| c.aspect);
    let tempered = checklist.is_some_and(|c| c.tempered);
    let pip_y = rect.bottom() - 18.0;
    for (idx, (ch, done)) in [('F', found), ('A', aspect), ('T', tempered)]
        .into_iter()
        .enumerate()
    {
        let px = left_x + idx as f32 * 19.0;
        let pip_r = Rect::from_min_size(pos2(px, pip_y), vec2(15.0, 14.0));
        let (pfill, pbd, pfg) = if done {
            (D4_HORADRIC_BG, D4_HORADRIC_BORDER, D4_HORADRIC)
        } else {
            (BG_WELL, BORDER, MUTED)
        };
        p.rect_filled(pip_r, CornerRadius::same(3), pfill);
        p.rect_stroke(
            pip_r,
            CornerRadius::same(3),
            Stroke::new(1.0, pbd),
            StrokeKind::Inside,
        );
        p.text(
            pip_r.center(),
            Align2::CENTER_CENTER,
            ch.to_string(),
            monob(12.0),
            pfg,
        );
    }

    let hover_tip = match target {
        Some(it) => format!("{slot_name}: {} ({:?})", it.display_name, it.rarity),
        None => format!("{slot_name}: No target item in this profile"),
    };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hover_tip)
        .clicked()
}

#[allow(clippy::too_many_arguments)]
fn render_talisman_tray(
    ui: &mut Ui,
    stage_w: f32,
    compact: bool,
    effective_profile: &ProgressionProfile,
    checklists: &BTreeMap<PaperDollSlotId, SlotChecklist>,
    catalog: &CompiledD4Catalog,
    selected_slot: PaperDollSlotId,
    locked_for_leveling: bool,
    has_endgame_profile: bool,
    pending_cmd: &mut Option<SessionCommand>,
) {
    let tray_pad = if compact { 7 } else { 9 };
    Frame::new()
        .fill(if locked_for_leveling {
            BG_ROW_ALT
        } else {
            BG_INPUT
        })
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(tray_pad))
        .show(ui, |ui| {
            let inner_w = (stage_w - f32::from(tray_pad) * 2.0 - 2.0).max(160.0);
            ui.set_min_width(inner_w);
            ui.set_max_width(inner_w);
            ui.spacing_mut().item_spacing.y = 6.0;

            theme::section_label(ui, "TALISMAN & CHARMS (7 SLOTS)");

            if locked_for_leveling {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                    theme::tag_badge(
                        ui,
                        "Unlocks at Endgame (Lv 70)",
                        MUTED,
                        BG_SURFACE2,
                        BORDER,
                    );
                    if has_endgame_profile
                        && theme::ghost_button(ui, "Preview Endgame Gear", 24.0, true)
                            .on_hover_text(
                                "Read-only preview of your first Endgame profile's gear & Talisman tray",
                            )
                            .clicked()
                    {
                        *pending_cmd =
                            Some(SessionCommand::SetPreviewEndgameGear { enabled: true });
                    }
                });
            } else {
                let sets = summarize_talisman_sets(effective_profile, catalog);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
                    if sets.is_empty() {
                        theme::tag_badge(
                            ui,
                            "Horadric Seal + 6 Charms",
                            D4_UNIQUE,
                            D4_UNIQUE_BG,
                            D4_UNIQUE_BORDER,
                        );
                    } else {
                        for set in sets.iter().take(2) {
                            let label = match (set.highest_active_threshold, set.max_threshold) {
                                (Some(active), Some(max)) => format!(
                                    "{} ({}/{} Active)",
                                    truncate_ellipsis(&set.set_name, 18),
                                    active,
                                    max
                                ),
                                (None, Some(max)) => format!(
                                    "{} ({}/{})",
                                    truncate_ellipsis(&set.set_name, 18),
                                    set.equipped_count,
                                    max
                                ),
                                _ => format!(
                                    "{} ({})",
                                    truncate_ellipsis(&set.set_name, 18),
                                    set.equipped_count
                                ),
                            };
                            let (fg, bg, bd) = if set.highest_active_threshold.is_some() {
                                (D4_HORADRIC, D4_HORADRIC_BG, D4_HORADRIC_BORDER)
                            } else {
                                (D4_UNIQUE, D4_UNIQUE_BG, D4_UNIQUE_BORDER)
                            };
                            theme::tag_badge(ui, &label, fg, bg, bd);
                        }
                    }
                });
            }

            let gap = 4.0_f32;
            let total_gaps = gap * 6.0;
            let unit = ((inner_w - total_gaps) / 7.35).floor().max(26.0);
            let seal_w = (inner_w - total_gaps - unit * 6.0).floor().max(34.0);
            let cell_h = 46.0_f32;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for tid in TalismanSlotId::ALL {
                    let slot_id = PaperDollSlotId::Talisman(tid);
                    let w = if tid == TalismanSlotId::HoradricSeal {
                        seal_w
                    } else {
                        unit
                    };
                    let target = effective_profile.target_items.get(&slot_id);
                    let is_found = checklists.get(&slot_id).is_some_and(|c| c.found);
                    let is_sel = !locked_for_leveling && selected_slot == slot_id;

                    let sense = if locked_for_leveling {
                        Sense::hover()
                    } else {
                        Sense::click()
                    };
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, cell_h), sense);
                    let p = ui.painter();

                    let (fill, border, lbl_col, pip_col, pip_txt) = if locked_for_leveling {
                        (BG_ROW_ALT, BORDER, INK_DIM, INK_DIM, "Lv70")
                    } else {
                        let is_seal = tid == TalismanSlotId::HoradricSeal;
                        let rarity_bd = target
                            .map(|it| rarity_colors(it.rarity).2)
                            .unwrap_or(if is_seal { D4_HORADRIC_BORDER } else { BORDER });
                        let bg = if is_sel {
                            BRAND_BG
                        } else if resp.hovered() {
                            BG_SURFACE_HI
                        } else if is_seal {
                            D4_HORADRIC_BG
                        } else {
                            BG_SURFACE
                        };
                        let bd = if is_sel {
                            BRAND
                        } else if resp.hovered() {
                            BORDER_HI
                        } else {
                            rarity_bd
                        };
                        let lc = if is_seal {
                            D4_HORADRIC
                        } else if target.is_some() {
                            INK
                        } else {
                            MUTED
                        };
                        let (pc, pt) = if is_found {
                            (D4_HORADRIC, "✓")
                        } else if target.is_some() {
                            (MUTED, "·")
                        } else {
                            (INK_DIM, "—")
                        };
                        (bg, bd, lc, pc, pt)
                    };

                    p.rect_filled(rect, CornerRadius::same(6), fill);
                    p.rect_stroke(
                        rect,
                        CornerRadius::same(6),
                        Stroke::new(1.0, border),
                        StrokeKind::Inside,
                    );
                    p.text(
                        pos2(rect.center().x, rect.top() + 14.0),
                        Align2::CENTER_CENTER,
                        talisman_short_label(tid),
                        semi(12.0),
                        lbl_col,
                    );
                    p.text(
                        pos2(rect.center().x, rect.bottom() - 13.0),
                        Align2::CENTER_CENTER,
                        pip_txt,
                        monob(12.0),
                        pip_col,
                    );

                    if locked_for_leveling {
                        resp.on_hover_text(
                            "Talisman & Charms unlock at Endgame (Lv 70). Use Preview Endgame Gear to inspect.",
                        );
                    } else {
                        let tip = match target {
                            Some(it) => format!(
                                "{}: {} ({:?})",
                                paper_doll_slot_label(slot_id),
                                it.display_name,
                                it.rarity
                            ),
                            None => format!("{}: Empty slot", paper_doll_slot_label(slot_id)),
                        };
                        if resp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            *pending_cmd = Some(SessionCommand::SelectSlot { slot: slot_id });
                        }
                    }
                }
            });
        });
}

/// Renders the stacked 3-section phase-aware Slot Inspector (ZERO sub-tabs,
/// locked top-to-bottom order: Target Item -> diablo.trade CTA & Affix Copy
/// Chips -> Interactive SlotChecklist).
fn render_slot_inspector_panel(
    app: &mut CompanionApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    catalog: &CompiledD4Catalog,
    compact: bool,
    panel_w: f32,
    panel_h: f32,
) {
    let build_id = app.session.active_build().id.clone();
    let class: ClassId = app.session.active_build().class;
    let active_profile = app.session.active_profile().clone();
    let preview_profile = app.session.preview_endgame_profile().cloned();
    let progress = app.session.active_progress().clone();
    let trade_settings = app.session.persisted_state().trade_settings.clone();
    let selected_slot = app.session.selected_slot();

    let is_leveling = active_profile.phase.is_leveling();
    let is_preview = is_leveling && progress.preview_endgame_gear && preview_profile.is_some();
    let leveling_only_mode = is_leveling && !is_preview;

    let effective_profile = if is_preview {
        preview_profile.as_ref().unwrap_or(&active_profile)
    } else {
        &active_profile
    };
    let target_item: Option<TargetItem> =
        effective_profile.target_items.get(&selected_slot).cloned();
    let checklist: SlotChecklist = if leveling_only_mode {
        progress
            .leveling_checklists
            .get(&selected_slot)
            .cloned()
            .unwrap_or_default()
    } else {
        progress
            .endgame_checklists
            .get(&selected_slot)
            .cloned()
            .unwrap_or_default()
    };

    // Keep slot note draft synced without writing 1.8 MB state.json on every keystroke (`G3`/`PS1`).
    let note_key = (build_id.clone(), leveling_only_mode, selected_slot);
    if app.gear_trade_ui.note_draft_key.as_ref() != Some(&note_key) {
        let _ = app.flush_pending_slot_note_draft();
        let fresh_notes = {
            let fresh_progress = app.session.active_progress();
            if leveling_only_mode {
                fresh_progress
                    .leveling_checklists
                    .get(&selected_slot)
                    .map(|c| c.notes.clone())
                    .unwrap_or_default()
            } else {
                fresh_progress
                    .endgame_checklists
                    .get(&selected_slot)
                    .map(|c| c.notes.clone())
                    .unwrap_or_default()
            }
        };
        app.gear_trade_ui.note_draft_key = Some(note_key);
        app.gear_trade_ui.note_draft_text = fresh_notes;
        app.gear_trade_ui.note_dirty = false;
    } else if !app.gear_trade_ui.note_dirty && app.gear_trade_ui.note_draft_text != checklist.notes
    {
        app.gear_trade_ui.note_draft_text = checklist.notes.clone();
    }

    let mut pending_cmd: Option<SessionCommand> = None;

    theme::panel_frame().show(ui, |ui| {
        let inner_w = (panel_w - 2.0).max(200.0);
        let inner_h = (panel_h - 2.0).max(180.0);
        ui.set_min_size(vec2(inner_w, inner_h));
        ui.set_max_size(vec2(inner_w, inner_h));
        ui.spacing_mut().item_spacing.y = 0.0;

        let hdr_title = format!("Slot Inspector · {}", paper_doll_slot_label(selected_slot));
        let (phase_lbl, phase_fg, phase_bg, phase_bd) = if is_preview {
            ("Endgame Preview", BRAND, BRAND_BG, BRAND)
        } else if leveling_only_mode {
            (
                "Leveling Target",
                D4_HORADRIC,
                D4_HORADRIC_BG,
                D4_HORADRIC_BORDER,
            )
        } else {
            ("Endgame Target", BRONZE, BRAND_BG, BRAND)
        };
        render_panel_header(ui, inner_w, &hdr_title, |ui| {
            theme::tag_badge(ui, phase_lbl, phase_fg, phase_bg, phase_bd);
        });

        let scroll_gutter = ui.spacing().scroll.allocated_width().ceil();
        ScrollArea::vertical()
            .id_salt("d4_tab4_slot_inspector_scroll")
            .max_width(inner_w)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let pad = if compact { 6 } else { 7 };
                Frame::new()
                    .fill(BG_SURFACE)
                    .inner_margin(Margin::same(pad))
                    .show(ui, |ui| {
                        let body_w = (inner_w - f32::from(pad) * 2.0 - scroll_gutter)
                            .floor()
                            .max(160.0);
                        ui.set_min_width(body_w);
                        ui.set_max_width(body_w);
                        ui.spacing_mut().item_spacing.y = 5.0;

                        // =========================================================
                        // SECTION (1): TARGET ITEM SPECIFICATION
                        // =========================================================
                        render_target_item_section(
                            ui,
                            body_w,
                            compact,
                            selected_slot,
                            target_item.as_ref(),
                            &active_profile,
                            catalog,
                            leveling_only_mode,
                            preview_profile.is_some(),
                            &mut pending_cmd,
                        );

                        // =========================================================
                        // SECTION (2): CLOUDFLARE-SAFE diablo.trade DEEP-LINK & CHIPS
                        // =========================================================
                        render_trade_section(
                            ui,
                            body_w,
                            compact,
                            selected_slot,
                            target_item.as_ref(),
                            class,
                            &trade_settings,
                            &mut pending_cmd,
                        );

                        // =========================================================
                        // SECTION (3): PHASE-SCOPED INTERACTIVE SLOT CHECKLIST
                        // =========================================================
                        render_checklist_section(
                            ui,
                            ctx,
                            body_w,
                            selected_slot,
                            &checklist,
                            &mut app.gear_trade_ui,
                            leveling_only_mode,
                            is_preview,
                            preview_profile.as_ref(),
                            &mut pending_cmd,
                        );
                    });
            });
    });

    if let Some(cmd) = pending_cmd {
        let _ = app.dispatch(ctx, cmd);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_target_item_section(
    ui: &mut Ui,
    body_w: f32,
    compact: bool,
    selected_slot: PaperDollSlotId,
    target_item: Option<&TargetItem>,
    active_profile: &ProgressionProfile,
    catalog: &CompiledD4Catalog,
    leveling_only_mode: bool,
    has_endgame_profile: bool,
    pending_cmd: &mut Option<SessionCommand>,
) {
    if selected_slot.is_talisman() && leveling_only_mode {
        theme::muted_card_frame().show(ui, |ui| {
            let inner = (body_w - 22.0).max(160.0);
            ui.set_min_width(inner);
            ui.set_max_width(inner);
            ui.spacing_mut().item_spacing.y = 6.0;
            theme::tag_badge(
                ui,
                "Unlocks at Endgame (Lv 70)",
                MUTED,
                BG_SURFACE2,
                BORDER,
            );
            ui.label(
                RichText::new(
                    "Lord of Hatred Horadric Seal & Charm set bonuses activate at Endgame (Lv 70). Toggle Preview Endgame Gear to inspect Endgame Talisman targets read-only.",
                )
                .font(body(13.0))
                .color(INK2),
            );
            if has_endgame_profile
                && theme::ghost_button(ui, "Preview Endgame Gear", 26.0, true).clicked()
            {
                *pending_cmd = Some(SessionCommand::SetPreviewEndgameGear { enabled: true });
            }
        });
        return;
    }

    theme::inner_card_frame().show(ui, |ui| {
        let inner = (body_w - 22.0).max(160.0);
        ui.set_min_width(inner);
        ui.set_max_width(inner);
        ui.spacing_mut().item_spacing.y = 3.0;

        let Some(item) = target_item else {
            ui.label(
                RichText::new(format!(
                    "No Target Item assigned for {} in this profile.",
                    paper_doll_slot_label(selected_slot)
                ))
                .font(semi(13.0))
                .color(MUTED),
            );
            if leveling_only_mode {
                render_leveling_codex_priorities(ui, active_profile, selected_slot);
                ui.label(
                    RichText::new(
                        "Masterworking (0–25), Mythic Uniques & Horadric Affixes: Unlocks at Endgame (Lv 70).",
                    )
                    .font(body(12.0))
                    .color(MUTED),
                );
            }
            return;
        };

        let (rarity_ink, rarity_bg, rarity_bd) = rarity_colors(item.rarity);
        let displayed_pwr = if leveling_only_mode && (item.item_power == 0 || item.item_power > 750)
        {
            500
        } else if item.item_power > 0 {
            item.item_power
        } else {
            800
        };
        let pwr_badge = if leveling_only_mode {
            format!("{} · iPwr ~{displayed_pwr}", rarity_label(item.rarity))
        } else {
            format!("{} · iPwr {displayed_pwr}", rarity_label(item.rarity))
        };

        // Title + Rarity/iPwr badge row
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
            ui.label(
                RichText::new(truncate_ellipsis(
                    &item.display_name,
                    if compact { 24 } else { 36 },
                ))
                .font(display(16.0))
                .color(rarity_ink),
            );
            theme::tag_badge(ui, &pwr_badge, rarity_ink, rarity_bg, rarity_bd);
        });

        // Explicit & Greater Affix lines
        if !item.explicits.is_empty() {
            for affix in &item.explicits {
                let txt = format_affix_text(affix);
                if txt.is_empty() {
                    continue;
                }
                if affix.is_greater_affix && !leveling_only_mode {
                    let mw_suffix = if affix.masterwork_crits > 0 {
                        format!(" [MW x{}]", affix.masterwork_crits)
                    } else {
                        String::new()
                    };
                    ui.label(
                        RichText::new(format!("* {txt} *{mw_suffix}"))
                            .font(semi(13.0))
                            .color(D4_GREATER_AFFIX),
                    );
                } else {
                    ui.label(
                        RichText::new(format!("• {txt}"))
                            .font(body(13.0))
                            .color(INK2),
                    );
                }
            }
        }

        // Tempered Affixes
        if !item.tempered.is_empty() {
            ui.add_space(2.0);
            theme::section_label(
                ui,
                if leveling_only_mode {
                    "Early Tempering"
                } else {
                    "Tempering"
                },
            );
            for temper in &item.tempered {
                let line = format_tempered_affix_line(temper);
                if !line.is_empty() {
                    ui.label(RichText::new(line).font(body(13.0)).color(BRONZE));
                }
            }
        }

        // Legendary Aspect / Unique Power (or Leveling Codex Aspect Priority without duplicating)
        let mut aspect_rendered = false;
        if let Some(aspect) = &item.aspect {
            let name = aspect.display_name.trim();
            let desc = clean_aspect_summary(&aspect.description);
            if !name.is_empty() || !desc.is_empty() {
                aspect_rendered = true;
                let aspect_col = if matches!(item.rarity, ItemRarity::Unique | ItemRarity::Mythic) {
                    D4_UNIQUE
                } else {
                    D4_LEGENDARY
                };
                if leveling_only_mode {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
                        ui.label(
                            RichText::new(format!("CODEX ASPECT: {name}"))
                                .font(semi(13.0))
                                .color(aspect_col),
                        );
                        theme::tag_badge(
                            ui,
                            "Codex / Imprint",
                            D4_HORADRIC,
                            D4_HORADRIC_BG,
                            D4_HORADRIC_BORDER,
                        );
                    });
                } else if !name.is_empty() {
                    ui.label(
                        RichText::new(format!("♦ {name}"))
                            .font(semi(13.0))
                            .color(aspect_col),
                    );
                }
                if !desc.is_empty() {
                    let short_desc = truncate_ellipsis(&desc, 115);
                    ui.label(RichText::new(short_desc).font(body(12.0)).color(INK2))
                        .on_hover_text(desc);
                }
            }
        }

        // Leveling Codex Aspect Priorities fallback when slot carries no inline aspect
        if leveling_only_mode && !aspect_rendered {
            render_leveling_codex_priorities(ui, active_profile, selected_slot);
        }

        // Endgame Horadric Affix
        if !leveling_only_mode
            && let Some(horadric) = &item.horadric_affix
        {
            let htxt = format_affix_text(horadric);
            if !htxt.is_empty() {
                ui.label(
                    RichText::new(format!("Horadric: {htxt}"))
                        .font(semi(13.0))
                        .color(D4_HORADRIC),
                );
            }
        }

        // Sockets distinguishing Gems (`Gem_*`) from Runewords (`Ritual + Invocation`)
        if !item.sockets.is_empty() {
            let sock = summarize_sockets(&item.sockets);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                for gem in &sock.gems {
                    theme::tag_badge(
                        ui,
                        &format!("Gem: {gem}"),
                        D4_MAGIC,
                        D4_MAGIC_BG,
                        D4_MAGIC_BORDER,
                    );
                }
                for rw in &sock.runewords {
                    theme::tag_badge(
                        ui,
                        &format!("Runeword: {rw}"),
                        D4_MYTHIC,
                        D4_MYTHIC_BG,
                        D4_MYTHIC_BORDER,
                    );
                }
                for other in &sock.other {
                    theme::tag_badge(ui, other, INK2, BG_WELL, BORDER);
                }
            });
        }

        // Talisman Set Bonus details when inspecting a set Charm
        if let Some(set_id) = item
            .talisman_set_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            && let Some(set) = catalog.resolve_item_set(set_id)
        {
            ui.add_space(2.0);
            ui.label(
                RichText::new(format!("Talisman Set: {}", set.name))
                    .font(semi(13.0))
                    .color(D4_HORADRIC),
            );
            for bonus in &set.bonuses {
                let clean_desc = clean_aspect_summary(&bonus.description);
                if !clean_desc.is_empty() {
                    ui.label(
                        RichText::new(format!("({}pc) {clean_desc}", bonus.required))
                            .font(body(12.0))
                            .color(INK2),
                    );
                }
            }
        }

        // Leveling Endgame-Locks Footnote (compact 1-line matching Click 2 prototype)
        if leveling_only_mode {
            ui.label(
                RichText::new(
                    "Masterworking (0/25), Mythic Uniques & Horadric Affixes — Unlocks at Endgame (Lv 70).",
                )
                .font(body(12.0))
                .color(MUTED),
            );
        }
    });
}

fn render_leveling_codex_priorities(
    ui: &mut Ui,
    active_profile: &ProgressionProfile,
    selected_slot: PaperDollSlotId,
) {
    if active_profile.codex_aspect_priorities.is_empty() {
        return;
    }
    let gear_hint = match selected_slot {
        PaperDollSlotId::Gear(g) => Some(g),
        PaperDollSlotId::Talisman(_) => None,
    };
    let mut matched: Vec<_> = active_profile
        .codex_aspect_priorities
        .iter()
        .filter(|a| gear_hint.is_some() && a.slot_hint == gear_hint)
        .collect();
    if matched.is_empty() {
        matched = active_profile
            .codex_aspect_priorities
            .iter()
            .take(2)
            .collect();
    }

    ui.add_space(1.0);
    theme::section_label(ui, "Codex Aspect Priorities");
    if let Some(aspect) = matched.into_iter().next() {
        let source = aspect
            .dungeon_source
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Codex / Imprint");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 3.0);
            theme::tag_badge(
                ui,
                &format!("#{}", aspect.priority_rank),
                D4_LEGENDARY,
                D4_LEGENDARY_BG,
                D4_LEGENDARY_BORDER,
            );
            ui.label(
                RichText::new(&aspect.display_name)
                    .font(semi(13.0))
                    .color(D4_LEGENDARY),
            );
            theme::tag_badge(ui, source, D4_HORADRIC, D4_HORADRIC_BG, D4_HORADRIC_BORDER);
        });
        let summary = clean_aspect_summary(&aspect.effect_summary);
        if !summary.is_empty() {
            let short = truncate_ellipsis(&summary, 110);
            ui.label(RichText::new(short).font(body(12.0)).color(INK2))
                .on_hover_text(summary);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_trade_section(
    ui: &mut Ui,
    body_w: f32,
    compact: bool,
    selected_slot: PaperDollSlotId,
    target_item: Option<&TargetItem>,
    class: ClassId,
    trade_settings: &nem_diablo4_core::TradeSettings,
    pending_cmd: &mut Option<SessionCommand>,
) {
    let realm_lbl = match trade_settings.realm {
        TradeRealm::Seasonal => "SEASONAL",
        TradeRealm::Eternal => "ETERNAL",
    };
    let mode_lbl = match trade_settings.mode {
        TradeMode::Softcore => "SOFTCORE",
        TradeMode::Hardcore => "HARDCORE",
    };

    theme::inner_card_frame().show(ui, |ui| {
        let inner = (body_w - 22.0).max(160.0);
        ui.set_min_width(inner);
        ui.set_max_width(inner);
        ui.spacing_mut().item_spacing.y = 3.0;

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 3.0);
            theme::section_label(
                ui,
                &format!("DIABLO.TRADE DEEP-LINK ({realm_lbl} · {mode_lbl})"),
            );
            theme::tag_badge(
                ui,
                "Cloudflare-Safe",
                D4_HORADRIC,
                D4_HORADRIC_BG,
                D4_HORADRIC_BORDER,
            );
        });

        let has_target = target_item.is_some();
        let copy_url_w = 88.0_f32;
        let open_w = (inner - copy_url_w - 8.0).max(140.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let open_btn = egui::Button::new(
                RichText::new("Open on diablo.trade")
                    .font(semi(13.0))
                    .color(if has_target {
                        theme::INK_ON_BRAND
                    } else {
                        INK_DIM
                    }),
            )
            .fill(if has_target { BRAND } else { BG_SURFACE_HI })
            .stroke(Stroke::new(1.0, if has_target { BRAND } else { BORDER }))
            .corner_radius(CornerRadius::same(6))
            .min_size(vec2(open_w, 26.0));
            let open_resp = ui.add_enabled(has_target, open_btn);
            if has_target
                && open_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Open deterministic diablo.trade search in your default browser (zero scraping)")
                    .clicked()
            {
                *pending_cmd = Some(SessionCommand::OpenTradeLink {
                    slot: selected_slot,
                });
            }

            if theme::ghost_button(ui, "Copy URL", 26.0, has_target)
                .on_hover_text("Copy deterministic diablo.trade deep-link URL to clipboard")
                .clicked()
            {
                *pending_cmd = Some(SessionCommand::CopyTradeLink {
                    slot: selected_slot,
                });
            }
        });

        theme::section_label(ui, "1-Click Affix Copy Chips");
        if let Some(item) = target_item {
            let built = build_trade_deep_link(item, class, trade_settings);
            if built.copy_chips.is_empty() {
                ui.label(
                    RichText::new("No copyable Unique name or affixes on this slot.")
                        .font(body(12.0))
                        .color(MUTED),
                );
            } else {
                let chip_max_chars = if compact { 20 } else { 26 };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
                    for chip in &built.copy_chips {
                        let clean_chip = nem_diablo4_core::normalize_copy_chip_text(chip);
                        if clean_chip.is_empty() {
                            continue;
                        }
                        let display_lbl = truncate_ellipsis(&clean_chip, chip_max_chars);
                        let btn = egui::Button::new(
                            RichText::new(display_lbl).font(semi(12.0)).color(INK2),
                        )
                        .fill(BG_WELL)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(CornerRadius::same(5))
                        .min_size(vec2(0.0, 21.0));
                        if ui
                            .add(btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(format!("Click to copy '{clean_chip}'"))
                            .clicked()
                        {
                            *pending_cmd = Some(SessionCommand::CopyAffixChip { text: clean_chip });
                        }
                    }
                });
            }
        } else {
            ui.label(
                RichText::new("Select a populated slot to copy Unique names and target affixes.")
                    .font(body(12.0))
                    .color(MUTED),
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn render_checklist_section(
    ui: &mut Ui,
    ctx: &egui::Context,
    body_w: f32,
    selected_slot: PaperDollSlotId,
    checklist: &SlotChecklist,
    ui_state: &mut GearTradeUiState,
    leveling_only_mode: bool,
    is_preview: bool,
    preview_profile: Option<&ProgressionProfile>,
    pending_cmd: &mut Option<SessionCommand>,
) {
    theme::inner_card_frame().show(ui, |ui| {
        let inner = (body_w - 22.0).max(160.0);
        ui.set_min_width(inner);
        ui.set_max_width(inner);
        ui.spacing_mut().item_spacing.y = 4.0;

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 3.0);
            theme::section_label(ui, "Interactive Slot Checklist");
            if is_preview {
                theme::tag_badge(ui, "Read-Only Preview", BRAND, BRAND_BG, BRAND);
            } else if leveling_only_mode {
                theme::tag_badge(ui, "Masterwork Unlocks Lv 70", MUTED, BG_WELL, BORDER);
            } else {
                ui.label(
                    RichText::new(format!("Masterwork {} / 25", checklist.masterwork_rank))
                        .font(monob(12.0))
                        .color(BRONZE),
                );
            }
        });

        if is_preview && let Some(eg) = preview_profile {
            let cta = switch_to_endgame_cta_label(eg);
            Frame::new()
                .fill(BG_ROW_ALT)
                .stroke(Stroke::new(1.0, BRAND))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                        ui.label(
                            RichText::new("Checklist edits are blocked in Read-Only Preview.")
                                .font(body(12.0))
                                .color(INK2),
                        );
                        if theme::primary_button(ui, &cta, true).clicked() {
                            *pending_cmd = Some(SessionCommand::SelectProfile {
                                profile_id: eg.id.clone(),
                            });
                        }
                    });
                });
        }

        let writable = !is_preview;
        let mw_writable = !is_preview && !leveling_only_mode;

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 5.0);

            for (label, flag, active) in [
                ("Found", ChecklistFlag::Found, checklist.found),
                ("Aspect", ChecklistFlag::Aspect, checklist.aspect),
                ("Tempered", ChecklistFlag::Tempered, checklist.tempered),
            ] {
                let (fill, bd, fg) = if active {
                    (D4_HORADRIC_BG, D4_HORADRIC_BORDER, D4_HORADRIC)
                } else {
                    (BG_WELL, BORDER, if writable { INK2 } else { INK_DIM })
                };
                let prefix = if active { "✓ " } else { "" };
                let btn = egui::Button::new(
                    RichText::new(format!("{prefix}{label}"))
                        .font(semi(12.0))
                        .color(fg),
                )
                .fill(fill)
                .stroke(Stroke::new(1.0, bd))
                .corner_radius(CornerRadius::same(5))
                .min_size(vec2(0.0, 26.0));
                let resp = ui.add_enabled(writable, btn);
                if writable
                    && resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                {
                    *pending_cmd = Some(SessionCommand::SetChecklistFlag {
                        slot: selected_slot,
                        flag,
                        value: !active,
                    });
                }
            }

            // Masterwork 0–25 stepper
            ui.add_space(4.0);
            ui.label(RichText::new("MW:").font(semi(12.0)).color(if mw_writable {
                MUTED
            } else {
                INK_DIM
            }));
            let dec_enabled = mw_writable && checklist.masterwork_rank > 0;
            if theme::ghost_button(ui, "-", 26.0, dec_enabled)
                .on_hover_text(if leveling_only_mode {
                    "Masterworking (0–25) unlocks at Endgame (Lv 70)"
                } else {
                    "Decrease Masterwork rank"
                })
                .clicked()
            {
                *pending_cmd = Some(SessionCommand::SetMasterworkRank {
                    slot: selected_slot,
                    rank: checklist.masterwork_rank.saturating_sub(1),
                });
            }
            ui.label(
                RichText::new(format!("{}", checklist.masterwork_rank))
                    .font(monob(13.0))
                    .color(if mw_writable { INK } else { INK_DIM }),
            );
            let inc_enabled = mw_writable && checklist.masterwork_rank < 25;
            if theme::ghost_button(ui, "+", 26.0, inc_enabled)
                .on_hover_text(if leveling_only_mode {
                    "Masterworking (0–25) unlocks at Endgame (Lv 70)"
                } else {
                    "Increase Masterwork rank (0–25)"
                })
                .clicked()
            {
                *pending_cmd = Some(SessionCommand::SetMasterworkRank {
                    slot: selected_slot,
                    rank: checklist.masterwork_rank.saturating_add(1).min(25),
                });
            }
        });

        // Personal slot notes persisted on focus loss / submit rather than every keystroke (`G3`).
        let note_resp = ui.add_enabled(
            writable,
            egui::TextEdit::multiline(&mut ui_state.note_draft_text)
                .desired_width(f32::INFINITY)
                .desired_rows(2)
                .hint_text("Personal slot notes (saves on blur or Save Note)...")
                .font(body(13.0)),
        );
        if writable && note_resp.changed() {
            ui_state.note_dirty = true;
        }
        let mut commit_note = false;
        if writable && ui_state.note_dirty {
            let ctrl_enter = note_resp.has_focus()
                && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
            if note_resp.lost_focus() || ctrl_enter {
                commit_note = true;
            }
            ui.horizontal(|ui| {
                if theme::ghost_button(ui, "Save Note", 24.0, true).clicked() {
                    commit_note = true;
                }
                ui.label(
                    RichText::new("Unsaved note (auto-saves on blur)")
                        .font(body(12.0))
                        .color(MUTED),
                );
            });
        }
        if commit_note && writable && pending_cmd.is_none() {
            ui_state.note_dirty = false;
            *pending_cmd = Some(SessionCommand::SetSlotNote {
                slot: selected_slot,
                note: ui_state.note_draft_text.clone(),
            });
        }
    });
}

fn render_panel_header(ui: &mut Ui, inner_w: f32, title: &str, right_widget: impl FnOnce(&mut Ui)) {
    theme::panel_header_row(ui, inner_w, 10, 7, title, right_widget);
}
