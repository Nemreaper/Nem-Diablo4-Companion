//! Canonical `nem-desktop-brand` Obsidian surface tokens, protected Diablo IV
//! rarity/semantic palette, `S3 — Horned Roman-IV Brand` icon loaders, and
//! typography stack (`Segoe UI` / `Bahnschrift` / `Cascadia Mono` with bundled
//! SIL OFL `Barlow` & `IBM Plex Mono` fallbacks and strict `12px` font floor).
//!
//! All neutral UI surfaces are strictly achromatic (`R == G == B`).
//! Zero 5-color rainbow bar exists anywhere in this crate.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, RichText, Sense, Stroke, StrokeKind, TextStyle, TextureHandle, TextureOptions, Ui,
    Vec2, pos2, vec2,
};
use nem_diablo4_core::ItemRarity;

use crate::{ICON_64_RGBA, ICON_256_PNG};

/// Embedded `64x64` RGBA window icon dimension.
pub const WINDOW_ICON_SIZE: u32 = 64;

/// Hard minimum typography size across the entire Nem desktop suite (`12px`).
pub const MIN_FONT_SIZE: f32 = 12.0;

// ---------------------------------------------------------------------------
// Strictly Achromatic Nem-Obsidian Neutral Surface Ladder (`R == G == B`)
// ---------------------------------------------------------------------------

/// Deepest inset wells, topbar tab pill well, canvas backdrop, progress tracks (`#090909`).
pub const BG_VOID: Color32 = Color32::from_rgb(0x09, 0x09, 0x09);
/// Inset well alias (`#090909`).
pub const BG_WELL: Color32 = Color32::from_rgb(0x09, 0x09, 0x09);
/// Dark ink on solid `#FF6A00` primary buttons (`#0B0B0B`).
pub const INK_ON_BRAND: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0B);
/// Main window canvas (`#0D0D0D`).
pub const BG_CANVAS: Color32 = Color32::from_rgb(0x0D, 0x0D, 0x0D);
/// Recessed input / dropdown well (`#0F0F0F`).
pub const BG_INPUT: Color32 = Color32::from_rgb(0x0F, 0x0F, 0x0F);
/// `52px` top navigation bar and persistent Command Rail (`#111111`).
pub const BG_RAIL: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
/// Topbar alias (`#111111`).
pub const BG_TOPBAR: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
/// Subtle recessed row / muted locked card surface (`#141414`).
pub const BG_ROW_ALT: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
/// Primary content cards and tab panes (`#161616`).
pub const BG_SURFACE: Color32 = Color32::from_rgb(0x16, 0x16, 0x16);
/// Panel header bar (`#181818`).
pub const BG_PANEL_HEADER: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
/// Elevated inner cards, ghost buttons, inputs, popovers (`#1E1E1E`).
pub const BG_SURFACE2: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x1E);
/// Hover fill for buttons and selectable rows, subtle canvas gridlines (`#262626`).
pub const BG_SURFACE_HI: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
/// Hairline internal separators (`#222222`).
pub const ROW_LINE: Color32 = Color32::from_rgb(0x22, 0x22, 0x22);
/// Panel and card borders (`1px`, `#2D2D2D`).
pub const BORDER: Color32 = Color32::from_rgb(0x2D, 0x2D, 0x2D);
/// Focused controls, popovers, active borders (`#424242`).
pub const BORDER_HI: Color32 = Color32::from_rgb(0x42, 0x42, 0x42);
/// Hovered control border (`#5A5A5A`).
pub const BORDER_HOVER: Color32 = Color32::from_rgb(0x5A, 0x5A, 0x5A);

/// Primary high-contrast ink (`#F3F3F3`, `>= 15.5:1` on `BG_SURFACE`).
pub const INK: Color32 = Color32::from_rgb(0xF3, 0xF3, 0xF3);
/// Secondary body copy (`#C8C8C8`, `>= 10.5:1`).
pub const INK2: Color32 = Color32::from_rgb(0xC8, 0xC8, 0xC8);
/// Uppercase section headers and metadata (`#9E9E9E`, `>= 6.3:1` WCAG AA+).
pub const MUTED: Color32 = Color32::from_rgb(0x9E, 0x9E, 0x9E);
/// Disabled / muted placeholder ink (`#888888`).
pub const INK_DIM: Color32 = Color32::from_rgb(0x88, 0x88, 0x88);

