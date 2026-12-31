//! Shell modals (`+ Import`, `Attach Companion Guide`, `Rename`, `Import JSON`,
//! `Confirm Delete`, `Custom Loot Filter`), quiet Settings gear popover (`380px`),
//! and non-blocking toast notifications.

use std::collections::BTreeMap;

use eframe::egui::{self, Align2, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, vec2};
use nem_diablo4_core::{
    GearSlotId, MAX_LOOT_FILTER_BYTES, SessionCommand, TradeFilterTemplate, TradeMode, TradeRealm,
    clear_maxroll_cache, count_maxroll_cache_entries, load_embedded_catalog,
    validate_maxroll_d4_url,
};

use crate::APP_VERSION;
use crate::app::{ActiveModal, CompanionApp};
use crate::tab_guide::gear_slot_label;
use crate::theme::{
    self, BG_SURFACE, BG_SURFACE2, BORDER, BORDER_HI, BRAND, BRAND_BG, D4_DANGER, D4_DANGER_BG,
    D4_DANGER_BORDER, D4_HORADRIC, D4_HORADRIC_BG, D4_HORADRIC_BORDER, INK, INK2, MUTED, body,
    display, mono, semi, truncate_ellipsis,
};
use crate::updater::{STATUS_CHECKING, STATUS_INSTALLING, STATUS_VERIFYING, UpdateStatus};
use crate::window_mode::SETTINGS_POPOVER_W;
use crate::workers::MaxrollJobKind;

const ALL_GEAR_SLOTS: [GearSlotId; 15] = [
    GearSlotId::Helm,
    GearSlotId::Chest,
    GearSlotId::Gloves,
    GearSlotId::Pants,
    GearSlotId::Boots,
    GearSlotId::Amulet,
    GearSlotId::Ring1,
    GearSlotId::Ring2,
    GearSlotId::MainHand,
    GearSlotId::OffHand,
    GearSlotId::TwoHandBludgeoning,
    GearSlotId::TwoHandSlashing,
    GearSlotId::Ranged,
    GearSlotId::DualWieldMain,
    GearSlotId::DualWieldOff,
];

/// Local form draft state for the quiet `380px` Settings gear popover.
#[derive(Debug, Clone)]
pub struct SettingsUiState {
    pub base_url_draft: String,
    pub param_mode_draft: String,
    pub param_slot_draft: String,
    pub param_item_draft: String,
    pub param_affix_draft: String,
    pub mode_values_draft: BTreeMap<String, String>,
    pub slot_values_draft: BTreeMap<GearSlotId, String>,
    pub affix_overrides_draft: BTreeMap<u32, String>,
    pub new_affix_input: String,
    pub new_affix_key_input: String,
    pub new_slot_select: GearSlotId,
    pub new_slot_value_input: String,
    pub new_mode_key_input: String,
    pub new_mode_value_input: String,
    pub mappings_expanded: bool,
    pub browser_url_input: String,
    pub template_error: Option<String>,
    pub calibrator_error: Option<String>,
    pub synced_template: Option<TradeFilterTemplate>,
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self {
            base_url_draft: String::new(),
            param_mode_draft: String::new(),
            param_slot_draft: String::new(),
            param_item_draft: String::new(),
            param_affix_draft: String::new(),
            mode_values_draft: BTreeMap::new(),
            slot_values_draft: BTreeMap::new(),
            affix_overrides_draft: BTreeMap::new(),
            new_affix_input: String::new(),
            new_affix_key_input: String::new(),
            new_slot_select: GearSlotId::Helm,
            new_slot_value_input: String::new(),
            new_mode_key_input: String::new(),
            new_mode_value_input: String::new(),
            mappings_expanded: false,
            browser_url_input: String::new(),
            template_error: None,
            calibrator_error: None,
            synced_template: None,
        }
    }
}

impl SettingsUiState {
    pub fn from_template(template: &TradeFilterTemplate) -> Self {
        let mut s = Self::default();
        s.sync_from_template(template);
        s
    }

    pub fn sync_from_template(&mut self, template: &TradeFilterTemplate) {
        self.base_url_draft = template.base_url.clone();
        self.param_mode_draft = template.param_mode.clone();
        self.param_slot_draft = template.param_slot.clone();
        self.param_item_draft = template.param_item.clone();
        self.param_affix_draft = template.param_affix.clone();
        self.mode_values_draft = template.mode_values.clone();
        self.slot_values_draft = template.slot_values.clone();
        self.affix_overrides_draft = template.affix_key_overrides.clone();
        self.synced_template = Some(template.clone());
    }
}

fn resolve_affix_nid_input(raw: &str, app: &CompanionApp) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(nid) = trimmed.parse::<u32>() {
        return Some(nid);
    }
    let needle = trimmed.to_ascii_lowercase();
    // 1. Prefer an exact/substring match from the active build's target items (explicits & tempered).
    for profile in &app.session.active_build().profiles {
        for item in profile.target_items.values() {
            for affix in item.explicits.iter().chain(item.tempered.iter()) {
                if let Some(nid) = affix.nid
                    && affix.display_text.to_ascii_lowercase().contains(&needle)
                {
                    return Some(nid);
                }
            }
        }
    }
    // 2. Fall back to embedded Season 16 catalog affix lookup.
    let catalog = load_embedded_catalog();
    for (&nid, meta) in &catalog.affixes_by_nid {
        if meta.key.to_ascii_lowercase().contains(&needle) {
            return Some(nid);
        }
        let resolved = catalog.resolve_affix(nid, &[]);
        if resolved.label.to_ascii_lowercase().contains(&needle) {
            return Some(nid);
        }
    }
    None
}

