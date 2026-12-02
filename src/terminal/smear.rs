//! Native GPUI cursor smear trail (zero offscreen textures, zero idle wakeups).
//!
//! Tracks the cursor rectangle relative to the terminal grid origin so pane
//! splits/resizes never trigger false trails. While moving, draws the convex
//! hull between the eased trailing rectangle and the live cursor rectangle
//! using GPUI's built-in `PathBuilder::fill()`.

use std::time::{Duration, Instant};

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, point, px};

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn from_bounds(b: Bounds<Pixels>, origin: Point<Pixels>) -> Self {
        Self {
            x: f32::from(b.origin.x) - f32::from(origin.x),
            y: f32::from(b.origin.y) - f32::from(origin.y),
            w: f32::from(b.size.width),
            h: f32::from(b.size.height),
        }
    }

    fn center(self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    fn distance(self, other: Self) -> f32 {
        let (ax, ay) = self.center();
        let (bx, by) = other.center();
        ((ax - bx).powi(2) + (ay - by).powi(2)).sqrt()
    }

    fn lerp(self, other: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            x: mix(self.x, other.x),
            y: mix(self.y, other.y),
            w: mix(self.w, other.w),
            h: mix(self.h, other.h),
        }
    }

    fn corners_at(self, origin: Point<Pixels>) -> [(f32, f32); 4] {
        let ox = f32::from(origin.x);
        let oy = f32::from(origin.y);
        let x0 = ox + self.x;
        let y0 = oy + self.y;
        let x1 = x0 + self.w;
        let y1 = y0 + self.h;
        [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    }
}

#[derive(Clone, Copy, Debug)]
struct Trail {
    from: Rect,
    started: Instant,
}

#[derive(Default)]
pub struct CursorSmear {
    last: Option<Rect>,
    trail: Option<Trail>,
}

impl CursorSmear {
    /// Updates cursor tracking and paints the smear trail behind the live cursor.
    pub fn paint(
        &mut self,
        cursor: Bounds<Pixels>,
        color: Hsla,
        focused: bool,
        origin: Point<Pixels>,
        window: &mut Window,
    ) {
        let cfg = crate::omarchy::config();
        if !cfg.cursor_smear || cfg!(test) || !focused {
            self.last = Some(Rect::from_bounds(cursor, origin));
            self.trail = None;
            return;
        }

        let now = Instant::now();
        let duration = Duration::from_millis(cfg.cursor_smear_ms.clamp(40, 600));
        let curr = Rect::from_bounds(cursor, origin);

        if let Some(prev) = self.last
            && prev.distance(curr) >= 2.0
        {
            // Continue smoothly from the current mid-flight tail if one is active.
            let from = self
                .trail
                .map(|tr| {
                    let t = (now.saturating_duration_since(tr.started).as_secs_f32()
                        / duration.as_secs_f32())
                    .clamp(0.0, 1.0);
                    tr.from.lerp(prev, ease_out_cubic(t))
                })
                .unwrap_or(prev);
            self.trail = Some(Trail { from, started: now });
        }
        self.last = Some(curr);

        let Some(tr) = self.trail else {
            return;
        };

        let t = (now.saturating_duration_since(tr.started).as_secs_f32()
            / duration.as_secs_f32())
        .clamp(0.0, 1.0);
        if t >= 1.0 {
            self.trail = None;
            return;
        }

        let tail = tr.from.lerp(curr, ease_out_cubic(t));
        if tail.distance(curr) < 0.5 {
            self.trail = None;
            return;
        }

        let mut pts = Vec::with_capacity(8);
        pts.extend_from_slice(&tail.corners_at(origin));
        pts.extend_from_slice(&curr.corners_at(origin));
        let hull = convex_hull(&mut pts);
        if hull.len() >= 3 {
            let mut builder = PathBuilder::fill();
            builder.move_to(point(px(hull[0].0), px(hull[0].1)));
            for &(x, y) in &hull[1..] {
                builder.line_to(point(px(x), px(y)));
            }
            builder.close();
            if let Ok(path) = builder.build() {
                let alpha = (0.85 * (1.0 - t * 0.25)).clamp(0.0, 1.0);
                window.paint_path(path, color.opacity(alpha));
            }
        }

        window.request_animation_frame();
    }

    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.last = None;
        self.trail = None;
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

/// Andrew's monotone chain 2D convex hull for up to 8 corner points.
fn convex_hull(pts: &mut [(f32, f32)]) -> Vec<(f32, f32)> {
    pts.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    let cross = |o: (f32, f32), a: (f32, f32), b: (f32, f32)| -> f32 {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut lower: Vec<(f32, f32)> = Vec::with_capacity(pts.len());
    for &p in pts.iter() {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<(f32, f32)> = Vec::with_capacity(pts.len());
    for &p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convex_hull_of_two_offset_rects_has_six_vertices() {
        let a = Rect { x: 0.0, y: 0.0, w: 10.0, h: 20.0 };
        let b = Rect { x: 40.0, y: 20.0, w: 10.0, h: 20.0 };
        let mut pts = Vec::new();
        pts.extend_from_slice(&a.corners_at(Point::default()));
        pts.extend_from_slice(&b.corners_at(Point::default()));
        let hull = convex_hull(&mut pts);
        assert_eq!(hull.len(), 6);
    }

    #[test]
    fn convex_hull_of_horizontal_move_has_four_vertices() {
        let a = Rect { x: 0.0, y: 10.0, w: 10.0, h: 20.0 };
        let b = Rect { x: 50.0, y: 10.0, w: 10.0, h: 20.0 };
        let mut pts = Vec::new();
        pts.extend_from_slice(&a.corners_at(Point::default()));
        pts.extend_from_slice(&b.corners_at(Point::default()));
        let hull = convex_hull(&mut pts);
        assert_eq!(hull.len(), 4);
    }
}