/// Authoritative list of every neutral surface/border/ink token for automated `R == G == B` audits.
pub const NEUTRAL_SURFACE_TOKENS: &[(&str, Color32)] = &[
    ("BG_VOID", BG_VOID),
    ("BG_WELL", BG_WELL),
    ("INK_ON_BRAND", INK_ON_BRAND),
    ("BG_CANVAS", BG_CANVAS),
    ("BG_INPUT", BG_INPUT),
    ("BG_RAIL", BG_RAIL),
    ("BG_TOPBAR", BG_TOPBAR),
    ("BG_ROW_ALT", BG_ROW_ALT),
    ("BG_SURFACE", BG_SURFACE),
    ("BG_PANEL_HEADER", BG_PANEL_HEADER),
    ("BG_SURFACE2", BG_SURFACE2),
    ("BG_SURFACE_HI", BG_SURFACE_HI),
    ("ROW_LINE", ROW_LINE),
    ("BORDER", BORDER),
    ("BORDER_HI", BORDER_HI),
    ("BORDER_HOVER", BORDER_HOVER),
    ("INK", INK),
    ("INK2", INK2),
    ("MUTED", MUTED),
    ("INK_DIM", INK_DIM),
];

// ---------------------------------------------------------------------------
// Suite Brand Focal Accents
// ---------------------------------------------------------------------------

/// Primary CTA fill (`#0B0B0B` dark ink), active tab underline, selected border (`#FF6A00`).
pub const BRAND: Color32 = Color32::from_rgb(0xFF, 0x6A, 0x00);
/// Active tab / row / slot subtle ember fill (`#261810`).
pub const BRAND_BG: Color32 = Color32::from_rgb(0x26, 0x18, 0x10);
/// Secondary warm accent, Masterwork rank, Tempering sub-headers (`#E09548`).
pub const BRONZE: Color32 = Color32::from_rgb(0xE0, 0x95, 0x48);
/// Locked `S3 — Horned Roman-IV Brand` desktop app icon signature color (`#E62038` Hellfire Crimson).
pub const ICON_HELLFIRE_CRIMSON: Color32 = Color32::from_rgb(0xE6, 0x20, 0x38);

// ---------------------------------------------------------------------------
// Protected Diablo IV Rarity & Semantic Colors (Never Muted)
// ---------------------------------------------------------------------------

pub const D4_MAGIC: Color32 = Color32::from_rgb(0x6B, 0x9A, 0xFF);
pub const D4_MAGIC_BG: Color32 = Color32::from_rgb(0x14, 0x1C, 0x2B);
pub const D4_MAGIC_BORDER: Color32 = Color32::from_rgb(0x2B, 0x45, 0x7A);

pub const D4_RARE: Color32 = Color32::from_rgb(0xF2, 0xD0, 0x6B);
pub const D4_RARE_BG: Color32 = Color32::from_rgb(0x26, 0x20, 0x12);
pub const D4_RARE_BORDER: Color32 = Color32::from_rgb(0x6B, 0x5C, 0x24);

pub const D4_LEGENDARY: Color32 = Color32::from_rgb(0xF5, 0x8C, 0x2B);
pub const D4_LEGENDARY_BG: Color32 = Color32::from_rgb(0x29, 0x1A, 0x0E);
pub const D4_LEGENDARY_BORDER: Color32 = Color32::from_rgb(0x6B, 0x3E, 0x17);

pub const D4_UNIQUE: Color32 = Color32::from_rgb(0xD8, 0xA8, 0x6C);
pub const D4_UNIQUE_BG: Color32 = Color32::from_rgb(0x24, 0x1C, 0x13);
pub const D4_UNIQUE_BORDER: Color32 = Color32::from_rgb(0x6B, 0x50, 0x2F);

