pub const WHEEL_PX: usize = 128;
pub const WHEEL_RGBA: &[u8] = include_bytes!("../assets/wheel.rgba"); // grey bg keyed transparent
const _: () = assert!(WHEEL_RGBA.len() == WHEEL_PX * WHEEL_PX * 4);

const WHEEL_MAX: usize = 1024; // custom wheel.bmp reject above this (fallback = embedded)
const BG_MAX_DIM: usize = 4096;
const BG_MAX_PIXELS: usize = 2_097_152; // ~2048x1024 / 1080p-class wallpapers, phone photos rejected

// Load-time downscale caps (~2x Large pill at 125% DPI): saves VRAM/RAM and GPU bandwidth.
const BG_TARGET_W: usize = 860;
const BG_TARGET_H: usize = 200;
const WHEEL_TARGET_PX: usize = 256;

pub struct RgbaImage {
    pub w: u32,
    pub h: u32,
    pub pixels: Vec<u8>, // straight RGBA
}

pub fn embedded_wheel() -> RgbaImage {
    RgbaImage { w: WHEEL_PX as u32, h: WHEEL_PX as u32, pixels: WHEEL_RGBA.to_vec() }
}

pub fn load_wheel_bmp(path: &std::path::Path) -> Option<RgbaImage> {
    let data = std::fs::read(path).ok()?;
    let ([w, h], pixels) = parse_bmp_square(&data)?;
    let ([dw, dh], dpix) = if w > WHEEL_TARGET_PX {
        downscale_rgba(w, h, &pixels, WHEEL_TARGET_PX, WHEEL_TARGET_PX)
    } else {
        ([w, h], pixels)
    };
    Some(RgbaImage { w: dw as u32, h: dh as u32, pixels: dpix })
}

pub fn load_bg_bmp(path: &std::path::Path) -> Option<RgbaImage> {
    let data = std::fs::read(path).ok()?;
    let (w, h, px) = decode_bmp(&data, BG_MAX_DIM, BG_MAX_PIXELS)?;
    let ([cw, ch], cpix) = cover_crop(w, h, &px);
    let ([dw, dh], dpix) = if cw > BG_TARGET_W || ch > BG_TARGET_H {
        downscale_rgba(cw, ch, &cpix, BG_TARGET_W, BG_TARGET_H)
    } else {
        ([cw, ch], cpix)
    };
    Some(RgbaImage { w: dw as u32, h: dh as u32, pixels: dpix })
}

/// Convert straight RGBA to premultiplied BGRA (Direct2D DXGI_FORMAT_B8G8R8A8_UNORM + PREMULTIPLIED).
pub fn rgba_to_premul_bgra(rgba: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; rgba.len()];
    for (src, dst) in rgba.as_chunks::<4>().0.iter().zip(out.as_chunks_mut::<4>().0.iter_mut()) {
        let a = src[3] as u32;
        dst[0] = ((src[2] as u32 * a + 127) / 255) as u8;
        dst[1] = ((src[1] as u32 * a + 127) / 255) as u8;
        dst[2] = ((src[0] as u32 * a + 127) / 255) as u8;
        dst[3] = src[3];
    }
    out
}