fn format_affix_override_label(nid: u32) -> String {
    let catalog = load_embedded_catalog();
    let resolved = catalog.resolve_affix(nid, &[]);
    if resolved.is_fallback {
        format!("#{nid}")
    } else {
        format!("{} (#{nid})", truncate_ellipsis(&resolved.label, 18))
    }
}

/// Renders whichever modal dialog is currently open.
pub fn render_active_modal(app: &mut CompanionApp, ctx: &egui::Context) {
    let Some(modal_snapshot) = app.active_modal.clone() else {
        return;
    };

    match modal_snapshot {
        ActiveModal::ImportMaxroll {
            mut url_input,
            mut error,
            mut status,
        } => {
            let mut keep_open = true;
            let mut trigger_fetch = false;
            let busy = app.workers.is_maxroll_importing();

            egui::Window::new("Import Maxroll Diablo IV Build")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .fixed_size(vec2(520.0, 0.0))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(
                        RichText::new(
                            "Paste a Maxroll D4 Planner or Build Guide HTTPS URL. Fetches run strictly on demand on a background thread with a >=300s local cache.",
                        )
                        .font(body(13.0))
                        .color(INK2),
                    );
                    ui.label(
                        RichText::new("Examples: https://maxroll.gg/d4/planner/pp1us908 or https://maxroll.gg/d4/build-guides/...")
                            .font(mono(12.0))
                            .color(MUTED),
                    );

                    ui.add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut url_input)
                            .desired_width(f32::INFINITY)
                            .hint_text("https://maxroll.gg/d4/planner/...")
                            .font(mono(13.0)),
                    );

                    if let Some(st) = &status {
                        Frame::new()
                            .fill(D4_HORADRIC_BG)
                            .stroke(Stroke::new(1.0, D4_HORADRIC_BORDER))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    if busy {
                                        ui.spinner();
                                    }
                                    ui.label(RichText::new(st).font(body(12.0)).color(D4_HORADRIC));
                                });
                            });
                    }

                    if let Some(err) = &error {
                        render_error_box(ui, err);
                    }

                    ui.horizontal(|ui| {
                        let import_lbl = if busy { "Importing..." } else { "Import Build" };
                        if theme::primary_button(
                            ui,
                            import_lbl,
                            !busy && !url_input.trim().is_empty(),
                        )
                        .clicked()
                        {
                            trigger_fetch = true;
                        }
                        if theme::ghost_button(ui, "Cancel", 30.0, !busy).clicked() {
                            keep_open = false;
                        }
                    });
                });

            if trigger_fetch {
                let raw = url_input.trim().to_string();
                match validate_maxroll_d4_url(&raw) {
                    Ok(_) => {
                        error = None;
                        status = Some("Fetching Maxroll profile on background worker...".into());
                        if let Err(spawn_err) = app.workers.start_maxroll_import(
                            ctx.clone(),
                            raw,
                            app.paths.maxroll_cache_dir(),
                            MaxrollJobKind::NewBuild,
                        ) {
                            status = None;
                            error = Some(spawn_err);
                        }
                    }
                    Err(err) => {
                        status = None;
                        error = Some(err.to_string());
                    }
                }
            }

            if keep_open {
                app.active_modal = Some(ActiveModal::ImportMaxroll {
                    url_input,
                    error,
                    status,
                });
            } else {
                app.active_modal = None;
            }
        }

        ActiveModal::AttachCompanion {
            target_build_id,
            target_build_name,
            mut url_input,
            mut error,
            mut status,
        } => {
            let mut keep_open = true;
            let mut trigger_fetch = false;
            let busy = app.workers.is_maxroll_importing();

            egui::Window::new("Attach Companion Guide")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .fixed_size(vec2(520.0, 0.0))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(
                        RichText::new(format!(
                            "Merge a companion Leveling or Endgame Maxroll guide onto '{target_build_name}' (same class required). Existing checklists and allocations are preserved."
                        ))
                        .font(body(13.0))
                        .color(INK2),
                    );

                    ui.add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut url_input)
                            .desired_width(f32::INFINITY)
                            .hint_text("https://maxroll.gg/d4/planner/wb6xyg0u")
                            .font(mono(13.0)),
                    );

                    if let Some(st) = &status {
                        Frame::new()
                            .fill(D4_HORADRIC_BG)
                            .stroke(Stroke::new(1.0, D4_HORADRIC_BORDER))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    if busy {
                                        ui.spinner();
                                    }
                                    ui.label(RichText::new(st).font(body(12.0)).color(D4_HORADRIC));
                                });
                            });
                    }

                    if let Some(err) = &error {
                        render_error_box(ui, err);
                    }

                    ui.horizontal(|ui| {
                        let lbl = if busy { "Fetching..." } else { "Attach Guide" };
                        if theme::primary_button(ui, lbl, !busy && !url_input.trim().is_empty())
                            .clicked()
                        {
                            trigger_fetch = true;
                        }
                        if theme::ghost_button(ui, "Cancel", 30.0, !busy).clicked() {
                            keep_open = false;
                        }
                    });
                });

            if trigger_fetch {
                let raw = url_input.trim().to_string();
                match validate_maxroll_d4_url(&raw) {
                    Ok(_) => {
                        error = None;
                        status =
                            Some("Fetching companion Maxroll guide on background worker...".into());
                        if let Err(spawn_err) = app.workers.start_maxroll_import(
                            ctx.clone(),
                            raw,
                            app.paths.maxroll_cache_dir(),
                            MaxrollJobKind::AttachCompanion {
                                target_build_id: target_build_id.clone(),
                            },
                        ) {
                            status = None;
                            error = Some(spawn_err);
                        }
                    }
                    Err(err) => {
                        status = None;
                        error = Some(err.to_string());
                    }
                }
            }

            if keep_open {
                app.active_modal = Some(ActiveModal::AttachCompanion {
                    target_build_id,
                    target_build_name,
                    url_input,
                    error,
                    status,
                });
            } else {
                app.active_modal = None;
            }
        }

        ActiveModal::RenameBuild {
            build_id,
            mut name_input,
            mut error,
        } => {
            let mut keep_open = true;
            let mut commit = false;

            egui::Window::new("Rename Build Pack")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .fixed_size(vec2(420.0, 0.0))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(
                        RichText::new("Enter a new display name (marks build as user-modified so Restore Starters will not overwrite it):")
                            .font(body(13.0))
                            .color(INK2),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut name_input)
                            .desired_width(f32::INFINITY)
                            .font(body(14.0)),
                    );
                    if let Some(err) = &error {
                        render_error_box(ui, err);
                    }
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, "Save Name", true).clicked() {
                            commit = true;
                        }
                        if theme::ghost_button(ui, "Cancel", 30.0, true).clicked() {
                            keep_open = false;
                        }
                    });
                });

            if commit {
                match app.dispatch(
                    ctx,
                    SessionCommand::RenameBuild {
                        build_id: build_id.clone(),
                        new_name: name_input.clone(),
                    },
                ) {
                    Ok(()) => keep_open = false,
                    Err(err) => error = Some(err.to_string()),
                }
            }

            if keep_open {
                app.active_modal = Some(ActiveModal::RenameBuild {
                    build_id,
                    name_input,
                    error,
                });
            } else {
                app.active_modal = None;
            }
        }

        ActiveModal::ImportJson {
            mut json_input,
            mut error,
        } => {
            let mut keep_open = true;
            let mut commit = false;

            egui::Window::new("Import Build Pack JSON")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .fixed_size(vec2(520.0, 320.0))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(
                        RichText::new("Paste a Nem Diablo 4 Companion Build Pack JSON backup (includes checklists & notes; never overwrites Starter Presets):")
                            .font(body(13.0))
                            .color(INK2),
                    );
                    ScrollArea::vertical().max_height(170.0).show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut json_input)
                                .desired_width(f32::INFINITY)
                                .desired_rows(8)
                                .font(mono(12.0)),
                        );
                    });
                    if let Some(err) = &error {
                        render_error_box(ui, err);
                    }
                    ui.horizontal(|ui| {
                        if theme::primary_button(
                            ui,
                            "Import JSON",
                            !json_input.trim().is_empty(),
                        )
                        .clicked()
                        {
                            commit = true;
                        }
                        if theme::ghost_button(ui, "Cancel", 30.0, true).clicked() {
                            keep_open = false;
                        }
                    });
                });

            if commit {
                match app.dispatch(
                    ctx,
                    SessionCommand::ImportBuildJson {
                        json: json_input.clone(),
                    },
                ) {
                    Ok(()) => keep_open = false,
                    Err(err) => error = Some(err.to_string()),
                }
            }

            if keep_open {
                app.active_modal = Some(ActiveModal::ImportJson { json_input, error });
            } else {
                app.active_modal = None;
            }
        }

        ActiveModal::ConfirmDelete {
            build_id,
            build_name,
            mut error,
        } => {
            let mut keep_open = true;
            let mut commit = false;

            egui::Window::new("Delete Build Pack")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .fixed_size(vec2(420.0, 0.0))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(
                        RichText::new(format!(
                            "Delete '{build_name}' and its local tracking progress? Starter Presets can be recovered via Restore Starters."
                        ))
                        .font(body(13.0))
                        .color(INK2),
                    );
                    if let Some(err) = &error {
                        render_error_box(ui, err);
                    }
                    ui.horizontal(|ui| {
                        let del_btn = egui::Button::new(
                            RichText::new("Delete Build").font(semi(13.0)).color(D4_DANGER),
                        )
                        .fill(D4_DANGER_BG)
                        .stroke(Stroke::new(1.0, D4_DANGER_BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(0.0, 30.0));
                        if ui
                            .add(del_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            commit = true;
                        }
                        if theme::ghost_button(ui, "Cancel", 30.0, true).clicked() {
                            keep_open = false;
                        }
                    });
                });

            if commit {
                match app.dispatch(
                    ctx,
                    SessionCommand::DeleteBuild {
                        build_id: build_id.clone(),
                    },
                ) {
                    Ok(()) => keep_open = false,
                    Err(err) => error = Some(err.to_string()),
                }
            }

            if keep_open {
                app.active_modal = Some(ActiveModal::ConfirmDelete {
                    build_id,
                    build_name,
                    error,
                });
            } else {
                app.active_modal = None;
            }
        }

        ActiveModal::CustomLootFilter {
            preset_id,
            mut name_input,
            mut code_input,
            mut error,
        } => {
            let mut keep_open = true;
            let mut save_req = false;
            let mut delete_req = false;
            let is_edit = preset_id.is_some();
            let title = if is_edit {
                "Edit Custom Loot Filter"
            } else {
                "Add Custom Loot Filter"
            };

            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .fixed_size(vec2(520.0, 320.0))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(
                        RichText::new(
                            "Save a Diablo IV native Loot Filter string locally (non-empty, <= 64 KiB). Never modifies Diablo IV game folders.",
                        )
                        .font(body(13.0))
                        .color(INK2),
                    );

                    theme::section_label(ui, "Preset Name");
                    ui.add(
                        egui::TextEdit::singleline(&mut name_input)
                            .desired_width(f32::INFINITY)
                            .hint_text("e.g. My GA + Mythic Push")
                            .font(body(13.0)),
                    );

                    ui.horizontal(|ui| {
                        theme::section_label(ui, "Loot Filter Import Code");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let chars = code_input.chars().count();
                            let bytes = code_input.len();
                            let over = bytes > MAX_LOOT_FILTER_BYTES;
                            ui.label(
                                RichText::new(format!(
                                    "{chars} chars ({bytes}/{MAX_LOOT_FILTER_BYTES} B)"
                                ))
                                .font(mono(12.0))
                                .color(if over { D4_DANGER } else { MUTED }),
                            );
                        });
                    });

                    ScrollArea::vertical()
                        .id_salt("d4_custom_filter_code_scroll")
                        .max_height(145.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut code_input)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(6)
                                    .hint_text("Paste native Diablo IV loot filter string here...")
                                    .font(mono(12.0)),
                            );
                        });

                    if let Some(err) = &error {
                        render_error_box(ui, err);
                    }

                    ui.horizontal(|ui| {
                        let save_lbl = if is_edit {
                            "Save Changes"
                        } else {
                            "Save Filter"
                        };
                        if theme::primary_button(
                            ui,
                            save_lbl,
                            !name_input.trim().is_empty() && !code_input.trim().is_empty(),
                        )
                        .clicked()
                        {
                            save_req = true;
                        }
                        if is_edit {
                            let del_btn = egui::Button::new(
                                RichText::new("Delete").font(semi(13.0)).color(D4_DANGER),
                            )
                            .fill(D4_DANGER_BG)
                            .stroke(Stroke::new(1.0, D4_DANGER_BORDER))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(0.0, 30.0));
                            if ui
                                .add(del_btn)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                delete_req = true;
                            }
                        }
                        if theme::ghost_button(ui, "Cancel", 30.0, true).clicked() {
                            keep_open = false;
                        }
                    });
                });

            if delete_req && let Some(id) = &preset_id {
                match app.dispatch(
                    ctx,
                    SessionCommand::DeleteCustomLootFilter {
                        preset_id: id.clone(),
                    },
                ) {
                    Ok(()) => keep_open = false,
                    Err(err) => error = Some(err.to_string()),
                }
            } else if save_req {
                let cmd = match &preset_id {
                    Some(id) => SessionCommand::UpdateCustomLootFilter {
                        preset_id: id.clone(),
                        name: name_input.clone(),
                        code: code_input.clone(),
                    },
                    None => SessionCommand::AddCustomLootFilter {
                        name: name_input.clone(),
                        code: code_input.clone(),
                    },
                };
                match app.dispatch(ctx, cmd) {
                    Ok(()) => {
                        if preset_id.is_none()
                            && let Some(last) =
                                app.session.persisted_state().custom_loot_filters.last()
                        {
                            app.gear_trade_ui.selected_filter_id = Some(last.id.clone());
                        }
                        keep_open = false;
                    }
                    Err(err) => error = Some(err.to_string()),
                }
            }

            if keep_open {
                app.active_modal = Some(ActiveModal::CustomLootFilter {
                    preset_id,
                    name_input,
                    code_input,
                    error,
                });
            } else {
                app.active_modal = None;
            }
        }
    }
}