pub const D4_MYTHIC: Color32 = Color32::from_rgb(0xC0, 0x84, 0xFC);
pub const D4_MYTHIC_BG: Color32 = Color32::from_rgb(0x21, 0x15, 0x2E);
pub const D4_MYTHIC_BORDER: Color32 = Color32::from_rgb(0x6B, 0x3F, 0xA0);

pub const D4_GREATER_AFFIX: Color32 = Color32::from_rgb(0xFA, 0xCC, 0x15);
pub const D4_GREATER_AFFIX_BG: Color32 = Color32::from_rgb(0x26, 0x20, 0x0D);
pub const D4_GREATER_AFFIX_BORDER: Color32 = Color32::from_rgb(0x7A, 0x63, 0x14);

pub const D4_HORADRIC: Color32 = Color32::from_rgb(0x38, 0xD3, 0x99);
pub const D4_NEXT: Color32 = D4_HORADRIC;
pub const D4_HORADRIC_BG: Color32 = Color32::from_rgb(0x12, 0x2A, 0x22);
pub const D4_HORADRIC_BORDER: Color32 = Color32::from_rgb(0x23, 0x61, 0x4F);

pub const D4_GLYPH: Color32 = Color32::from_rgb(0xE1, 0x1D, 0x48);
pub const D4_GLYPH_BG: Color32 = Color32::from_rgb(0x2C, 0x16, 0x1A);
pub const D4_GLYPH_BORDER: Color32 = Color32::from_rgb(0x75, 0x39, 0x3F);

pub const D4_DANGER: Color32 = Color32::from_rgb(0xF2, 0x6B, 0x6B);
pub const D4_DANGER_BG: Color32 = Color32::from_rgb(0x2C, 0x16, 0x1A);
pub const D4_DANGER_BORDER: Color32 = Color32::from_rgb(0x75, 0x39, 0x3F);

/// Returns `true` when `c` is strictly achromatic (`R == G == B`).
pub const fn is_achromatic(c: Color32) -> bool {
    c.r() == c.g() && c.g() == c.b()
}

/// Maps a Diablo IV [`ItemRarity`] to its protected `(ink, bg, border)` semantic triplet.
pub const fn rarity_colors(rarity: ItemRarity) -> (Color32, Color32, Color32) {
    match rarity {
        ItemRarity::Normal => (INK2, BG_SURFACE2, BORDER),
        ItemRarity::Magic => (D4_MAGIC, D4_MAGIC_BG, D4_MAGIC_BORDER),
        ItemRarity::Rare => (D4_RARE, D4_RARE_BG, D4_RARE_BORDER),
        ItemRarity::Legendary => (D4_LEGENDARY, D4_LEGENDARY_BG, D4_LEGENDARY_BORDER),
        ItemRarity::Unique => (D4_UNIQUE, D4_UNIQUE_BG, D4_UNIQUE_BORDER),
        ItemRarity::Mythic => (D4_MYTHIC, D4_MYTHIC_BG, D4_MYTHIC_BORDER),
    }
}

/// Returns the embedded `64x64` RGBA window & taskbar icon (`S3 — Horned Roman-IV Brand`).
pub fn window_icon_data() -> egui::IconData {
    egui::IconData {
        rgba: ICON_64_RGBA.to_vec(),
        width: WINDOW_ICON_SIZE,
        height: WINDOW_ICON_SIZE,
    }
}

/// Decodes embedded PNG bytes into an [`egui::ColorImage`] using `eframe`'s PNG decoder.
pub fn decode_png_to_color_image(bytes: &[u8]) -> Result<ColorImage, String> {
    let icon = eframe::icon_data::from_png_bytes(bytes)
        .map_err(|err| format!("PNG decode failed: {err}"))?;
    let w = icon.width as usize;
    let h = icon.height as usize;
    if w == 0 || h == 0 || icon.rgba.len() != w * h * 4 {
        return Err(format!(
            "invalid decoded RGBA dimensions ({w}x{h}, {} bytes)",
            icon.rgba.len()
        ));
    }
    Ok(ColorImage::from_rgba_unmultiplied([w, h], &icon.rgba))
}