/// Decode a 24/32-bit BMP (BI_RGB, or BI_BITFIELDS with standard BGRA masks) to
/// top-down RGBA. None on anything unsupported/oversized (>max_dim either side,
/// or >max_pixels total).
pub fn decode_bmp(d: &[u8], max_dim: usize, max_pixels: usize) -> Option<(usize, usize, Vec<u8>)> {
    let u16le = |o: usize| -> Option<u16> { Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?)) };
    let u32le = |o: usize| -> Option<u32> { Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?)) };
    let i32le = |o: usize| -> Option<i32> { Some(i32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?)) };
    if d.len() < 54 || d.get(0..2)? != b"BM" {
        return None;
    }
    let offset = u32le(10)? as usize;
    let header_size = u32le(14)?;
    if header_size < 40 {
        return None; // need BITMAPINFOHEADER+
    }
    let compression = u32le(30)?;
    let (w_i, h_i) = (i32le(18)?, i32le(22)?);
    let bpp = u16le(28)?;
    if w_i <= 0 || h_i == 0 || (bpp != 24 && bpp != 32) {
        return None;
    }
    match compression {
        0 => {} // BI_RGB
        3 if bpp == 32 => {
            // BI_BITFIELDS (many editors/V5): same uncompressed BGRA bytes, masks declare
            // the layout. Accept only the standard BGRA masks, else fallback.
            if offset < 66
                || u32le(54)? != 0x00FF_0000
                || u32le(58)? != 0x0000_FF00
                || u32le(62)? != 0x0000_00FF
                || (header_size >= 108 && u32le(66)? != 0xFF00_0000)
            {
                return None;
            }
        }
        _ => return None,
    }
    let (w, h) = (w_i as usize, h_i.unsigned_abs() as usize);
    if w > max_dim || h > max_dim || w.saturating_mul(h) > max_pixels {
        return None;
    }
    let bpp_bytes = (bpp / 8) as usize;
    let stride = (w * bpp as usize).div_ceil(32) * 4;
    if offset.checked_add(stride.checked_mul(h)?)? > d.len() {
        return None;
    }
    let top_down = h_i < 0;
    let mut out = vec![0u8; w * h * 4];
    for oy in 0..h {
        let row = offset + (if top_down { oy } else { h - 1 - oy }) * stride;
        for ox in 0..w {
            let p = row + ox * bpp_bytes;
            let i = (oy * w + ox) * 4;
            out[i] = d[p + 2]; // R
            out[i + 1] = d[p + 1]; // G
            out[i + 2] = d[p]; // B
            out[i + 3] = if bpp_bytes == 4 { d[p + 3] } else { 255 };
        }
    }
    // some encoders leave the 4th byte 0 = unused; all-zero alpha means opaque, not invisible
    if out.iter().skip(3).step_by(4).all(|&a| a == 0) {
        for a in out.iter_mut().skip(3).step_by(4) {
            *a = 255;
        }
    }
    Some((w, h, out))
}

/// Wheel: decode then center-crop to a square (never stretch).
pub fn parse_bmp_square(d: &[u8]) -> Option<([usize; 2], Vec<u8>)> {
    let (w, h, px) = decode_bmp(d, WHEEL_MAX, WHEEL_MAX * WHEEL_MAX)?;
    let side = w.min(h);
    let (x0, y0) = ((w - side) / 2, (h - side) / 2);
    let mut out = vec![0u8; side * side * 4];
    for oy in 0..side {
        let s = ((y0 + oy) * w + x0) * 4;
        out[oy * side * 4..(oy + 1) * side * 4].copy_from_slice(&px[s..s + side * 4]);
    }
    Some(([side, side], out))
}

/// Cover-crop to pill aspect 43:10 (430x100). Top-anchored vertical (upper
/// focal: faces/top kept), centered horizontal. Never stretches; aspect error
/// <1px from integer rounding.
pub fn cover_crop(w: usize, h: usize, px: &[u8]) -> ([usize; 2], Vec<u8>) {
    let (vw, vh, x0) = if w * 10 > h * 43 {
        let vw = ((h * 43 + 5) / 10).clamp(1, w);
        (vw, h, (w - vw) / 2)
    } else {
        (w, ((w * 10 + 21) / 43).clamp(1, h), 0)
    };
    let mut out = vec![0u8; vw * vh * 4];
    for oy in 0..vh {
        let s = (oy * w + x0) * 4;
        out[oy * vw * 4..(oy + 1) * vw * 4].copy_from_slice(&px[s..s + vw * 4]);
    }
    ([vw, vh], out)
}