/// Renders the quiet top-right Settings gear popover (`380px` wide).
pub fn render_settings_popover(app: &mut CompanionApp, ctx: &egui::Context) {
    if !app.settings_popover_open {
        return;
    }

    let trade_settings = app.session.persisted_state().trade_settings.clone();
    if app.settings_ui.synced_template.as_ref() != Some(&trade_settings.template) {
        app.settings_ui.sync_from_template(&trade_settings.template);
    }

    let startup_update_check = app.session.persisted_state().check_updates_on_startup;
    let cache_entries = count_maxroll_cache_entries(&app.paths.maxroll_cache_dir());
    let updater_status = app.updater.status.clone();
    let updater_busy = app.updater.is_busy();
    let stationary_btn = app.updater.stationary_button();

    let mut pending_cmds: Vec<SessionCommand> = Vec::new();
    let mut save_template_req = false;
    let mut calibrate_url_req = false;
    let mut reset_template_req = false;
    let mut close_req = false;
    let mut clear_cache_req = false;
    let mut update_action_req = false;
    let mut add_affix_override_req = false;
    let active_slot_affixes: Vec<(u32, String)> = app
        .session
        .active_profile()
        .target_items
        .get(&app.session.selected_slot())
        .map(|item| {
            item.explicits
                .iter()
                .chain(item.tempered.iter())
                .filter_map(|a| {
                    let nid = a.nid?;
                    let clean = nem_diablo4_core::normalize_copy_chip_text(&a.display_text);
                    if clean.is_empty() {
                        None
                    } else {
                        Some((nid, clean))
                    }
                })
                .take(4)
                .collect()
        })
        .unwrap_or_default();

    let max_body_h = (ctx.content_rect().height() - 124.0).clamp(200.0, 680.0);

    egui::Window::new("Settings")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::RIGHT_TOP, vec2(-12.0, 56.0))
        .default_width(SETTINGS_POPOVER_W)
        .min_width(SETTINGS_POPOVER_W)
        .max_width(SETTINGS_POPOVER_W)
        .default_height(max_body_h + 64.0)
        .frame(modal_frame())
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Settings & Trade Defaults")
                        .font(display(16.0))
                        .color(INK),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::ghost_button(ui, "Close", 24.0, true).clicked() {
                        close_req = true;
                    }
                });
            });

            ui.separator();

            ScrollArea::vertical()
                .id_salt("d4_settings_popover_scroll")
                .max_height(max_body_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;

                    // 1. diablo.trade Default Realm & Mode.
                    theme::section_label(ui, "diablo.trade Realm & Mode");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        for (realm, lbl) in [
                            (TradeRealm::Seasonal, "Seasonal"),
                            (TradeRealm::Eternal, "Eternal"),
                        ] {
                            let active = trade_settings.realm == realm;
                            if selectable_pill(ui, lbl, active) && !active {
                                pending_cmds.push(SessionCommand::SetTradeRealm { realm });
                            }
                        }
                        for (mode, lbl) in [
                            (TradeMode::Softcore, "Softcore"),
                            (TradeMode::Hardcore, "Hardcore"),
                        ] {
                            let active = trade_settings.mode == mode;
                            if selectable_pill(ui, lbl, active) && !active {
                                pending_cmds.push(SessionCommand::SetTradeMode { mode });
                            }
                        }
                    });

                    ui.separator();

                    // 2. Editable Trade Filter Template Fields.
                    theme::section_label(ui, "Trade Filter Template (https://diablo.trade)");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.settings_ui.base_url_draft)
                            .desired_width(f32::INFINITY)
                            .hint_text("https://diablo.trade/listings/items")
                            .font(mono(12.0)),
                    );

                    ui.columns(2, |cols| {
                        cols[0].horizontal(|ui| {
                            ui.label(RichText::new("Mode").font(body(12.0)).color(MUTED));
                            ui.add(
                                egui::TextEdit::singleline(&mut app.settings_ui.param_mode_draft)
                                    .desired_width(f32::INFINITY)
                                    .font(mono(12.0)),
                            );
                        });
                        cols[1].horizontal(|ui| {
                            ui.label(RichText::new("Slot").font(body(12.0)).color(MUTED));
                            ui.add(
                                egui::TextEdit::singleline(&mut app.settings_ui.param_slot_draft)
                                    .desired_width(f32::INFINITY)
                                    .font(mono(12.0)),
                            );
                        });
                    });
                    ui.columns(2, |cols| {
                        cols[0].horizontal(|ui| {
                            ui.label(RichText::new("Item").font(body(12.0)).color(MUTED));
                            ui.add(
                                egui::TextEdit::singleline(&mut app.settings_ui.param_item_draft)
                                    .desired_width(f32::INFINITY)
                                    .font(mono(12.0)),
                            );
                        });
                        cols[1].horizontal(|ui| {
                            ui.label(RichText::new("Affix").font(body(12.0)).color(MUTED));
                            ui.add(
                                egui::TextEdit::singleline(&mut app.settings_ui.param_affix_draft)
                                    .desired_width(f32::INFINITY)
                                    .font(mono(12.0)),
                            );
                        });
                    });

                    if let Some(err) = &app.settings_ui.template_error {
                        render_error_box(ui, err);
                    }

                    // Collapsible editable mapping rows (`affix_key_overrides`, `slot_values`, `mode_values`, SP6).
                    let mappings_lbl = format!(
                        "{} Edit Mappings (Affix: {} · Slot: {} · Mode: {})",
                        if app.settings_ui.mappings_expanded {
                            "v"
                        } else {
                            ">"
                        },
                        app.settings_ui.affix_overrides_draft.len(),
                        app.settings_ui.slot_values_draft.len(),
                        app.settings_ui.mode_values_draft.len()
                    );
                    if theme::ghost_button(ui, &mappings_lbl, 24.0, true).clicked() {
                        app.settings_ui.mappings_expanded = !app.settings_ui.mappings_expanded;
                    }

                    if app.settings_ui.mappings_expanded {
                        Frame::new()
                            .fill(BG_SURFACE2)
                            .stroke(Stroke::new(1.0, BORDER))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                let map_w = (SETTINGS_POPOVER_W - 52.0).max(260.0);
                                ui.set_min_width(map_w);
                                ui.set_max_width(map_w);
                                ui.spacing_mut().item_spacing.y = 5.0;

                                // (a) Affix Key Overrides (`nid` -> diablo.trade query key)
                                theme::section_label(ui, "Affix Key Overrides (affix_key_overrides)");
                                if app.settings_ui.affix_overrides_draft.is_empty() {
                                    ui.label(
                                        RichText::new(
                                            "No affix overrides yet. Add a NID or affix name below to attach affix filters to diablo.trade links.",
                                        )
                                        .font(body(12.0))
                                        .color(MUTED),
                                    );
                                } else {
                                    let mut remove_nid: Option<u32> = None;
                                    let nids: Vec<u32> = app
                                        .settings_ui
                                        .affix_overrides_draft
                                        .keys()
                                        .copied()
                                        .collect();
                                    for nid in nids {
                                        let lbl = format_affix_override_label(nid);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            ui.add_sized(
                                                vec2(146.0, 22.0),
                                                egui::Label::new(
                                                    RichText::new(&lbl).font(body(12.0)).color(INK2),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(&lbl);
                                            if let Some(val) =
                                                app.settings_ui.affix_overrides_draft.get_mut(&nid)
                                            {
                                                ui.add(
                                                    egui::TextEdit::singleline(val)
                                                        .id_salt(("affix_ov", nid))
                                                        .desired_width(114.0)
                                                        .font(mono(12.0)),
                                                );
                                            }
                                            if theme::ghost_button(ui, "x", 22.0, true).clicked() {
                                                remove_nid = Some(nid);
                                            }
                                        });
                                    }
                                    if let Some(nid) = remove_nid {
                                        app.settings_ui.affix_overrides_draft.remove(&nid);
                                        save_template_req = true;
                                    }
                                }

                                // Quick-pick chips from currently selected slot's affixes.
                                if !active_slot_affixes.is_empty() {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
                                        for (nid, label) in &active_slot_affixes {
                                            if app
                                                .settings_ui
                                                .affix_overrides_draft
                                                .contains_key(nid)
                                            {
                                                continue;
                                            }
                                            let chip = truncate_ellipsis(label, 18);
                                            if theme::ghost_button(
                                                ui,
                                                &format!("+ {chip}"),
                                                22.0,
                                                true,
                                            )
                                            .on_hover_text(format!(
                                                "Fill NID #{nid} ({label}) for override"
                                            ))
                                            .clicked()
                                            {
                                                app.settings_ui.new_affix_input = nid.to_string();
                                            }
                                        }
                                    });
                                }

                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.add(
                                        egui::TextEdit::singleline(
                                            &mut app.settings_ui.new_affix_input,
                                        )
                                        .desired_width(126.0)
                                        .hint_text("NID or affix")
                                        .font(mono(12.0)),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(
                                            &mut app.settings_ui.new_affix_key_input,
                                        )
                                        .desired_width(114.0)
                                        .hint_text("query key")
                                        .font(mono(12.0)),
                                    );
                                    let can_add = !app.settings_ui.new_affix_input.trim().is_empty()
                                        && !app.settings_ui.new_affix_key_input.trim().is_empty();
                                    if theme::ghost_button(ui, "Add", 24.0, can_add).clicked() {
                                        add_affix_override_req = true;
                                    }
                                });

                                ui.separator();

                                // (b) Slot Values (`slot_values`)
                                theme::section_label(ui, "Slot Values (slot_values)");
                                let mut remove_slot: Option<GearSlotId> = None;
                                let slot_keys: Vec<GearSlotId> = app
                                    .settings_ui
                                    .slot_values_draft
                                    .keys()
                                    .copied()
                                    .collect();
                                for slot in slot_keys {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.add_sized(
                                            vec2(96.0, 22.0),
                                            egui::Label::new(
                                                RichText::new(gear_slot_label(slot))
                                                    .font(body(12.0))
                                                    .color(INK2),
                                            )
                                            .truncate(),
                                        );
                                        if let Some(val) =
                                            app.settings_ui.slot_values_draft.get_mut(&slot)
                                        {
                                            ui.add(
                                                egui::TextEdit::singleline(val)
                                                    .id_salt(("slot_val", slot))
                                                    .desired_width(164.0)
                                                    .font(mono(12.0)),
                                            );
                                        }
                                        if theme::ghost_button(ui, "x", 22.0, true).clicked() {
                                            remove_slot = Some(slot);
                                        }
                                    });
                                }
                                if let Some(slot) = remove_slot {
                                    app.settings_ui.slot_values_draft.remove(&slot);
                                    save_template_req = true;
                                }
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    egui::ComboBox::from_id_salt("d4_settings_slot_add")
                                        .selected_text(
                                            RichText::new(gear_slot_label(
                                                app.settings_ui.new_slot_select,
                                            ))
                                            .font(body(12.0)),
                                        )
                                        .width(102.0)
                                        .show_ui(ui, |ui| {
                                            for slot in ALL_GEAR_SLOTS {
                                                ui.selectable_value(
                                                    &mut app.settings_ui.new_slot_select,
                                                    slot,
                                                    gear_slot_label(slot),
                                                );
                                            }
                                        });
                                    ui.add(
                                        egui::TextEdit::singleline(
                                            &mut app.settings_ui.new_slot_value_input,
                                        )
                                        .desired_width(136.0)
                                        .hint_text("slot value")
                                        .font(mono(12.0)),
                                    );
                                    let can_set_slot =
                                        !app.settings_ui.new_slot_value_input.trim().is_empty();
                                    if theme::ghost_button(ui, "Set", 24.0, can_set_slot).clicked()
                                    {
                                        let val = app
                                            .settings_ui
                                            .new_slot_value_input
                                            .trim()
                                            .to_string();
                                        app.settings_ui
                                            .slot_values_draft
                                            .insert(app.settings_ui.new_slot_select, val);
                                        app.settings_ui.new_slot_value_input.clear();
                                        save_template_req = true;
                                    }
                                });

                                ui.separator();

                                // (c) Mode Values (`mode_values`)
                                theme::section_label(ui, "Mode Values (mode_values)");
                                let mut remove_mode: Option<String> = None;
                                let mode_keys: Vec<String> =
                                    app.settings_ui.mode_values_draft.keys().cloned().collect();
                                for key in mode_keys {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.add_sized(
                                            vec2(118.0, 22.0),
                                            egui::Label::new(
                                                RichText::new(&key).font(mono(12.0)).color(INK2),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(&key);
                                        if let Some(val) =
                                            app.settings_ui.mode_values_draft.get_mut(&key)
                                        {
                                            ui.add(
                                                egui::TextEdit::singleline(val)
                                                    .id_salt(("mode_val", &key))
                                                    .desired_width(142.0)
                                                    .font(mono(12.0)),
                                            );
                                        }
                                        if theme::ghost_button(ui, "x", 22.0, true).clicked() {
                                            remove_mode = Some(key);
                                        }
                                    });
                                }
                                if let Some(key) = remove_mode {
                                    app.settings_ui.mode_values_draft.remove(&key);
                                    save_template_req = true;
                                }
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.add(
                                        egui::TextEdit::singleline(
                                            &mut app.settings_ui.new_mode_key_input,
                                        )
                                        .desired_width(120.0)
                                        .hint_text("mode key")
                                        .font(mono(12.0)),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(
                                            &mut app.settings_ui.new_mode_value_input,
                                        )
                                        .desired_width(120.0)
                                        .hint_text("mode value")
                                        .font(mono(12.0)),
                                    );
                                    let can_set_mode =
                                        !app.settings_ui.new_mode_key_input.trim().is_empty()
                                            && !app
                                                .settings_ui
                                                .new_mode_value_input
                                                .trim()
                                                .is_empty();
                                    if theme::ghost_button(ui, "Set", 24.0, can_set_mode).clicked()
                                    {
                                        let k =
                                            app.settings_ui.new_mode_key_input.trim().to_string();
                                        let v = app
                                            .settings_ui
                                            .new_mode_value_input
                                            .trim()
                                            .to_string();
                                        app.settings_ui.mode_values_draft.insert(k, v);
                                        app.settings_ui.new_mode_key_input.clear();
                                        app.settings_ui.new_mode_value_input.clear();
                                        save_template_req = true;
                                    }
                                });
                            });
                    }

                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, "Save Template", true).clicked() {
                            save_template_req = true;
                        }
                        if theme::ghost_button(ui, "Reset", 28.0, true).clicked() {
                            reset_template_req = true;
                        }
                    });

                    // 3. Offline Browser-URL Calibrator (zero network calls).
                    theme::section_label(ui, "Offline Browser-URL Calibrator");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut app.settings_ui.browser_url_input)
                                .desired_width(198.0)
                                .hint_text("https://diablo.trade/listings/items?...")
                                .font(mono(12.0)),
                        );
                        if theme::ghost_button(
                            ui,
                            "Calibrate from URL",
                            26.0,
                            !app.settings_ui.browser_url_input.trim().is_empty(),
                        )
                        .clicked()
                        {
                            calibrate_url_req = true;
                        }
                    });
                    if let Some(err) = &app.settings_ui.calibrator_error {
                        render_error_box(ui, err);
                    }

                    ui.separator();

                    // 4. Maxroll Cache Readout + Clear button.
                    let entry_word = if cache_entries == 1 {
                        "entry"
                    } else {
                        "entries"
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Cache: {cache_entries} cached {entry_word}"))
                                .font(mono(12.0))
                                .color(INK2),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::ghost_button(ui, "Clear Maxroll Cache", 24.0, true).clicked()
                            {
                                clear_cache_req = true;
                            }
                        });
                    });

                    ui.separator();

                    // 5. Option A1 SHA-256 Self-Updater Controls.
                    let (status_text, status_col) = match &updater_status {
                        UpdateStatus::Idle => (format!("v{APP_VERSION} · Ready"), MUTED),
                        UpdateStatus::Checking { .. } => (STATUS_CHECKING.to_string(), INK2),
                        UpdateStatus::UpToDate => {
                            (format!("Up to date (v{APP_VERSION})"), D4_HORADRIC)
                        }
                        UpdateStatus::Available(info) => (
                            format!("v{} available (SHA-256 checked on download)", info.version),
                            D4_HORADRIC,
                        ),
                        UpdateStatus::Downloading { info, progress } => (
                            format!(
                                "Downloading v{} ({})",
                                info.version,
                                progress.format_label()
                            ),
                            INK2,
                        ),
                        UpdateStatus::Verifying { .. } => (STATUS_VERIFYING.to_string(), INK2),
                        UpdateStatus::ReadyToInstall { info, .. } => (
                            format!("v{} verified & ready to install", info.version),
                            D4_HORADRIC,
                        ),
                        UpdateStatus::Installing { .. } => (STATUS_INSTALLING.to_string(), BRAND),
                        UpdateStatus::Error { message, .. } => (message.clone(), D4_DANGER),
                    };

                    ui.horizontal(|ui| {
                        theme::section_label(ui, "Updates (Option A1)");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(status_text)
                                    .font(body(12.0))
                                    .color(status_col),
                            );
                        });
                    });

                    let mut startup_toggle = startup_update_check;
                    if ui
                        .checkbox(
                            &mut startup_toggle,
                            RichText::new("Check for updates on startup (non-blocking)")
                                .font(body(12.0))
                                .color(INK2),
                        )
                        .changed()
                    {
                        pending_cmds.push(SessionCommand::SetStartupUpdateCheck {
                            enabled: startup_toggle,
                        });
                    }

                    ui.horizontal(|ui| {
                        let (btn_lbl, btn_enabled, is_primary) = match &stationary_btn {
                            Some(sb) => (sb.label.as_str(), sb.enabled, !sb.is_error),
                            None => ("Check Updates", !updater_busy, false),
                        };
                        let clicked = if is_primary {
                            theme::primary_button(ui, btn_lbl, btn_enabled).clicked()
                        } else {
                            theme::ghost_button(ui, btn_lbl, 26.0, btn_enabled).clicked()
                        };
                        if clicked {
                            update_action_req = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("SHA-256 · v{APP_VERSION}"))
                                    .font(mono(12.0))
                                    .color(D4_HORADRIC),
                            );
                        });
                    });
                });
        });

    for cmd in pending_cmds {
        let _ = app.dispatch(ctx, cmd);
    }

    if add_affix_override_req {
        let raw_affix = app.settings_ui.new_affix_input.trim().to_string();
        let raw_key = app.settings_ui.new_affix_key_input.trim().to_string();
        if let Some(nid) = resolve_affix_nid_input(&raw_affix, app) {
            app.settings_ui.affix_overrides_draft.insert(nid, raw_key);
            app.settings_ui.new_affix_input.clear();
            app.settings_ui.new_affix_key_input.clear();
            app.settings_ui.template_error = None;
            save_template_req = true;
        } else {
            app.settings_ui.template_error = Some(format!(
                "Could not resolve affix '{raw_affix}' to a numeric catalog NID."
            ));
        }
    }

    if save_template_req {
        let mut updated = trade_settings.template.clone();
        updated.base_url = app.settings_ui.base_url_draft.trim().to_string();
        updated.param_mode = app.settings_ui.param_mode_draft.trim().to_string();
        updated.param_slot = app.settings_ui.param_slot_draft.trim().to_string();
        updated.param_item = app.settings_ui.param_item_draft.trim().to_string();
        updated.param_affix = app.settings_ui.param_affix_draft.trim().to_string();
        updated.mode_values = app
            .settings_ui
            .mode_values_draft
            .iter()
            .filter(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty())
            .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
            .collect();
        updated.slot_values = app
            .settings_ui
            .slot_values_draft
            .iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(&k, v)| (k, v.trim().to_string()))
            .collect();
        updated.affix_key_overrides = app
            .settings_ui
            .affix_overrides_draft
            .iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(&k, v)| (k, v.trim().to_string()))
            .collect();
        match app.dispatch(
            ctx,
            SessionCommand::UpdateTradeFilterTemplate { template: updated },
        ) {
            Ok(()) => {
                app.settings_ui.template_error = None;
                let latest = app
                    .session
                    .persisted_state()
                    .trade_settings
                    .template
                    .clone();
                app.settings_ui.sync_from_template(&latest);
            }
            Err(err) => {
                app.settings_ui.template_error = Some(err.to_string());
            }
        }
    }

    if calibrate_url_req {
        let raw_url = app.settings_ui.browser_url_input.trim().to_string();
        match app.dispatch(
            ctx,
            SessionCommand::ApplyTradeTemplateFromBrowserUrl { raw_url },
        ) {
            Ok(()) => {
                app.settings_ui.calibrator_error = None;
                app.settings_ui.template_error = None;
                app.settings_ui.browser_url_input.clear();
                let latest = app
                    .session
                    .persisted_state()
                    .trade_settings
                    .template
                    .clone();
                app.settings_ui.sync_from_template(&latest);
            }
            Err(err) => {
                app.settings_ui.calibrator_error = Some(err.to_string());
            }
        }
    }

    if reset_template_req
        && app
            .dispatch(ctx, SessionCommand::ResetTradeFilterTemplate)
            .is_ok()
    {
        app.settings_ui.template_error = None;
        app.settings_ui.calibrator_error = None;
        let latest = app
            .session
            .persisted_state()
            .trade_settings
            .template
            .clone();
        app.settings_ui.sync_from_template(&latest);
    }

    if clear_cache_req {
        match clear_maxroll_cache(&app.paths.maxroll_cache_dir()) {
            Ok(count) => app.show_toast(format!("Cleared {count} cached Maxroll file(s)."), false),
            Err(err) => app.show_toast(format!("Could not clear cache: {err}"), true),
        }
    }

    if update_action_req {
        app.handle_update_action_click();
    }

    if close_req {
        app.settings_popover_open = false;
    }
}

