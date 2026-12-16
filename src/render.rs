use windows::{
    core::w,
    Foundation::Numerics::Matrix3x2,
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct2D::{
                Common::{D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U},
                D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
                D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
                D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_IMMEDIATELY, D2D1_RENDER_TARGET_PROPERTIES,
                D2D1_RENDER_TARGET_TYPE_DEFAULT,
            },
            DirectWrite::{
                DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
                DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_WORD_WRAPPING_NO_WRAP,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
        Foundation::D2DERR_RECREATE_TARGET,
    },
};

use lmu_osd::Config;

use crate::{
    bmp::{rgba_to_premul_bgra, RgbaImage},
    layout::{
        bar_caps, bar_layout, bar_parts, border_rects, gear_color, trace_steps, trace_x, RectF, Rgba,
        DIM_C, GREEN, PILL_C, RED, SUB_C, TRACK_C, WHITE, YELLOW,
    },
    telemetry::{effective_max_rpm, shift_fill, Sample},
};

const IDENTITY: Matrix3x2 = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 };

fn d2d_color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.0 as f32 / 255.0,
        g: c.1 as f32 / 255.0,
        b: c.2 as f32 / 255.0,
        a: c.3 as f32 / 255.0,
    }
}

fn d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x0, top: r.y0, right: r.x1, bottom: r.y1 }
}

fn rot_matrix(cx: f32, cy: f32, rad: f32) -> Matrix3x2 {
    let (sin, cos) = rad.sin_cos();
    Matrix3x2 {
        M11: cos,
        M12: sin,
        M21: -sin,
        M22: cos,
        M31: cx - cx * cos + cy * sin,
        M32: cy - cx * sin - cy * cos,
    }
}

pub struct Renderer {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    wheel_bmp: Option<ID2D1Bitmap>,
    bg_bmp: Option<ID2D1Bitmap>,
    wheel_img: RgbaImage,
    bg_img: Option<RgbaImage>,
    fmt_cache: Vec<(u32, IDWriteTextFormat)>,
    thr_pts: Vec<D2D_POINT_2F>,
    brk_pts: Vec<D2D_POINT_2F>,
    abs_pts: Vec<D2D_POINT_2F>,
    pix_w: u32,
    pix_h: u32,
    dpi: f32,
}

impl Renderer {
    pub fn new(wheel_img: RgbaImage, bg_img: Option<RgbaImage>) -> windows::core::Result<Self> {
        let d2d: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        Ok(Self {
            d2d,
            dwrite,
            rt: None,
            brush: None,
            wheel_bmp: None,
            bg_bmp: None,
            wheel_img,
            bg_img,
            fmt_cache: Vec::new(),
            thr_pts: Vec::with_capacity(512),
            brk_pts: Vec::with_capacity(512),
            abs_pts: Vec::with_capacity(128),
            pix_w: 0,
            pix_h: 0,
            dpi: 96.0,
        })
    }

    pub fn set_wheel(&mut self, img: RgbaImage) {
        self.wheel_img = img;
        self.wheel_bmp = None;
    }

    pub fn set_bg(&mut self, img: Option<RgbaImage>) {
        self.bg_img = img;
        self.bg_bmp = None;
    }

    pub fn resize(&mut self, pix_w: u32, pix_h: u32, dpi: f32) {
        self.pix_w = pix_w.max(1);
        self.pix_h = pix_h.max(1);
        self.dpi = dpi.max(96.0);
        if let Some(rt) = &self.rt {
            unsafe {
                rt.SetDpi(self.dpi, self.dpi);
                if rt.Resize(&D2D_SIZE_U { width: self.pix_w, height: self.pix_h }).is_err() {
                    self.drop_device_resources();
                }
            }
        }
    }

    fn drop_device_resources(&mut self) {
        self.bg_bmp = None;
        self.wheel_bmp = None;
        self.brush = None;
        self.rt = None;
    }

