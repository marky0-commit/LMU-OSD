#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RectF {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl RectF {
    pub const fn from_min_max(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self { x0, y0, x1, y1 }
    }
    pub const fn from_min_size(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x0: x, y0: y, x1: x + w, y1: y + h }
    }
    pub const fn width(&self) -> f32 { self.x1 - self.x0 }
    pub const fn height(&self) -> f32 { self.y1 - self.y0 }
    pub const fn center_x(&self) -> f32 { (self.x0 + self.x1) * 0.5 }
    pub const fn center_y(&self) -> f32 { (self.y0 + self.y1) * 0.5 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

pub const GREEN: Rgba = Rgba(46, 204, 113, 255);
pub const RED: Rgba = Rgba(231, 76, 60, 255);
pub const YELLOW: Rgba = Rgba(241, 196, 15, 255);
pub const WHITE: Rgba = Rgba(255, 255, 255, 255);
pub const TRACK_C: Rgba = Rgba(44, 44, 48, 255);
pub const DIM_C: Rgba = Rgba(120, 120, 125, 255);
pub const SUB_C: Rgba = Rgba(150, 150, 155, 255);
pub const PILL_C: Rgba = Rgba(18, 18, 20, 242);

pub const BAR_CAP_H: f32 = 4.0;

/// Catmull-Rom subdivisions for a trace segment: none below 1px horizontal spacing (steady trace),
/// 2 up to 2px, 4 while the session-start trace still spans wide gaps.
pub fn trace_steps(dx: f32) -> u32 {
    if dx > 2.0 {
        4
    } else if dx > 1.0 {
        2
    } else {
        0
    }
}

/// Time-based trace x. `span` = elapsed width of the visible range, so the oldest
/// visible sample maps exactly to the plot left edge (no unused canvas space).
pub fn trace_x(t_latest: f32, t: f32, span: f32, plot: RectF) -> f32 {
    let ago = (t_latest - t).max(0.0);
    (plot.x1 - ago / span * plot.width()).clamp(plot.x0, plot.x1)
}

/// Bar top and height: numbers shown = old layout (number row above); hidden = full trace-canvas height.
pub fn bar_layout(rect: RectF, trace: RectF, show_pct: bool) -> (f32, f32) {
    if show_pct {
        let top = rect.y0 + rect.height() * 0.18;
        (top, trace.y1 - top)
    } else {
        (trace.y0, trace.y1 - trace.y0)
    }
}

/// Three stacked segments (top cap, main body, bottom cap) with show-through gaps between them.
/// Edges snap to physical pixels so the gap is exactly 1 physical row at any DPI; cap 4px logical
/// (= 5 physical at 125%) leaves 2-3px of fill inside the 1px segment border.
pub fn bar_parts(bar_top: f32, bar_h: f32, ppp: f32) -> [(f32, f32); 3] {
    let top_px = (bar_top * ppp).round();
    let bot_px = ((bar_top + bar_h) * ppp).round();
    let cap_px = (BAR_CAP_H * ppp).round().max(1.0);
    let gap_px = 1.0;
    let body_px = (bot_px - top_px - 2.0 * (cap_px + gap_px)).max(0.0);
    let inv = 1.0 / ppp;
    [
        (top_px * inv, cap_px * inv),
        ((top_px + cap_px + gap_px) * inv, body_px * inv),
        ((bot_px - cap_px) * inv, cap_px * inv),
    ]
}

/// Cap indicators: top lights when pedal is full (rounded 100% = raw >= 99.5%),
/// bottom lights when pedal is used (rounded >= 1% = raw >= 0.5%).
pub fn bar_caps(v: f32) -> (bool, bool) {
    (v >= 0.995, v >= 0.005)
}

/// Displayed speed integer + unit label (`km/h` or `mph`).
pub fn display_speed(kph: f32, mph: bool) -> (i32, &'static str) {
    if mph {
        ((kph * 0.621_371).round() as i32, "mph")
    } else {
        (kph.round() as i32, "km/h")
    }
}

/// Gear color: yellow while pit speed limiter is active; else R red, N white,
/// forward gears white normally / red in the warning zone.
pub fn gear_color(connected: bool, gear: i32, warning: bool, limiter: bool) -> Rgba {
    if !connected {
        DIM_C
    } else if limiter {
        YELLOW
    } else if gear == -1 || (gear >= 1 && warning) {
        RED
    } else {
        WHITE
    }
}

/// Speed + unit label colors: both yellow while pit speed limiter is active.
pub fn speed_colors(connected: bool, limiter: bool) -> (Rgba, Rgba) {
    if connected && limiter {
        (YELLOW, YELLOW)
    } else {
        (if connected { WHITE } else { DIM_C }, SUB_C)
    }
}

/// Four 1-physical-px strips outlining `r`, edges snapped outward to the device pixel grid:
/// covers fractional fill edges and stays crisp at 100/125/150% DPI.
pub fn border_rects(r: RectF, ppp: f32) -> [RectF; 4] {
    let floor = |v: f32| (v * ppp).floor() / ppp;
    let ceil = |v: f32| (v * ppp).ceil() / ppp;
    let (x0, y0, x1, y1) = (floor(r.x0), floor(r.y0), ceil(r.x1), ceil(r.y1));
    let t = 1.0 / ppp;
    let (w, h) = ((x1 - x0).max(t), (y1 - y0).max(t));
    [
        RectF::from_min_size(x0, y0, w, t),
        RectF::from_min_size(x0, y1 - t, w, t),
        RectF::from_min_size(x0, y0, t, h),
        RectF::from_min_size(x1 - t, y0, t, h),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::Sample;

    #[test]
    fn trace_x_fills_plot_edges() {
        let plot = RectF::from_min_max(0.0, 0.0, 100.0, 10.0);
        assert_eq!(trace_x(10.0, 5.0, 5.0, plot), plot.x0);
        assert_eq!(trace_x(10.0, 10.0, 5.0, plot), plot.x1);
    }

    #[test]
    fn visible_range_starts_at_left_edge() {
        let history: Vec<Sample> = (0..300)
            .map(|i| Sample { t: i as f32 / 60.0, ..Default::default() })
            .collect();
        let t_latest = history.last().unwrap().t;
        let window = 5.0f32;
        let first = history
            .partition_point(|s| t_latest - s.t > window)
            .min(history.len() - 2);
        let span = (t_latest - history[first].t).clamp(0.5, window);
        let plot = RectF::from_min_max(0.0, 0.0, 100.0, 10.0);
        assert_eq!(trace_x(t_latest, history[first].t, span, plot), plot.x0);
        assert_eq!(trace_x(t_latest, t_latest, span, plot), plot.x1);
    }

    #[test]
    fn bar_layout_full_canvas_when_pct_hidden() {
        let rect = RectF::from_min_max(0.0, 0.0, 430.0, 100.0);
        let trace = RectF::from_min_max(6.0, 6.0, 6.0 + 430.0 * 0.495, 94.0);
        let (top, h) = bar_layout(rect, trace, false);
        assert_eq!(top, trace.y0);
        assert!((top + h - trace.y1).abs() < 1e-4);
        assert!((h - trace.height()).abs() < 1e-4);
        let (top, h) = bar_layout(rect, trace, true);
        assert_eq!(top, rect.y0 + rect.height() * 0.18);
        assert!((top + h - trace.y1).abs() < 1e-4);
    }

    #[test]
    fn bar_parts_three_segments_with_1px_gaps() {
        let parts = bar_parts(10.0, 73.0, 1.0);
        assert_eq!(parts[0], (10.0, 4.0));
        assert_eq!(parts[1], (15.0, 63.0));
        assert_eq!(parts[2], (79.0, 4.0));
        assert!((parts[1].0 - (parts[0].0 + parts[0].1) - 1.0).abs() < 1e-4);
        assert!((parts[2].0 - (parts[1].0 + parts[1].1) - 1.0).abs() < 1e-4);
        assert!((parts[2].0 + parts[2].1 - 83.0).abs() < 1e-4);
    }

    #[test]
    fn bar_parts_snap_to_physical_pixels_at_any_dpi() {
        for ppp in [1.0_f32, 1.25, 1.5, 2.0] {
            let parts = bar_parts(6.0, 88.0, ppp);
            let top_px = (parts[0].0 * ppp).round();
            let top_cap_px = (parts[0].1 * ppp).round();
            let body_px = (parts[1].0 * ppp).round();
            let body_h_px = (parts[1].1 * ppp).round();
            let bot_px = (parts[2].0 * ppp).round();
            let bot_cap_px = (parts[2].1 * ppp).round();
            for v in [parts[0].0, parts[0].1, parts[1].0, parts[1].1, parts[2].0, parts[2].1] {
                assert!((v * ppp - (v * ppp).round()).abs() < 1e-4, "edge {v} not pixel-snapped at {ppp}");
            }
            assert_eq!(body_px - (top_px + top_cap_px), 1.0, "top gap at {ppp}");
            assert_eq!(bot_px - (body_px + body_h_px), 1.0, "bottom gap at {ppp}");
            assert_eq!(top_cap_px, (4.0 * ppp).round(), "cap at {ppp}");
            assert_eq!(bot_cap_px, top_cap_px, "bottom cap at {ppp}");
        }
    }

    #[test]
    fn border_strips_are_one_physical_pixel_snapped() {
        let r = RectF::from_min_max(6.0, 6.0, 174.0, 94.0);
        let ppp = 1.25;
        let strips = border_rects(r, ppp);
        for s in strips {
            let th = s.width().min(s.height());
            assert!((th * ppp - 1.0).abs() < 1e-4, "strip thickness not 1 physical px");
            for v in [s.x0, s.y0, s.x1, s.y1] {
                assert!((v * ppp - (v * ppp).round()).abs() < 1e-4, "edge {v} not pixel-snapped");
            }
        }
        assert!(strips[0].y0 <= r.y0 + 1e-4);
        assert!(strips[1].y1 >= r.y1 - 1e-4);
        assert!(strips[2].x0 <= r.x0 + 1e-4);
        assert!(strips[3].x1 >= r.x1 - 1e-4);
    }

    #[test]
    fn bar_caps_match_reference_states() {
        assert_eq!(bar_caps(0.0), (false, false));
        assert_eq!(bar_caps(0.004), (false, false));
        assert_eq!(bar_caps(0.005), (false, true));
        assert_eq!(bar_caps(0.01), (false, true));
        assert_eq!(bar_caps(0.5), (false, true));
        assert_eq!(bar_caps(0.994), (false, true));
        assert_eq!(bar_caps(0.995), (true, true));
        assert_eq!(bar_caps(1.0), (true, true));
    }

    #[test]
    fn trace_subdivision_follows_horizontal_spacing() {
        assert_eq!(trace_steps(0.5), 0);
        assert_eq!(trace_steps(1.0), 0);
        assert_eq!(trace_steps(1.5), 2);
        assert_eq!(trace_steps(2.0), 2);
        assert_eq!(trace_steps(2.5), 4);
    }

    #[test]
    fn speed_conversion_kph_and_mph() {
        assert_eq!(display_speed(0.0, false), (0, "km/h"));
        assert_eq!(display_speed(0.0, true), (0, "mph"));
        assert_eq!(display_speed(100.0, false), (100, "km/h"));
        assert_eq!(display_speed(100.0, true), (62, "mph"));
        assert_eq!(display_speed(300.0, true), (186, "mph"));
    }

    #[test]
    fn gear_colors_follow_shift_warning() {
        assert_eq!(gear_color(true, 3, false, false), WHITE);
        assert_eq!(gear_color(true, 3, true, false), RED);
        assert_eq!(gear_color(true, 5, false, false), WHITE);
        assert_eq!(gear_color(true, -1, false, false), RED);
        assert_eq!(gear_color(true, -1, true, false), RED);
        assert_eq!(gear_color(true, 0, false, false), WHITE);
        assert_eq!(gear_color(true, 0, true, false), WHITE);
        assert_eq!(gear_color(false, 3, false, false), DIM_C);
        assert_eq!(gear_color(false, -1, true, false), DIM_C);
    }

    #[test]
    fn speed_limiter_turns_gear_speed_unit_yellow() {
        assert_eq!(gear_color(true, 1, false, true), YELLOW);
        assert_eq!(gear_color(true, 0, false, true), YELLOW);
        assert_eq!(gear_color(false, 1, false, true), DIM_C);
        assert_eq!(speed_colors(true, true), (YELLOW, YELLOW));
        assert_eq!(speed_colors(true, false), (WHITE, SUB_C));
        assert_eq!(speed_colors(false, true), (DIM_C, SUB_C));
    }
}