/// Decodes and uploads the locked `256x256` `S3` PNG icon lockup onto `ctx`
/// for the `52px` topbar's `28x28` brand lockup.
pub fn load_brand_icon_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let image = decode_png_to_color_image(ICON_256_PNG).ok()?;
    Some(ctx.load_texture("nem_diablo4_s3_brand_icon", image, TextureOptions::LINEAR))
}

// ---------------------------------------------------------------------------
// Typography Helpers (`12px` Hard Floor)
// ---------------------------------------------------------------------------

pub fn body(size: f32) -> FontId {
    FontId::new(size.max(MIN_FONT_SIZE), FontFamily::Proportional)
}

pub fn semi(size: f32) -> FontId {
    FontId::new(size.max(MIN_FONT_SIZE), FontFamily::Name("semi".into()))
}

pub fn display(size: f32) -> FontId {
    FontId::new(size.max(MIN_FONT_SIZE), FontFamily::Name("display".into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size.max(MIN_FONT_SIZE), FontFamily::Monospace)
}

pub fn monob(size: f32) -> FontId {
    FontId::new(size.max(MIN_FONT_SIZE), FontFamily::Name("monob".into()))
}

#[cfg(windows)]
fn load_windows_system_font(file: &str, weight: Option<f32>) -> Option<FontData> {
    let root = std::env::var_os("WINDIR")?;
    let bytes = std::fs::read(std::path::Path::new(&root).join("Fonts").join(file)).ok()?;
    let mut data = FontData::from_owned(bytes);
    if let Some(w) = weight {
        data.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", w)]);
    }
    Some(data)
}

#[cfg(not(windows))]
fn load_windows_system_font(_file: &str, _weight: Option<f32>) -> Option<FontData> {
    None
}

/// Builds the canonical Nem desktop suite `FontDefinitions`:
/// - `Proportional`: `Segoe UI` -> bundled `Barlow Medium` -> `IBM Plex Mono`
/// - `semi`: `Segoe UI Semibold` -> bundled `Barlow SemiBold` -> `IBM Plex Mono`
/// - `display`: `Bahnschrift Bold` (`wght=700`) -> bundled `Barlow SemiCondensed Bold` -> `IBM Plex Mono`
/// - `Monospace`: `Cascadia Mono` (`wght=400`) -> bundled `IBM Plex Mono Regular` -> `Barlow`
/// - `monob`: `Cascadia Mono` (`wght=700`) -> bundled `IBM Plex Mono SemiBold` -> `Barlow`
pub fn build_font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let default_prop_tail = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let bundled: [(&str, &'static [u8]); 5] = [
        (
            "barlow",
            include_bytes!("../assets/fonts/Barlow-Medium.ttf"),
        ),
        (
            "barlow-semi",
            include_bytes!("../assets/fonts/Barlow-SemiBold.ttf"),
        ),
        (
            "barlow-bold",
            include_bytes!("../assets/fonts/BarlowSemiCondensed-Bold.ttf"),
        ),
        (
            "plex",
            include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
        ),
        (
            "plex-bold",
            include_bytes!("../assets/fonts/IBMPlexMono-SemiBold.ttf"),
        ),
    ];
    for (name, bytes) in bundled {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }

    let mut symbol_fallbacks: Vec<String> = Vec::new();
    for (name, file) in [
        ("sys_sym_mono", "CascadiaMono.ttf"),
        ("sys_sym_ui", "seguisym.ttf"),
    ] {
        if let Some(data) = load_windows_system_font(file, None) {
            fonts.font_data.insert(name.into(), Arc::new(data));
            symbol_fallbacks.push(name.into());
        }
    }

    let families = [
        (
            FontFamily::Proportional,
            "segoeui.ttf",
            None,
            "barlow",
            "plex",
        ),
        (
            FontFamily::Name("semi".into()),
            "seguisb.ttf",
            None,
            "barlow-semi",
            "plex",
        ),
        (
            FontFamily::Name("display".into()),
            "bahnschrift.ttf",
            Some(700.0),
            "barlow-bold",
            "plex",
        ),
        (
            FontFamily::Monospace,
            "CascadiaMono.ttf",
            Some(400.0),
            "plex",
            "barlow",
        ),
        (
            FontFamily::Name("monob".into()),
            "CascadiaMono.ttf",
            Some(700.0),
            "plex-bold",
            "barlow",
        ),
    ];

    for (i, (family, file, weight, fallback, last)) in families.into_iter().enumerate() {
        let mut chain = vec![fallback.to_string(), last.to_string()];
        if let Some(data) = load_windows_system_font(file, weight) {
            let name = format!("sys_font_{i}");
            fonts.font_data.insert(name.clone(), Arc::new(data));
            chain.insert(0, name);
        }
        for sym in &symbol_fallbacks {
            if !chain.contains(sym) {
                chain.push(sym.clone());
            }
        }
        for tail in &default_prop_tail {
            if !chain.contains(tail) {
                chain.push(tail.clone());
            }
        }
        fonts.families.insert(family, chain);
    }

    fonts
}

/// Installs the canonical Nem-Obsidian dark visuals, font stack, and 5-step type scale (`>=12px`).
pub fn install_theme(ctx: &egui::Context) {
    ctx.set_fonts(build_font_definitions());

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_SURFACE;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_RAIL;
    visuals.override_text_color = Some(INK);
    visuals.hyperlink_color = BRONZE;
    visuals.warn_fg_color = D4_RARE;
    visuals.error_fg_color = D4_DANGER;

    for w in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(6);
    }

    visuals.widgets.noninteractive.bg_fill = BG_RAIL;
    visuals.widgets.noninteractive.weak_bg_fill = BG_RAIL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, INK2);

    visuals.widgets.inactive.bg_fill = BG_SURFACE2;
    visuals.widgets.inactive.weak_bg_fill = BG_SURFACE2;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_HI);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, INK);

    visuals.widgets.hovered.bg_fill = BG_SURFACE_HI;
    visuals.widgets.hovered.weak_bg_fill = BG_SURFACE_HI;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_HOVER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, INK);

    visuals.widgets.active.bg_fill = BRAND_BG;
    visuals.widgets.active.weak_bg_fill = BRAND_BG;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, BRAND);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, INK);

    visuals.widgets.open.bg_fill = BG_SURFACE2;
    visuals.widgets.open.weak_bg_fill = BG_SURFACE2;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, BORDER_HI);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, INK);

    visuals.selection.bg_fill = BRAND_BG;
    visuals.selection.stroke = Stroke::new(1.0, BRAND);
    visuals.window_stroke = Stroke::new(1.0, BORDER_HI);
    visuals.window_corner_radius = CornerRadius::same(10);

    ctx.set_visuals(visuals);

    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.text_styles.insert(TextStyle::Body, body(14.0));
        style.text_styles.insert(TextStyle::Button, semi(13.0));
        style.text_styles.insert(TextStyle::Small, body(12.0));
        style.text_styles.insert(TextStyle::Monospace, mono(13.0));
        style.text_styles.insert(TextStyle::Heading, display(20.0));
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.spacing.interact_size = vec2(28.0, 26.0);
        style.spacing.scroll.bar_width = 6.0;
        style.spacing.scroll.floating = false;
    });
}