    fn ensure_target(&mut self, hwnd: HWND) -> windows::core::Result<()> {
        if self.rt.is_none() {
            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                ..Default::default()
            };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U { width: self.pix_w.max(1), height: self.pix_h.max(1) },
                presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
            };
            let rt = unsafe { self.d2d.CreateHwndRenderTarget(&rt_props, &hwnd_props)? };
            let brush = unsafe { rt.CreateSolidColorBrush(&d2d_color(WHITE), None)? };
            self.rt = Some(rt);
            self.brush = Some(brush);
        }
        let rt = self.rt.as_ref().unwrap();
        if self.wheel_bmp.is_none() {
            self.wheel_bmp = upload_bitmap(rt, &self.wheel_img).ok();
        }
        if self.bg_bmp.is_none() {
            if let Some(bg) = &self.bg_img {
                self.bg_bmp = upload_bitmap(rt, bg).ok();
            }
        }
        Ok(())
    }

    fn text_format(&mut self, size: f32) -> Option<IDWriteTextFormat> {
        let key = (size * 10.0).round() as u32;
        if let Some((_, fmt)) = self.fmt_cache.iter().find(|(k, _)| *k == key) {
            return Some(fmt.clone());
        }
        let fmt = unsafe {
            self.dwrite
                .CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size.max(6.0),
                    w!("en-US"),
                )
                .ok()?
        };
        unsafe {
            let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        }
        self.fmt_cache.push((key, fmt.clone()));
        Some(fmt)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        hwnd: HWND,
        cfg: &Config,
        history: &[Sample],
        latest: Option<Sample>,
        connected: bool,
        learned_peak: f32,
    ) {
        if self.ensure_target(hwnd).is_err() {
            return;
        }
        let ppp = self.dpi / 96.0;
        let w = self.pix_w as f32 / ppp;
        let h = self.pix_h as f32 / ppp;
        let rect = RectF::from_min_max(0.0, 0.0, w, h);

        // Pre-fetch text formats so we don't borrow `self` mutably while holding `rt`/`brush`.
        let fmt_wait = self.text_format(h * 0.11);
        let fmt_pct = if cfg.show_pct { self.text_format(h * 0.09) } else { None };
        let fmt_gear = self.text_format(h * 0.40);
        let fmt_speed = self.text_format(h * 0.21);
        let fmt_unit = self.text_format(h * 0.09);

        let rt = self.rt.as_ref().unwrap().clone();
        let brush = self.brush.as_ref().unwrap().clone();
        let cur = latest.unwrap_or_default();

        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&IDENTITY);
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);

            // 1. Outer pill: custom bg.bmp + dim scrim, else solid dark pill
            if let Some(bg) = &self.bg_bmp {
                rt.DrawBitmap(bg, Some(&d2d_rect(rect)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                if cfg.bg_dim > 0 {
                    let dim_a = (cfg.bg_dim as f32 / 100.0 * 255.0) as u8;
                    brush.SetColor(&d2d_color(Rgba(0, 0, 0, dim_a)));
                    rt.FillRectangle(&d2d_rect(rect), &brush);
                }
            } else {
                rt.Clear(Some(&d2d_color(Rgba(PILL_C.0, PILL_C.1, PILL_C.2, 255))));
            }

            // 2. Trace canvas + gridlines
            let cy = rect.center_y();
            let border_c = Rgba(0, 0, 0, 128);
            let trace = RectF::from_min_max(6.0, 6.0, 6.0 + w * 0.495, h - 6.0);
            let track_c = if self.bg_bmp.is_some() { Rgba(44, 44, 48, 128) } else { TRACK_C };
            brush.SetColor(&d2d_color(track_c));
            rt.FillRectangle(&d2d_rect(trace), &brush);

            brush.SetColor(&d2d_color(Rgba(255, 255, 255, 22)));
            for f in [0.25f32, 0.5, 0.75] {
                let y = trace.y1 - f * trace.height();
                rt.DrawLine(
                    D2D_POINT_2F { x: trace.x0, y },
                    D2D_POINT_2F { x: trace.x1, y },
                    &brush,
                    1.0,
                    None,
                );
            }

            // 3. Scrolling smoothed throttle/brake trace + batched ABS yellow polylines
            if history.len() >= 2 {
                let t_latest = history.last().unwrap().t;
                let window = 5.0f32;
                let first = history
                    .partition_point(|s| t_latest - s.t > window)
                    .min(history.len() - 2);
                let span = (t_latest - history[first].t).clamp(0.5, window);
                let plot = RectF::from_min_max(trace.x0, trace.y0 + 1.5, trace.x1, trace.y1 - 1.5);
                let last_smooth = history.len() - 1;
                let smooth = |i: usize, f: fn(&Sample) -> f32| {
                    if i == 0 || i == last_smooth {
                        return f(&history[i]);
                    }
                    let a = f(&history[i.saturating_sub(2)]);
                    let e = f(&history[(i + 2).min(last_smooth)]);
                    (a + 4.0 * f(&history[i - 1]) + 6.0 * f(&history[i]) + 4.0 * f(&history[i + 1]) + e) / 16.0
                };
                let pt = |i: usize, brake: bool| {
                    let v = if brake { smooth(i, |s| s.brake) } else { smooth(i, |s| s.throttle) };
                    D2D_POINT_2F {
                        x: trace_x(t_latest, history[i].t, span, plot),
                        y: (plot.y1 - v.clamp(0.0, 1.0) * plot.height()).clamp(plot.y0, plot.y1),
                    }
                };
                let steps_for = |i: usize| {
                    trace_steps(
                        (trace_x(t_latest, history[i].t, span, plot)
                            - trace_x(t_latest, history[i - 1].t, span, plot))
                        .abs(),
                    )
                };
                let subdiv = |a: usize, b: usize, brake: bool, steps: u32, out: &mut Vec<D2D_POINT_2F>| {
                    if steps == 0 {
                        out.push(pt(b, brake));
                        return;
                    }
                    let p0 = pt(a.saturating_sub(1), brake);
                    let p1 = pt(a, brake);
                    let p2 = pt(b, brake);
                    let p3 = pt((b + 1).min(last_smooth), brake);
                    for step in 1..=steps {
                        let t = step as f32 / steps as f32;
                        let t2 = t * t;
                        let t3 = t2 * t;
                        let qx = 0.5 * (2.0 * p1.x + (p2.x - p0.x) * t + (p0.x * 2.0 - p1.x * 5.0 + p2.x * 4.0 - p3.x) * t2 + (p3.x + p1.x * 3.0 - p0.x - p2.x * 3.0) * t3);
                        let qy = 0.5 * (2.0 * p1.y + (p2.y - p0.y) * t + (p0.y * 2.0 - p1.y * 5.0 + p2.y * 4.0 - p3.y) * t2 + (p3.y + p1.y * 3.0 - p0.y - p2.y * 3.0) * t3);
                        out.push(D2D_POINT_2F { x: qx.clamp(plot.x0, plot.x1), y: qy.clamp(plot.y0, plot.y1) });
                    }
                };

                self.thr_pts.clear();
                self.brk_pts.clear();
                self.thr_pts.push(pt(first, false));
                self.brk_pts.push(pt(first, true));
                for i in (first + 1)..history.len() {
                    let steps = steps_for(i);
                    subdiv(i - 1, i, false, steps, &mut self.thr_pts);
                    subdiv(i - 1, i, true, steps, &mut self.brk_pts);
                }

                rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                draw_polyline(&self.d2d, &rt, &brush, &self.thr_pts, GREEN, 2.5);
                draw_polyline(&self.d2d, &rt, &brush, &self.brk_pts, RED, 2.5);

                // Batch contiguous ABS-active segments into single polylines.
                let mut i = first + 1;
                while i < history.len() {
                    if history[i].abs_active {
                        self.abs_pts.clear();
                        self.abs_pts.push(pt(i - 1, true));
                        while i < history.len() && history[i].abs_active {
                            let steps = steps_for(i);
                            subdiv(i - 1, i, true, steps, &mut self.abs_pts);
                            i += 1;
                        }
                        draw_polyline(&self.d2d, &rt, &brush, &self.abs_pts, YELLOW, 2.5);
                    } else {
                        i += 1;
                    }
                }
                rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            } else if !connected {
                if let Some(fmt) = &fmt_wait {
                    draw_text(&rt, &brush, fmt, "WAITING FOR LMU", trace.center_x(), trace.center_y(), h * 0.11, SUB_C, cfg.outline);
                }
            }

            if cfg.borders {
                draw_border(&rt, &brush, trace, ppp, border_c);
            }

            // 4. Vertical bars: brake, throttle (3-segment pixel-snapped + optional % + borders)
            let bar_w = h * 0.18;
            let gap = h * 0.05;
            let total = 2.0 * bar_w + gap;
            let bx0 = trace.x1 + 6.0;
            let (bar_top, bar_h) = bar_layout(rect, trace, cfg.show_pct);
            let bars = [
                (cur.brake, if cur.abs_active { YELLOW } else { RED }),
                (cur.throttle, GREEN),
            ];
            let parts = bar_parts(bar_top, bar_h, ppp);
            for (i, (v, color)) in bars.iter().enumerate() {
                let x = bx0 + i as f32 * (bar_w + gap);
                if cfg.show_pct {
                    if let Some(fmt) = &fmt_pct {
                        let s = format!("{}", (v * 100.0).round() as i32);
                        let c = if connected { WHITE } else { DIM_C };
                        draw_text(&rt, &brush, fmt, &s, x + bar_w * 0.5, bar_top - h * 0.09, h * 0.09, c, cfg.outline);
                    }
                }
                let fill_seg = |(y, sh): (f32, f32), c: Rgba| {
                    brush.SetColor(&d2d_color(c));
                    rt.FillRectangle(&d2d_rect(RectF::from_min_size(x, y, bar_w, sh)), &brush);
                };
                let (top_lit, bottom_lit) = bar_caps(*v);
                fill_seg(parts[0], if top_lit { *color } else { track_c });
                let (by, bh) = parts[1];
                fill_seg(parts[1], track_c);
                let fill_h = *v * bh;
                if fill_h > 0.5 {
                    fill_seg((by + bh - fill_h, fill_h), *color);
                }
                fill_seg(parts[2], if bottom_lit { *color } else { track_c });
                if cfg.borders {
                    for (y, sh) in parts {
                        draw_border(&rt, &brush, RectF::from_min_size(x, y, bar_w, sh), ppp, border_c);
                    }
                }
            }

            // 5. Gear + RPM shift bar + Speed
            let top_c = if connected { WHITE } else { DIM_C };
            let gear_buf: [u8; 4];
            let gear_s: &str = if !connected {
                "-"
            } else {
                match cur.gear {
                    -1 => "R",
                    0 => "N",
                    1 => "1",
                    2 => "2",
                    3 => "3",
                    4 => "4",
                    5 => "5",
                    6 => "6",
                    7 => "7",
                    8 => "8",
                    g => {
                        let n = g.clamp(0, 99) as u8;
                        gear_buf = [b'0' + (n / 10), b'0' + (n % 10), 0, 0];
                        std::str::from_utf8(&gear_buf[..2]).unwrap_or("?")
                    }
                }
            };
            let max_rpm = effective_max_rpm(cur.max_rpm, learned_peak);
            let shift = shift_fill(connected, cur.gear, cur.rpm, max_rpm);
            let gear_c = gear_color(connected, cur.gear, shift.is_some());
            let gear_x = bx0 + total + w * 0.050;
            if let Some(fmt) = &fmt_gear {
                draw_text(&rt, &brush, fmt, gear_s, gear_x, cy, h * 0.40, gear_c, cfg.outline);
            }
            if let Some(fill) = shift {
                let bw = w * 0.06;
                let bh = (h * 0.035).max(2.0);
                let bx = gear_x - bw * 0.5;
                let by = cy - h * 0.285;
                brush.SetColor(&d2d_color(track_c));
                rt.FillRectangle(&d2d_rect(RectF::from_min_size(bx, by, bw, bh)), &brush);
                brush.SetColor(&d2d_color(RED));
                rt.FillRectangle(&d2d_rect(RectF::from_min_size(bx, by, bw * fill, bh)), &brush);
            }
            let sx = gear_x + w * 0.068;
            if let Some(fmt) = &fmt_speed {
                let sp = format!("{}", cur.speed_kph.round() as i32);
                draw_text(&rt, &brush, fmt, &sp, sx, cy - h * 0.06, h * 0.21, top_c, cfg.outline);
            }
            if let Some(fmt) = &fmt_unit {
                draw_text(&rt, &brush, fmt, "km/h", sx, cy + h * 0.12, h * 0.09, SUB_C, cfg.outline);
            }

            // 6. Steering wheel image (hardware rotated)
            if let Some(wheel) = &self.wheel_bmp {
                let wc_x = w - h * 0.5;
                let wr = h * 0.5 - 6.0;
                let dst = D2D_RECT_F { left: wc_x - wr, top: cy - wr, right: wc_x + wr, bottom: cy + wr };
                rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                rt.SetTransform(&rot_matrix(wc_x, cy, cur.steering * 2.2));
                rt.DrawBitmap(wheel, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                rt.SetTransform(&IDENTITY);
            }

            if let Err(e) = rt.EndDraw(None, None) {
                if e.code() == D2DERR_RECREATE_TARGET {
                    self.drop_device_resources();
                }
            }
        }
    }
}

