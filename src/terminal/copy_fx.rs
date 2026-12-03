//! Renux-style copy animation for GPUI: when text is copied, the copied
//! selection spans briefly lift with a soft drop shadow and a band of light
//! (glint) sweeps across them from left to right.
//!
//! Zero offscreen textures and zero idle wakeups (`request_animation_frame` is
//! only called while the 560ms animation is running).

use std::f32::consts::PI;
use std::time::{Duration, Instant};

use gpui::{
    Bounds, BoxShadow, ContentMask, Corners, Pixels, Point, Size, Window, fill, hsla,
    linear_color_stop, linear_gradient, point, px, size,
};

use crate::vt;

const COPY_DURATION: Duration = Duration::from_millis(560);
const COPY_RISE: f32 = 0.36;
const COPY_SETTLE: f32 = 0.55;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopySpan {
    pub row: u16,
    pub x0: u16,
    pub x1: u16,
}

#[derive(Default)]
pub struct CopyFx {
    spans: Vec<CopySpan>,
    started: Option<Instant>,
    scroll_anchor: (u64, u64),
}

impl CopyFx {
    /// Captures the currently selected cell spans from the terminal viewport
    /// and starts the 560ms lift + glint animation.
    pub fn start(&mut self, vt: &mut vt::Vt) {
        if !crate::omarchy::config().copy_animation || cfg!(test) {
            self.clear();
            return;
        }
        let frame = vt.frame();
        let spans = collect_selected_spans(&frame);
        if spans.is_empty() {
            self.clear();
            return;
        }
        self.spans = spans;
        self.started = Some(Instant::now());
        let sb = vt.scrollbar();
        self.scroll_anchor = (sb.offset, sb.total);
    }

    pub fn clear(&mut self) {
        self.spans.clear();
        self.started = None;
        self.scroll_anchor = (0, 0);
    }

    /// Paints the active copy lift + glint effect over the terminal pane.
    pub fn paint(
        &mut self,
        origin: Point<Pixels>,
        cell: Size<Pixels>,
        scroll_anchor: (u64, u64),
        window: &mut Window,
    ) {
        let Some(started) = self.started else {
            return;
        };
        if self.spans.is_empty() || self.scroll_anchor != scroll_anchor {
            self.clear();
            return;
        }

        let t = (started.elapsed().as_secs_f32() / COPY_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        if t >= 1.0 {
            self.clear();
            return;
        }

        let lift = lift_curve(t);
        let cw = f32::from(cell.width);
        let ch = f32::from(cell.height);
        let ox = f32::from(origin.x);
        let oy = f32::from(origin.y);

        // Overall bounding box of the copied spans (for glint sweep).
        let (mut min_x, mut max_x, mut min_y, mut max_y) =
            (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY);
        for s in &self.spans {
            let x0 = ox + s.x0 as f32 * cw;
            let x1 = ox + s.x1 as f32 * cw;
            let y0 = oy + s.row as f32 * ch;
            min_x = min_x.min(x0);
            max_x = max_x.max(x1);
            min_y = min_y.min(y0);
            max_y = max_y.max(y0 + ch);
        }
        let total_w = max_x - min_x;
        let total_h = max_y - min_y;
        if total_w <= 0.0 || total_h <= 0.0 {
            self.clear();
            return;
        }

        // Glint position sweeping across the selection from t = 0.12 to t = 0.82.
        let g = ((t - 0.12) / 0.70).clamp(0.0, 1.0);
        let along = if g < 0.5 {
            2.0 * g * g
        } else {
            1.0 - (-2.0 * g + 2.0).powi(2) * 0.5
        };
        let band = (cw * 5.0).max(total_w * 0.20);
        let half_band = band * 0.5;
        let bx = min_x - band + (total_w + 2.0 * band) * along;

        let dy = -1.8 * lift;
        let pad = (1.2 * lift).min(2.0);
        let radii = Corners::all(px(3.0));
        let shadow = [BoxShadow::new(px(0.0), px(3.0 * lift), hsla(0.0, 0.0, 0.0, 0.32 * lift))
            .blur_radius(px(12.0 * lift))];

        let clear = hsla(0.0, 0.0, 1.0, 0.0);
        let peak = hsla(0.0, 0.0, 1.0, 0.34);
        let left_grad = linear_gradient(90.0, linear_color_stop(clear, 0.0), linear_color_stop(peak, 1.0));
        let right_grad = linear_gradient(90.0, linear_color_stop(peak, 0.0), linear_color_stop(clear, 1.0));
        let tint = hsla(0.0, 0.0, 1.0, 0.10 * lift);
        let rim = hsla(0.0, 0.0, 1.0, 0.22 * lift);

        for s in &self.spans {
            let x0 = ox + s.x0 as f32 * cw - pad;
            let x1 = ox + s.x1 as f32 * cw + pad;
            let y0 = oy + s.row as f32 * ch + dy - pad * 0.5;
            let h = ch + pad;
            let b = Bounds::new(point(px(x0), px(y0)), size(px(x1 - x0), px(h)));

            if lift > 0.01 {
                window.paint_drop_shadows(b, radii, &shadow);
                window.paint_quad(fill(b, tint).corner_radii(radii));
                // Subtle top highlight rim to emphasize the lift.
                let top_rim = Bounds::new(b.origin, size(b.size.width, px(1.0)));
                window.paint_quad(fill(top_rim, rim));
            }

            if g > 0.0 && g < 1.0 {
                window.with_content_mask(Some(ContentMask { bounds: b }), |window| {
                    let left_half = Bounds::new(
                        point(px(bx - half_band), px(y0)),
                        size(px(half_band), px(h)),
                    );
                    let right_half = Bounds::new(
                        point(px(bx), px(y0)),
                        size(px(half_band), px(h)),
                    );
                    window.paint_quad(fill(left_half, left_grad));
                    window.paint_quad(fill(right_half, right_grad));
                });
            }
        }

        window.request_animation_frame();
    }
}

fn ease_in_out(x: f32) -> f32 {
    0.5 - 0.5 * (PI * x.clamp(0.0, 1.0)).cos()
}

fn lift_curve(t: f32) -> f32 {
    if t < COPY_RISE {
        ease_in_out(t / COPY_RISE)
    } else if t < COPY_SETTLE {
        1.0
    } else {
        1.0 - ease_in_out((t - COPY_SETTLE) / (1.0 - COPY_SETTLE))
    }
}

fn collect_selected_spans(frame: &vt::Frame) -> Vec<CopySpan> {
    let mut out = Vec::new();
    for (row_idx, row) in frame.rows.iter().enumerate() {
        let mut x = 0usize;
        while x < row.len() {
            if row[x].selection_bg.is_none() {
                x += 1;
                continue;
            }
            let start = x;
            while x < row.len() && row[x].selection_bg.is_some() {
                x += 1;
            }
            out.push(CopySpan {
                row: row_idx as u16,
                x0: start as u16,
                x1: x as u16,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lift_curve_rises_holds_and_settles() {
        assert!(lift_curve(0.0).abs() < 1e-5);
        assert!((lift_curve(0.45) - 1.0).abs() < 1e-5);
        assert!(lift_curve(1.0).abs() < 1e-5);
        assert!(lift_curve(0.18) > 0.4 && lift_curve(0.18) < 0.6);
    }
}