// ---------------------------------------------------------------------------
// Reusable Nem-Obsidian UI Chrome Primitives
// ---------------------------------------------------------------------------

/// Primary content panel (`#161616`, `1px #2D2D2D`, `10px` radius).
pub fn panel_frame() -> Frame {
    Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::ZERO)
}

/// Inner elevated card (`#1E1E1E`, `1px #2D2D2D`, `8px` radius).
pub fn inner_card_frame() -> Frame {
    Frame::new()
        .fill(BG_SURFACE2)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
}

/// Visibly muted / locked card (`#141414`, `1px #2D2D2D`, `8px` radius).
pub fn muted_card_frame() -> Frame {
    Frame::new()
        .fill(BG_ROW_ALT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
}

/// Callout card with a `3px` colored left accent bar (`BRAND` or `D4_HORADRIC`).
pub fn callout_card(ui: &mut Ui, accent: Color32, add_contents: impl FnOnce(&mut Ui)) {
    let resp = inner_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        add_contents(ui);
    });
    let r = resp.response.rect;
    let bar = egui::Rect::from_min_max(
        pos2(r.left() + 1.0, r.top() + 3.0),
        pos2(r.left() + 4.0, r.bottom() - 3.0),
    );
    ui.painter().rect_filled(bar, CornerRadius::same(1), accent);
}

