//! Procedurally drawn icons (no image assets to ship or parse).
//!
//! A keyboard glyph with a swap arrow above it, rendered with 4×4
//! super-sampled signed-distance shapes.

/// Signed distance from (px,py) to a rounded rectangle.
fn sd_round_rect(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = (x1 - x0) * 0.5 - r;
    let hy = (y1 - y0) * 0.5 - r;
    let qx = (px - cx).abs() - hx;
    let qy = (py - cy).abs() - hy;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// Coverage of the glyph at a point in a 0..1 unit square.
fn glyph(u: f32, v: f32) -> bool {
    // Keyboard body outline.
    let body = sd_round_rect(u, v, 0.08, 0.36, 0.92, 0.90, 0.10);
    if body.abs() < 0.045 {
        return true;
    }
    // Keys: two rows of four, then a space bar.
    for row in 0..2 {
        for col in 0..4 {
            let x0 = 0.21 + col as f32 * 0.155;
            let y0 = 0.47 + row as f32 * 0.13;
            if sd_round_rect(u, v, x0, y0, x0 + 0.09, y0 + 0.075, 0.02) < 0.0 {
                return true;
            }
        }
    }
    if sd_round_rect(u, v, 0.30, 0.73, 0.70, 0.80, 0.03) < 0.0 {
        return true;
    }
    // Swap arrow above the keyboard: a bar with heads at both ends.
    if sd_round_rect(u, v, 0.22, 0.155, 0.78, 0.205, 0.02) < 0.0 {
        return true;
    }
    let head = |tipx: f32, dir: f32| {
        // Triangle with tip at (tipx, 0.18) pointing in `dir` (±1).
        let dx = (tipx - u) * dir; // distance back from the tip
        (0.0..=0.13).contains(&dx) && (v - 0.18).abs() <= dx * 0.85
    };
    head(0.10, -1.0) || head(0.90, 1.0)
}

/// Render the glyph as straight RGBA into a `size`×`size` buffer.
/// `fg` is the glyph colour; `bg` an optional rounded-square background
/// gradient (top, bottom).
pub fn render(size: u32, fg: [u8; 3], bg: Option<([u8; 3], [u8; 3])>) -> Vec<u8> {
    const SS: u32 = 4;
    let s = size as f32;
    let mut out = vec![0u8; (size * size * 4) as usize];
    // When drawn on a background, inset the glyph.
    let (inset, scale) = if bg.is_some() { (0.2, 0.6) } else { (0.0, 1.0) };
    for y in 0..size {
        for x in 0..size {
            let (mut g, mut b) = (0u32, 0u32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let u = (x as f32 + (sx as f32 + 0.5) / SS as f32) / s;
                    let v = (y as f32 + (sy as f32 + 0.5) / SS as f32) / s;
                    if bg.is_some() && sd_round_rect(u, v, 0.05, 0.05, 0.95, 0.95, 0.2) < 0.0 {
                        b += 1;
                    }
                    if glyph((u - inset) / scale, (v - inset) / scale) {
                        g += 1;
                    }
                }
            }
            let n = (SS * SS) as f32;
            let ga = g as f32 / n;
            let ba = b as f32 / n;
            let i = ((y * size + x) * 4) as usize;
            let (rgb, a) = match bg {
                Some((top, bottom)) => {
                    let t = y as f32 / s;
                    let bgc = [0, 1, 2].map(|k| top[k] as f32 * (1.0 - t) + bottom[k] as f32 * t);
                    // Glyph over background, both clipped to the background.
                    let gl = ga.min(ba);
                    let c = [0, 1, 2].map(|k| fg[k] as f32 * gl + bgc[k] * (ba - gl));
                    let c = if ba > 0.0 { c.map(|v| v / ba) } else { c };
                    (c, ba)
                }
                None => (fg.map(f32::from), ga),
            };
            out[i] = rgb[0].round() as u8;
            out[i + 1] = rgb[1].round() as u8;
            out[i + 2] = rgb[2].round() as u8;
            out[i + 3] = (a * 255.0).round() as u8;
        }
    }
    out
}

/// Menu-bar / tray icon.
pub fn tray_icon() -> tray_icon::Icon {
    #[cfg(target_os = "macos")]
    let (size, fg) = (44, [0, 0, 0]); // template image: only alpha matters
    #[cfg(not(target_os = "macos"))]
    let (size, fg) = (32, [255, 255, 255]);
    tray_icon::Icon::from_rgba(render(size, fg, None), size, size).expect("valid icon buffer")
}

#[cfg(test)]
mod tests {
    #[test]
    fn renders_something() {
        let px = super::render(32, [0, 0, 0], None);
        assert_eq!(px.len(), 32 * 32 * 4);
        let opaque = px.chunks(4).filter(|p| p[3] > 128).count();
        assert!(opaque > 50 && opaque < 32 * 32 / 2, "{opaque}");
    }
}
