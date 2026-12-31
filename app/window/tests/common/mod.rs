#![allow(dead_code)]

use eframe::egui::{self, Event, OutputCommand, Pos2, RawInput, Rect, Shape, TextureId, Vec2};
use nem_diablo4_core::AppTab;
use nem_diablo4_window::app::CompanionApp;
use nem_diablo4_window::theme::{MIN_FONT_SIZE, is_achromatic};

/// Unclipped headless frame audit (`G1`).
///
/// Measures every painted shape's **raw unclipped** `visual_bounding_rect()` BEFORE any
/// `clip_rect` intersection so horizontal overflows inside fixed columns, headers,
/// buttons, or scroll areas are never masked by clipping.
///
/// Targeted exemptions ONLY:
/// - Pan/zoom world canvases (`Tab 2 Skill Tree` and `Tab 3 Paragon`), passed explicitly
///   via `exempt_canvas_rects`.
/// - Vertical Y-axis scroll overflow is ignored because bounds checks evaluate X-axis
///   (`min_left >= -0.5` and `max_right <= width + 0.5`), NEVER clipping X-axis overflow.
pub struct FrameAudit {
    pub min_left: f32,
    pub max_right: f32,
    pub min_left_desc: String,
    pub max_right_desc: String,
    pub min_font_size: f32,
    pub min_font_desc: String,
    /// Visible (clip-intersected) text labels and their clickable screen rects.
    pub texts: Vec<(String, Rect)>,
    /// Every painted text string (including scrolled/clipped text) for markup checks.
    pub all_text_strings: Vec<String>,
    pub icon_rects: Vec<Rect>,
    pub top_strip_chromatic_rects: usize,
    pub output_commands: Vec<OutputCommand>,
    pub overflow_details: Vec<String>,
}

impl FrameAudit {
    pub fn empty(output_commands: Vec<OutputCommand>) -> Self {
        Self {
            min_left: f32::INFINITY,
            max_right: f32::NEG_INFINITY,
            min_left_desc: String::new(),
            max_right_desc: String::new(),
            min_font_size: f32::INFINITY,
            min_font_desc: String::new(),
            texts: Vec::new(),
            all_text_strings: Vec::new(),
            icon_rects: Vec::new(),
            top_strip_chromatic_rects: 0,
            output_commands,
            overflow_details: Vec::new(),
        }
    }
}

fn is_clip_inside_exempt_canvas(clip_rect: Rect, exempt_canvas_rects: &[Rect]) -> bool {
    exempt_canvas_rects.iter().any(|canvas| {
        clip_rect.left() >= canvas.left() - 1.5
            && clip_rect.right() <= canvas.right() + 1.5
            && clip_rect.top() >= canvas.top() - 1.5
            && clip_rect.bottom() <= canvas.bottom() + 1.5
    })
}

fn record_unclipped_x_bounds(
    raw_rect: Rect,
    viewport_w: f32,
    desc: impl Fn() -> String,
    audit: &mut FrameAudit,
) {
    if !raw_rect.is_positive() {
        return;
    }
    if raw_rect.left() < audit.min_left {
        audit.min_left = raw_rect.left();
        audit.min_left_desc = desc();
    }
    if raw_rect.right() > audit.max_right {
        audit.max_right = raw_rect.right();
        audit.max_right_desc = desc();
    }
    if (raw_rect.left() < -0.5 || raw_rect.right() > viewport_w + 0.5)
        && audit.overflow_details.len() < 12
    {
        audit.overflow_details.push(desc());
    }
}