/// Compact uppercase section label (`12px` SemiBold, `MUTED`).
pub fn section_label(ui: &mut Ui, label: &str) {
    ui.label(
        RichText::new(label.to_uppercase())
            .font(semi(12.0))
            .color(MUTED),
    );
}

/// Right-first panel header bar that places `right_widget` flush right FIRST,
/// then renders `title` strictly inside the remaining left rect with
/// `TextWrapMode::Truncate` so titles and status pills never collide.
pub fn panel_header_row(
    ui: &mut Ui,
    inner_w: f32,
    pad_x: i8,
    pad_y: i8,
    title: &str,
    right_widget: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .fill(BG_PANEL_HEADER)
        .corner_radius(CornerRadius {
            nw: 9,
            ne: 9,
            sw: 0,
            se: 0,
        })
        .inner_margin(Margin::symmetric(pad_x, pad_y))
        .show(ui, |ui| {
            let content_w = (inner_w - f32::from(pad_x) * 2.0).max(140.0);
            ui.set_min_width(content_w);
            ui.set_max_width(content_w);
            ui.allocate_ui_with_layout(
                vec2(content_w, 24.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    right_widget(ui);
                    let rem_w = ui.available_width().max(24.0);
                    ui.allocate_ui_with_layout(
                        vec2(rem_w, 24.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_max_width(rem_w);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(title).font(display(16.0)).color(INK),
                                )
                                .truncate(),
                            );
                        },
                    );
                },
            );
        });
    let (div_r, _) = ui.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
    ui.painter().rect_filled(div_r, 0.0, ROW_LINE);
}

/// Right-first uppercase section header row inside cards that places
/// `right_widget` flush right FIRST, then truncates the left section label
/// strictly inside the remaining width so labels and badges never collide.
pub fn section_header_row(ui: &mut Ui, label: &str, right_widget: impl FnOnce(&mut Ui)) {
    let row_w = ui.available_width().max(120.0);
    ui.allocate_ui_with_layout(
        vec2(row_w, 20.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            right_widget(ui);
            let rem_w = ui.available_width().max(24.0);
            ui.allocate_ui_with_layout(
                vec2(rem_w, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_max_width(rem_w);
                    ui.add(
                        egui::Label::new(
                            RichText::new(label.to_uppercase())
                                .font(semi(12.0))
                                .color(MUTED),
                        )
                        .truncate(),
                    );
                },
            );
        },
    );
}