/// Proportional box-filter downscale (preserves aspect ratio; never upscales).
pub fn downscale_rgba(w: usize, h: usize, px: &[u8], max_w: usize, max_h: usize) -> ([usize; 2], Vec<u8>) {
    if w <= max_w && h <= max_h {
        return ([w, h], px.to_vec());
    }
    let scale = (max_w as f32 / w as f32).min(max_h as f32 / h as f32);
    let dw = ((w as f32 * scale).round() as usize).clamp(1, max_w);
    let dh = ((h as f32 * scale).round() as usize).clamp(1, max_h);
    let mut out = vec![0u8; dw * dh * 4];
    for dy in 0..dh {
        let sy0 = dy * h / dh;
        let sy1 = ((dy + 1) * h / dh).max(sy0 + 1).min(h);
        for dx in 0..dw {
            let sx0 = dx * w / dw;
            let sx1 = ((dx + 1) * w / dw).max(sx0 + 1).min(w);
            let (mut r, mut g, mut b, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let i = (sy * w + sx) * 4;
                    r += px[i] as u32;
                    g += px[i + 1] as u32;
                    b += px[i + 2] as u32;
                    a += px[i + 3] as u32;
                    n += 1;
                }
            }
            let o = (dy * dw + dx) * 4;
            out[o] = (r / n) as u8;
            out[o + 1] = (g / n) as u8;
            out[o + 2] = (b / n) as u8;
            out[o + 3] = (a / n) as u8;
        }
    }
    ([dw, dh], out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bmp_wheel_center_crops_without_stretch() {
        let px = |r: u8, g: u8, b: u8, a: u8| [b, g, r, a];
        let (a, b, c, d) = (px(1, 1, 1, 255), px(10, 20, 30, 255), px(40, 50, 60, 128), px(2, 2, 2, 255));
        let (e, f, g, h) = (px(3, 3, 3, 255), px(70, 80, 90, 255), px(100, 110, 120, 255), px(4, 4, 4, 255));
        let mut bmp = vec![0u8; 54];
        bmp[0..2].copy_from_slice(b"BM");
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&4i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&2i32.to_le_bytes());
        bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
        bmp[28..30].copy_from_slice(&32u16.to_le_bytes());
        for row in [e, f, g, h, a, b, c, d] {
            bmp.extend_from_slice(&row);
        }
        let (size, out) = parse_bmp_square(&bmp).unwrap();
        assert_eq!(size, [2, 2]);
        assert_eq!(out, vec![10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 255, 100, 110, 120, 255]);
        assert!(parse_bmp_square(b"not a bmp").is_none());
        let mut bf = vec![0u8; 138];
        bf[..54].copy_from_slice(&bmp[..54]);
        bf[10..14].copy_from_slice(&138u32.to_le_bytes());
        bf[14..18].copy_from_slice(&124u32.to_le_bytes());
        bf[30..34].copy_from_slice(&3u32.to_le_bytes());
        for (i, m) in [0x00FF_0000u32, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000].iter().enumerate() {
            bf[54 + i * 4..58 + i * 4].copy_from_slice(&m.to_le_bytes());
        }
        bf.extend_from_slice(&bmp[54..]);
        assert_eq!(parse_bmp_square(&bf).unwrap().1, vec![10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 255, 100, 110, 120, 255]);
        bf[54..58].copy_from_slice(&0u32.to_le_bytes());
        assert!(parse_bmp_square(&bf).is_none());
        bmp[18..22].copy_from_slice(&2000i32.to_le_bytes());
        assert!(parse_bmp_square(&bmp).is_none());
    }

    #[test]
    fn cover_crop_top_anchored_no_stretch() {
        let mk = |w: usize, h: usize| -> Vec<u8> {
            let mut v = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    v.extend_from_slice(&[x as u8, y as u8, 0, 255]);
                }
            }
            v
        };
        let (size, out) = cover_crop(10, 2, &mk(10, 2));
        assert_eq!(size, [9, 2]);
        assert_eq!(out[0], 0);
        assert_eq!(out[1], 0);
        let (size, out) = cover_crop(2, 10, &mk(2, 10));
        assert_eq!(size, [2, 1]);
        assert_eq!(out, vec![0, 0, 0, 255, 1, 0, 0, 255]);
    }

    #[test]
    fn downscale_preserves_aspect_and_averages() {
        let src = [100u8, 200, 50, 255].repeat(4 * 4);
        let (sz, out) = downscale_rgba(4, 4, &src, 2, 2);
        assert_eq!(sz, [2, 2]);
        assert_eq!(out.len(), 2 * 2 * 4);
        assert_eq!(&out[0..4], &[100, 200, 50, 255]);
    }
}