fn upload_bitmap(rt: &ID2D1HwndRenderTarget, img: &RgbaImage) -> windows::core::Result<ID2D1Bitmap> {
    let premul = rgba_to_premul_bgra(&img.pixels);
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    unsafe {
        rt.CreateBitmap(
            D2D_SIZE_U { width: img.w, height: img.h },
            Some(premul.as_ptr().cast()),
            img.w * 4,
            &props,
        )
    }
}

unsafe fn draw_polyline(
    d2d: &ID2D1Factory,
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    pts: &[D2D_POINT_2F],
    color: Rgba,
    width: f32,
) {
    if pts.len() < 2 {
        return;
    }
    let Ok(geom) = d2d.CreatePathGeometry() else { return };
    let Ok(sink) = geom.Open() else { return };
    sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_HOLLOW);
    sink.AddLines(&pts[1..]);
    sink.EndFigure(D2D1_FIGURE_END_OPEN);
    if sink.Close().is_ok() {
        brush.SetColor(&d2d_color(color));
        rt.DrawGeometry(&geom, brush, width, None);
    }
}

unsafe fn draw_border(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    r: RectF,
    ppp: f32,
    c: Rgba,
) {
    brush.SetColor(&d2d_color(c));
    for s in border_rects(r, ppp) {
        rt.FillRectangle(&d2d_rect(s), brush);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_text(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    fmt: &IDWriteTextFormat,
    text: &str,
    cx: f32,
    cy: f32,
    size: f32,
    color: Rgba,
    outline: bool,
) {
    let mut wide = [0u16; 32];
    let mut n = 0usize;
    for u in text.encode_utf16() {
        if n < wide.len() {
            wide[n] = u;
            n += 1;
        }
    }
    let hw = (size * 10.0).max(80.0);
    let hh = size * 0.8;
    let draw = |dx: f32, dy: f32, c: Rgba| {
        brush.SetColor(&d2d_color(c));
        let r = D2D_RECT_F { left: cx - hw + dx, top: cy - hh + dy, right: cx + hw + dx, bottom: cy + hh + dy };
        rt.DrawText(&wide[..n], fmt, &r, brush, D2D1_DRAW_TEXT_OPTIONS_NONE, windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL);
    };
    if outline {
        let off = (size * 0.04).clamp(1.0, 1.75);
        let oc = Rgba(0, 0, 0, 185);
        for dx in [-off, 0.0, off] {
            for dy in [-off, 0.0, off] {
                if dx != 0.0 || dy != 0.0 {
                    draw(dx, dy, oc);
                }
            }
        }
    }
    draw(0.0, 0.0, color);
}