/// Compact pill badge (`12px` floor) that wraps cleanly inside `horizontal_wrapped`.
pub fn tag_badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32, border: Color32) {
    let galley = ui.fonts_mut(|f| f.layout_no_wrap(text.to_string(), monob(12.0), fg));
    let sz = Vec2::new(galley.size().x + 12.0, (galley.size().y + 4.0).max(20.0));
    let (rect, _) = ui.allocate_exact_size(sz, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    p.galley(
        pos2(rect.left() + 6.0, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
}

/// Primary brand orange CTA button (`#FF6A00` fill, `#0B0B0B` ink).
pub fn primary_button(ui: &mut Ui, label: &str, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).font(semi(13.0)).color(if enabled {
        INK_ON_BRAND
    } else {
        INK_DIM
    }))
    .fill(if enabled { BRAND } else { BG_SURFACE_HI })
    .stroke(Stroke::new(1.0, if enabled { BRAND } else { BORDER }))
    .corner_radius(CornerRadius::same(6))
    .min_size(vec2(0.0, 30.0));
    let resp = ui.add_enabled(enabled, btn);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Quiet neutral obsidian ghost button (`#1E1E1E`, `#2D2D2D` border).
pub fn ghost_button(ui: &mut Ui, label: &str, height: f32, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).font(semi(13.0)).color(if enabled {
        INK2
    } else {
        INK_DIM
    }))
    .fill(BG_SURFACE2)
    .stroke(Stroke::new(1.0, BORDER))
    .corner_radius(CornerRadius::same(6))
    .min_size(vec2(0.0, height));
    let resp = ui.add_enabled(enabled, btn);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Truncates `text` to at most `max_chars` characters with a single `…` ellipsis.
pub fn truncate_ellipsis(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars || max_chars <= 1 {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_neutral_surfaces_and_visuals_are_strictly_achromatic() {
        for &(name, color) in NEUTRAL_SURFACE_TOKENS {
            assert!(
                is_achromatic(color),
                "neutral surface token {name} ({color:?}) must satisfy R == G == B"
            );
        }
        assert_eq!(BG_VOID, Color32::from_rgb(9, 9, 9));
        assert_eq!(BG_CANVAS, Color32::from_rgb(13, 13, 13));
        assert_eq!(BG_RAIL, Color32::from_rgb(17, 17, 17));
        assert_eq!(BG_SURFACE, Color32::from_rgb(22, 22, 22));
        assert_eq!(BG_SURFACE2, Color32::from_rgb(30, 30, 30));
    }

    #[test]
    fn protected_diablo_semantic_colors_match_locked_design_tokens() {
        assert_eq!(D4_MAGIC, Color32::from_rgb(0x6B, 0x9A, 0xFF));
        assert_eq!(D4_RARE, Color32::from_rgb(0xF2, 0xD0, 0x6B));
        assert_eq!(D4_LEGENDARY, Color32::from_rgb(0xF5, 0x8C, 0x2B));
        assert_eq!(D4_UNIQUE, Color32::from_rgb(0xD8, 0xA8, 0x6C));
        assert_eq!(D4_MYTHIC, Color32::from_rgb(0xC0, 0x84, 0xFC));
        assert_eq!(D4_GREATER_AFFIX, Color32::from_rgb(0xFA, 0xCC, 0x15));
        assert_eq!(D4_HORADRIC, Color32::from_rgb(0x38, 0xD3, 0x99));
        assert_eq!(D4_NEXT, D4_HORADRIC);
        assert_eq!(D4_GLYPH, Color32::from_rgb(0xE1, 0x1D, 0x48));
        assert_eq!(D4_DANGER, Color32::from_rgb(0xF2, 0x6B, 0x6B));
        assert_eq!(ICON_HELLFIRE_CRIMSON, Color32::from_rgb(0xE6, 0x20, 0x38));
    }

    #[test]
    fn font_helpers_and_theme_enforce_12px_minimum_floor_and_bundled_fallbacks() {
        assert_eq!(body(8.0).size, 12.0);
        assert_eq!(semi(10.5).size, 12.0);
        assert_eq!(display(11.0).size, 12.0);
        assert_eq!(mono(9.0).size, 12.0);
        assert_eq!(monob(11.9).size, 12.0);
        assert_eq!(display(16.0).size, 16.0);

        let fonts = build_font_definitions();
        for key in ["barlow", "barlow-semi", "barlow-bold", "plex", "plex-bold"] {
            assert!(
                fonts.font_data.contains_key(key),
                "missing bundled SIL OFL fallback font '{key}'"
            );
        }

        let ctx = egui::Context::default();
        install_theme(&ctx);
        ctx.style_of(egui::Theme::Dark)
            .text_styles
            .iter()
            .for_each(|(style, font_id)| {
                assert!(
                    font_id.size >= MIN_FONT_SIZE,
                    "TextStyle::{style:?} font size {} violates 12px floor",
                    font_id.size
                );
            });
    }

    #[test]
    fn embedded_s3_icon_decodes_to_256x256_texture_and_64x64_window_icon() {
        let icon = window_icon_data();
        assert_eq!(icon.width, 64);
        assert_eq!(icon.height, 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);

        let img = decode_png_to_color_image(ICON_256_PNG).expect("S3 256px PNG must decode");
        assert_eq!(img.resolution(), [256, 256]);

        let ctx = egui::Context::default();
        let tex = load_brand_icon_texture(&ctx).expect("S3 texture upload");
        assert_eq!(tex.resolution(), [256, 256]);
    }
}