/// Inspects a painted `egui::Shape` using its **raw unclipped** bounding rect (`G1`).
pub fn inspect_shape_unclipped(
    shape: &Shape,
    clip_rect: Rect,
    viewport_w: f32,
    exempt_canvas_rects: &[Rect],
    brand_tex_id: Option<TextureId>,
    audit: &mut FrameAudit,
) {
    let canvas_exempt = is_clip_inside_exempt_canvas(clip_rect, exempt_canvas_rects);

    match shape {
        Shape::Vec(shapes) => {
            for s in shapes {
                inspect_shape_unclipped(
                    s,
                    clip_rect,
                    viewport_w,
                    exempt_canvas_rects,
                    brand_tex_id,
                    audit,
                );
            }
        }
        Shape::Text(text) => {
            let raw_text = text.galley.job.text.clone();
            let trimmed = raw_text.trim();
            if !trimmed.is_empty() {
                audit.all_text_strings.push(trimmed.to_string());
            }
            for section in &text.galley.job.sections {
                let sz = section.format.font_id.size;
                if sz < audit.min_font_size {
                    audit.min_font_size = sz;
                    audit.min_font_desc = format!("Text({raw_text:?}, size={sz})");
                }
            }
            let raw_rect = text.visual_bounding_rect();
            if !canvas_exempt && raw_rect.is_positive() {
                // Only check X bounds on shapes that are not completely empty/zero-width;
                // NEVER intersect with `clip_rect` before measuring horizontal bounds!
                record_unclipped_x_bounds(
                    raw_rect,
                    viewport_w,
                    || format!("Text({raw_text:?}, raw={raw_rect:?}, clip={clip_rect:?})"),
                    audit,
                );
            }
            let visible = raw_rect.intersect(clip_rect);
            if visible.is_positive() && !trimmed.is_empty() {
                audit.texts.push((trimmed.to_string(), visible));
            }
        }
        Shape::Rect(rect_shape) => {
            let raw_rect = rect_shape.visual_bounding_rect();
            if !canvas_exempt && raw_rect.is_positive() {
                record_unclipped_x_bounds(
                    raw_rect,
                    viewport_w,
                    || format!("Rect(raw={raw_rect:?}, clip={clip_rect:?})"),
                    audit,
                );
            }
            let visible = rect_shape.rect.intersect(clip_rect);
            if visible.is_positive() {
                if brand_tex_id.is_some_and(|tid| rect_shape.fill_texture_id() == tid) {
                    audit.icon_rects.push(visible);
                }
                if visible.top() < 6.0
                    && visible.height() <= 6.0
                    && rect_shape.fill.a() > 0
                    && !is_achromatic(rect_shape.fill)
                {
                    audit.top_strip_chromatic_rects += 1;
                }
            }
        }
        Shape::Mesh(mesh) => {
            let raw_rect = shape.visual_bounding_rect();
            if !canvas_exempt && raw_rect.is_positive() {
                record_unclipped_x_bounds(
                    raw_rect,
                    viewport_w,
                    || format!("Mesh(raw={raw_rect:?}, clip={clip_rect:?})"),
                    audit,
                );
            }
            let visible = raw_rect.intersect(clip_rect);
            if visible.is_positive() && brand_tex_id.is_some_and(|tid| mesh.texture_id == tid) {
                audit.icon_rects.push(visible);
            }
        }
        other => {
            let raw_rect = other.visual_bounding_rect();
            if !canvas_exempt && raw_rect.is_positive() {
                record_unclipped_x_bounds(
                    raw_rect,
                    viewport_w,
                    || format!("Shape(raw={raw_rect:?}, clip={clip_rect:?})"),
                    audit,
                );
            }
        }
    }
}

/// Renders one headless `egui` frame and audits every shape using raw unclipped X bounds (`G1`).
pub fn render_audited_frame(
    ctx: &egui::Context,
    app: &mut CompanionApp,
    size: Vec2,
    events: Vec<Event>,
) -> FrameAudit {
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        |ui| {
            app.render_ui(ui);
        },
    );

    let mut exempt_canvas_rects = Vec::new();
    match app.session.active_tab() {
        AppTab::SkillTree => {
            if let Some(r) = app.skill_tree_ui.last_canvas_rect {
                exempt_canvas_rects.push(r);
            }
        }
        AppTab::Paragon => {
            if let Some(r) = app.paragon_ui.last_canvas_rect {
                exempt_canvas_rects.push(r);
            }
        }
        AppTab::BuildGuide | AppTab::GearAndTrade => {}
    }

    let brand_tex_id = app.brand_icon_tex.as_ref().map(|t| t.id());
    let mut audit = FrameAudit::empty(output.platform_output.commands.clone());

    for clipped in &output.shapes {
        inspect_shape_unclipped(
            &clipped.shape,
            clipped.clip_rect,
            size.x,
            &exempt_canvas_rects,
            brand_tex_id,
            &mut audit,
        );
    }
    output.textures_delta.clear();
    audit
}

pub fn assert_unclipped_bounds_and_font(audit: &FrameAudit, size: Vec2, label: &str) {
    assert!(
        audit.min_left >= -0.5,
        "{label} at {}x{}: UNCLIPPED left overflow min_left={} ({}) | samples={:#?}",
        size.x,
        size.y,
        audit.min_left,
        audit.min_left_desc,
        audit.overflow_details
    );
    assert!(
        audit.max_right <= size.x + 0.5,
        "{label} at {}x{}: UNCLIPPED right overflow max_right={} > {} ({}) | samples={:#?}",
        size.x,
        size.y,
        audit.max_right,
        size.x,
        audit.max_right_desc,
        audit.overflow_details
    );
    assert!(
        audit.min_font_size >= MIN_FONT_SIZE,
        "{label} at {}x{}: font floor violated min_font_size={} ({})",
        size.x,
        size.y,
        audit.min_font_size,
        audit.min_font_desc
    );
    assert_eq!(
        audit.top_strip_chromatic_rects, 0,
        "{label} at {}x{}: detected banned chromatic top strip / 5-color rainbow bar",
        size.x, size.y
    );
}