/// Renders the active non-blocking toast in the bottom-right corner.
pub fn render_toast(app: &mut CompanionApp, ctx: &egui::Context) {
    app.prune_expired_toast();
    let Some(toast) = app.toast.clone() else {
        return;
    };

    let (bg, border, fg) = if toast.is_error {
        (D4_DANGER_BG, D4_DANGER, D4_DANGER)
    } else {
        (BG_SURFACE, BRAND, INK)
    };

    egui::Area::new(egui::Id::NULL.with("d4_shell_toast"))
        .anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -16.0))
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            Frame::new()
                .fill(bg)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_max_width(420.0);
                    ui.label(RichText::new(toast.text).font(semi(13.0)).color(fg));
                });
        });
}

fn modal_frame() -> Frame {
    Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, BORDER_HI))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
}

fn render_error_box(ui: &mut egui::Ui, err: &str) {
    Frame::new()
        .fill(D4_DANGER_BG)
        .stroke(Stroke::new(1.0, D4_DANGER_BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(err).font(body(12.0)).color(D4_DANGER));
        });
}

fn selectable_pill(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    let btn = egui::Button::new(RichText::new(label).font(semi(12.0)).color(if active {
        INK
    } else {
        MUTED
    }))
    .fill(if active { BRAND_BG } else { BG_SURFACE2 })
    .stroke(Stroke::new(1.0, if active { BRAND } else { BORDER }))
    .corner_radius(CornerRadius::same(6))
    .min_size(vec2(0.0, 26.0));
    ui.add(btn)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
