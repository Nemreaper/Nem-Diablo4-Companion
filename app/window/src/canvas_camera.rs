//! Pure 2D pan/zoom camera transform shared by Tab 2 (`2. Skill Tree`) and
//! Tab 3 (`3. Paragon`) offline vector canvases.
//!
//! Guarantees cursor-centered scroll zoom, click-drag panning, exact round-trip
//! world <-> screen projection, and safe auto-fit that skips cleanly on empty
//! or degenerate bounds without NaN or panics (`B15`, `N18`).

use eframe::egui::{Pos2, Rect, Vec2, pos2};

/// Camera state mapping world coordinates `(wx, wy)` onto an egui screen `Rect`:
/// `screen = rect.center() + (world - center) * zoom`.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasCamera {
    pub center: (f32, f32),
    pub zoom: f32,
    pub fit_key: String,
    pub initialized: bool,
}

impl Default for CanvasCamera {
    fn default() -> Self {
        Self {
            center: (0.0, 0.0),
            zoom: 1.0,
            fit_key: String::new(),
            initialized: false,
        }
    }
}

impl CanvasCamera {
    pub fn world_to_screen(&self, rect: Rect, world: (f32, f32)) -> Pos2 {
        let c = rect.center();
        pos2(
            c.x + (world.0 - self.center.0) * self.zoom,
            c.y + (world.1 - self.center.1) * self.zoom,
        )
    }

    pub fn screen_to_world(&self, rect: Rect, screen: Pos2) -> (f32, f32) {
        let safe_zoom = if self.zoom.is_finite() && self.zoom > 1e-6 {
            self.zoom
        } else {
            1.0
        };
        let c = rect.center();
        (
            self.center.0 + (screen.x - c.x) / safe_zoom,
            self.center.1 + (screen.y - c.y) / safe_zoom,
        )
    }

    pub fn pan_by_screen_delta(&mut self, delta: Vec2) {
        if !self.zoom.is_finite() || self.zoom <= 1e-6 {
            return;
        }
        self.center.0 -= delta.x / self.zoom;
        self.center.1 -= delta.y / self.zoom;
    }

    /// Zooms by `factor` while keeping the world point under `cursor_screen` stationary.
    pub fn zoom_at_screen_pos(
        &mut self,
        rect: Rect,
        cursor_screen: Pos2,
        factor: f32,
        min_zoom: f32,
        max_zoom: f32,
    ) {
        if !factor.is_finite() || factor <= 0.0 || !self.zoom.is_finite() {
            return;
        }
        let anchor_world = self.screen_to_world(rect, cursor_screen);
        let new_zoom = (self.zoom * factor).clamp(min_zoom, max_zoom);
        if !new_zoom.is_finite() || new_zoom <= 1e-6 {
            return;
        }
        self.zoom = new_zoom;
        let c = rect.center();
        self.center = (
            anchor_world.0 - (cursor_screen.x - c.x) / self.zoom,
            anchor_world.1 - (cursor_screen.y - c.y) / self.zoom,
        );
    }

    /// Fits `world_bounds` inside `rect` with `padding` px on each side.
    /// Returns `false` and skips cleanly when `world_bounds` is `None` or degenerate (`B15`).
    pub fn fit_bounds(
        &mut self,
        rect: Rect,
        world_bounds: Option<(f32, f32, f32, f32)>,
        padding: f32,
        min_zoom: f32,
        max_zoom: f32,
    ) -> bool {
        let Some((min_x, min_y, max_x, max_y)) = world_bounds else {
            return false;
        };
        let world_w = max_x - min_x;
        let world_h = max_y - min_y;
        let avail_w = (rect.width() - padding * 2.0).max(1.0);
        let avail_h = (rect.height() - padding * 2.0).max(1.0);
        if !world_w.is_finite()
            || !world_h.is_finite()
            || world_w <= 1e-3
            || world_h <= 1e-3
            || !avail_w.is_finite()
            || !avail_h.is_finite()
        {
            return false;
        }
        let scale = (avail_w / world_w)
            .min(avail_h / world_h)
            .clamp(min_zoom, max_zoom);
        if !scale.is_finite() || scale <= 1e-6 {
            return false;
        }
        self.center = ((min_x + max_x) * 0.5, (min_y + max_y) * 0.5);
        self.zoom = scale;
        self.initialized = true;
        true
    }

    pub fn center_on(&mut self, world: (f32, f32), target_zoom: Option<f32>) {
        if world.0.is_finite() && world.1.is_finite() {
            self.center = world;
            if let Some(z) = target_zoom
                && z.is_finite()
                && z > 1e-6
            {
                self.zoom = z;
            }
            self.initialized = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_screen_projection_round_trips_and_cursor_zoom_keeps_anchor_fixed() {
        let rect = Rect::from_min_max(pos2(100.0, 50.0), pos2(900.0, 650.0));
        let mut cam = CanvasCamera {
            center: (120.0, -40.0),
            zoom: 0.5,
            fit_key: "k".into(),
            initialized: true,
        };

        let world_pt = (340.0, 210.0);
        let screen_pt = cam.world_to_screen(rect, world_pt);
        let back = cam.screen_to_world(rect, screen_pt);
        assert!((back.0 - world_pt.0).abs() < 1e-3);
        assert!((back.1 - world_pt.1).abs() < 1e-3);

        // Cursor-centered zoom must keep the world point under cursor_screen stationary.
        let cursor = pos2(680.0, 420.0);
        let before = cam.screen_to_world(rect, cursor);
        cam.zoom_at_screen_pos(rect, cursor, 1.5, 0.05, 4.0);
        let after = cam.screen_to_world(rect, cursor);
        assert!((after.0 - before.0).abs() < 1e-3);
        assert!((after.1 - before.1).abs() < 1e-3);

        // Panning by screen delta shifts world center in opposite direction divided by zoom.
        let old_center = cam.center;
        let z = cam.zoom;
        cam.pan_by_screen_delta(Vec2::new(30.0, -15.0));
        assert!((cam.center.0 - (old_center.0 - 30.0 / z)).abs() < 1e-3);
        assert!((cam.center.1 - (old_center.1 + 15.0 / z)).abs() < 1e-3);
    }

    #[test]
    fn fit_bounds_centers_valid_bounds_and_skips_empty_or_degenerate_bounds_safely() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(632.0, 432.0));
        let mut cam = CanvasCamera::default();

        // Empty bounds (`B15`) returns false without NaN or panic.
        assert!(!cam.fit_bounds(rect, None, 16.0, 0.05, 3.0));
        assert!(!cam.initialized);
        assert!(cam.zoom.is_finite());

        // Degenerate zero-size bounds returns false cleanly.
        assert!(!cam.fit_bounds(rect, Some((10.0, 10.0, 10.0, 10.0)), 16.0, 0.05, 3.0));
        assert!(!cam.initialized);

        // Valid bounds auto-fit using ((avail_w - 2*pad) / world_w).min((avail_h - 2*pad) / world_h).
        // avail_w - 32 = 600, avail_h - 32 = 400; world = 1200 x 1600 -> min(0.5, 0.25) = 0.25.
        assert!(cam.fit_bounds(rect, Some((0.0, 0.0, 1200.0, 1600.0)), 16.0, 0.05, 3.0));
        assert!(cam.initialized);
        assert!((cam.zoom - 0.25).abs() < 1e-4);
        assert!((cam.center.0 - 600.0).abs() < 1e-3);
        assert!((cam.center.1 - 800.0).abs() < 1e-3);
    }
}
