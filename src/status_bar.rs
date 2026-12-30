//! Lightweight CPU-rasterized iOS 27 top status bar for Wayland layer-shell.
//! Uses `tiny-skia` + `fontdue` into an ARGB8888 SHM buffer so the persistent bar
//! adds almost zero RAM/VRAM overhead (ideal for Arch Linux ARM / iPhone 7).

use crate::config::{Config, TriggerEdge};
use crate::icons::IconAtlas;
use crate::render::scene::ios_battery_colors;
use crate::state::SystemState;
use crate::text::{FontWeight, TextEngine};
use tiny_skia::{
    Color, FillRule, Mask, Path, PathBuilder, Pixmap, PixmapMut, Paint, Rect, Transform,
};

pub struct TopBarPainter {
    icons: IconAtlas,
    text: TextEngine,
}

impl TopBarPainter {
    pub fn new(font_path: Option<&str>) -> Self {
        Self {
            icons: IconAtlas::new(),
            text: TextEngine::new(font_path),
        }
    }

    pub fn edge_for_x(x: f32, width: f32) -> TriggerEdge {
        let third = (width / 3.0).max(1.0);
        if x < third {
            TriggerEdge::TopLeft
        } else if x < third * 2.0 {
            TriggerEdge::TopCenter
        } else {
            TriggerEdge::TopRight
        }
    }

    /// Paint the iOS 27 top bar directly into a Wayland `wl_shm::Format::Argb8888` canvas (BGRA byte order).
    pub fn paint_argb8888(
        &mut self,
        canvas: &mut [u8],
        width: u32,
        height: u32,
        scale: f32,
        config: &Config,
        system: &SystemState,
    ) {
        if width == 0 || height == 0 || canvas.len() < (width * height * 4) as usize {
            return;
        }
        let s = scale.max(1.0);
        let is_dark = config.effective_is_dark();
        let mut pm = Pixmap::new(width, height).expect("top bar pixmap");
        pm.fill(Color::TRANSPARENT);

        // Optional translucent frosted glass backing (pairs with niri ext-background-effect blur)
        if config.status_bar.glass_background {
            let bg = if is_dark {
                Color::from_rgba8(18, 20, 28, 128)
            } else {
                Color::from_rgba8(245, 247, 252, 165)
            };
            pm.fill(bg);
        }

        let ink_rgba = if is_dark {
            [255u8, 255, 255, 245]
        } else {
            [18u8, 22, 32, 242]
        };
        let cy = height as f32 * 0.5;
        let pad_x = 18.0 * s;
        let logical_w = width as f32 / s;
        let show_mac_menu = config.status_bar.show_macos_menu
            && logical_w >= config.status_bar.macos_menu_min_width as f32;

        // Left: macOS-style menu bar (wide displays) OR iOS 27 Clock + Focus icon
        if show_mac_menu {
            let fs = (height as f32 * 0.39).clamp(12.5, 16.0);
            let asc = self.text.ascent(fs, FontWeight::SemiBold);
            let mut lx = pad_x;
            let logo_sz = (height as f32 * 0.40).clamp(13.0, 18.0);
            self.draw_icon(&mut pm, "sparkle", lx, cy - logo_sz * 0.5, logo_sz, ink_rgba);
            lx += logo_sz + 14.0 * s;
            if !config.status_bar.macos_menu_app_name.is_empty() {
                let aw = self.text.measure(&config.status_bar.macos_menu_app_name, fs, FontWeight::SemiBold);
                self.draw_text(&mut pm, &config.status_bar.macos_menu_app_name, lx, cy + asc * 0.36, fs, FontWeight::SemiBold, ink_rgba);
                lx += aw + 18.0 * s;
            }
            let item_rgba = [ink_rgba[0], ink_rgba[1], ink_rgba[2], 220];
            for item in &config.status_bar.macos_menu_items {
                let iw = self.text.measure(&item.label, fs, FontWeight::Medium);
                self.draw_text(&mut pm, &item.label, lx, cy + asc * 0.36, fs, FontWeight::Medium, item_rgba);
                lx += iw + 16.0 * s;
            }
        } else if config.status_bar.show_clock {
            let fs = (height as f32 * 0.42).clamp(13.0, 20.0);
            let cw = self.text.measure(&system.clock_text, fs, FontWeight::SemiBold);
            let asc = self.text.ascent(fs, FontWeight::SemiBold);
            self.draw_text(
                &mut pm,
                &system.clock_text,
                pad_x,
                cy + asc * 0.36,
                fs,
                FontWeight::SemiBold,
                ink_rgba,
            );
            if config.status_bar.show_focus_icon {
                if let Some(fid) = &system.active_focus {
                    let ic = config
                        .focus_modes
                        .iter()
                        .find(|m| &m.id == fid)
                        .map(|m| m.icon.as_str())
                        .unwrap_or("moon");
                    let sz = (height as f32 * 0.36).clamp(11.0, 16.0);
                    self.draw_icon(&mut pm, ic, pad_x + cw + 6.0 * s, cy - sz * 0.5, sz, ink_rgba);
                }
            }
        }

        // Center: Optional Dynamic Island capsule
        if config.status_bar.show_dynamic_island {
            let iw = (height as f32 * 3.1).clamp(96.0, 160.0);
            let ih = (height as f32 * 0.68).clamp(20.0, 32.0);
            let ix = (width as f32 - iw) * 0.5;
            let iy = cy - ih * 0.5;
            if let Some(path) = rounded_rect(ix, iy, iw, ih, ih * 0.5) {
                fill_color(&mut pm, &path, Color::from_rgba8(6, 7, 10, 245));
            }
            if system.media.playing {
                let d = (ih * 0.28).max(5.0);
                if let Some(p) = PathBuilder::from_circle(ix + 12.0 * s, cy, d * 0.5) {
                    fill_color(&mut pm, &p, Color::from_rgba8(242, 76, 138, 255));
                }
                for i in 0..3 {
                    let bh = (4.0 + ((i + 1) % 3) as f32 * 3.2) * s;
                    let bx = ix + iw - (18.0 - i as f32 * 4.2) * s;
                    if let Some(p) = rounded_rect(bx, cy - bh * 0.5, 2.2 * s, bh, 1.1 * s) {
                        fill_color(&mut pm, &p, Color::from_rgba8(250, 118, 168, 255));
                    }
                }
            }
        }

        // Right: (macOS date/time + Control Center glyph on wide displays) + Battery + Wi-Fi + Signal + Focus
        let mut rx = width as f32 - pad_x;
        if show_mac_menu && config.status_bar.show_clock {
            let fs = (height as f32 * 0.38).clamp(12.0, 15.5);
            let stamp = format!("{}  {}", system.date_text, system.clock_text);
            let tw = self.text.measure(&stamp, fs, FontWeight::Medium);
            let asc = self.text.ascent(fs, FontWeight::Medium);
            rx -= tw;
            self.draw_text(&mut pm, &stamp, rx, cy + asc * 0.36, fs, FontWeight::Medium, ink_rgba);
            rx -= 13.0 * s;

            let cc_sz = (height as f32 * 0.40).clamp(13.0, 17.0);
            rx -= cc_sz;
            self.draw_icon(&mut pm, "sliders", rx, cy - cc_sz * 0.5, cc_sz, ink_rgba);
            rx -= 12.0 * s;
        }

        if config.status_bar.show_battery {
            if let Some(pct) = system.battery_pct {
                let bh = (height as f32 * 0.42).clamp(13.0, 22.0);
                let bw = bh * 2.12;
                let nub_gap = 1.6 * s;
                let nub_w = (bh * 0.14).max(1.8 * s);
                rx -= bw + nub_gap + nub_w;
                self.draw_ios_battery(
                    &mut pm,
                    rx,
                    cy - bh * 0.5,
                    bw,
                    bh,
                    pct,
                    system.battery_charging,
                    system.low_power_mode,
                    config.status_bar.battery_low_threshold,
                    config.status_bar.show_battery_percentage,
                    is_dark,
                    s,
                );
                rx -= 8.5 * s;
            }
        }

        if system.airplane_on {
            let sz = (height as f32 * 0.42).clamp(13.0, 19.0);
            rx -= sz;
            self.draw_icon(&mut pm, "airplane", rx, cy - sz * 0.5, sz, ink_rgba);
        } else {
            if config.status_bar.show_wifi {
                let sz = (height as f32 * 0.44).clamp(13.0, 20.0);
                rx -= sz;
                let mut w_col = ink_rgba;
                if !system.wifi_on {
                    w_col[3] = 88;
                }
                self.draw_icon(&mut pm, "wifi", rx, cy - sz * 0.5, sz, w_col);
                rx -= 7.5 * s;
            }
            if config.status_bar.show_signal {
                let bar_w = (2.8 * s).max(2.0);
                let gap = (1.8 * s).max(1.4);
                let total_w = 4.0 * bar_w + 3.0 * gap;
                rx -= total_w;
                let max_h = (height as f32 * 0.34).clamp(10.0, 16.0);
                let base_y = cy + max_h * 0.5;
                let bars = system.signal_bars.min(4);
                for i in 0..4u8 {
                    let bh = max_h * (0.36 + i as f32 * 0.21);
                    let a = if i < bars { 242 } else { 78 };
                    let col = if is_dark {
                        Color::from_rgba8(255, 255, 255, a)
                    } else {
                        Color::from_rgba8(18, 22, 32, a)
                    };
                    if let Some(p) = rounded_rect(rx + i as f32 * (bar_w + gap), base_y - bh, bar_w, bh, 1.0 * s) {
                        fill_color(&mut pm, &p, col);
                    }
                }
                rx -= 9.0 * s;
            }
        }

        if show_mac_menu && config.status_bar.show_focus_icon {
            if let Some(fid) = &system.active_focus {
                let ic = config
                    .focus_modes
                    .iter()
                    .find(|m| &m.id == fid)
                    .map(|m| m.icon.as_str())
                    .unwrap_or("moon");
                let sz = (height as f32 * 0.36).clamp(11.0, 16.0);
                rx -= sz;
                self.draw_icon(&mut pm, ic, rx, cy - sz * 0.5, sz, ink_rgba);
            }
        }

        // Convert tiny-skia premultiplied RGBA -> Wayland Argb8888 (premultiplied BGRA on little-endian)
        let src = pm.data();
        for i in 0..(width * height) as usize {
            let off = i * 4;
            canvas[off] = src[off + 2];
            canvas[off + 1] = src[off + 1];
            canvas[off + 2] = src[off];
            canvas[off + 3] = src[off + 3];
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_ios_battery(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        pct: f32,
        charging: bool,
        low_power: bool,
        low_threshold: f32,
        show_pct: bool,
        is_dark: bool,
        s: f32,
    ) {
        let pct_c = pct.clamp(0.0, 1.0);
        let r = (h * 0.34).min(w * 0.28);

        // Translucent unfilled cavity
        let track_col = if is_dark {
            Color::from_rgba8(255, 255, 255, 86)
        } else {
            Color::from_rgba8(18, 22, 32, 62)
        };
        if let Some(body_path) = rounded_rect(x, y, w, h, r) {
            fill_color(pm, &body_path, track_col);

            // Clipped proportional colour-changing charge fill!
            let (fill_rgb, mut txt_rgb) =
                ios_battery_colors(pct_c, charging, low_power, low_threshold, is_dark);
            let fill_w = (w * pct_c).max(r * 1.45).min(w);
            if let Some(clip_rect) = Rect::from_xywh(x, y, fill_w, h) {
                if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
                    mask.fill_path(&body_path, FillRule::Winding, true, Transform::identity());
                    let mut paint = Paint::default();
                    paint.set_color(Color::from_rgba8(
                        (fill_rgb[0] * 255.0).round() as u8,
                        (fill_rgb[1] * 255.0).round() as u8,
                        (fill_rgb[2] * 255.0).round() as u8,
                        255,
                    ));
                    paint.anti_alias = true;
                    pm.fill_rect(clip_rect, &paint, Transform::identity(), Some(&mask));
                }
            }

            if pct_c < 0.45 && !matches!((charging, low_power), (false, false)) {
                txt_rgb = if is_dark { [1.0, 1.0, 1.0] } else { [0.08, 0.09, 0.12] };
            }

            let txt_rgba = [
                (txt_rgb[0] * 255.0).round() as u8,
                (txt_rgb[1] * 255.0).round() as u8,
                (txt_rgb[2] * 255.0).round() as u8,
                250,
            ];

            if show_pct {
                let pct_int = (pct_c * 100.0).round() as u32;
                let label = format!("{pct_int}");
                let fs = if pct_int >= 100 { h * 0.60 } else { h * 0.68 };
                let tw = self.text.measure(&label, fs, FontWeight::SemiBold);
                let asc = self.text.ascent(fs, FontWeight::SemiBold);
                let shift_x = if charging { -2.8 * s } else { 0.0 };
                let tx = x + (w - tw) * 0.5 + shift_x;
                let by = y + (h + asc * 0.72) * 0.5 - 0.3 * s;
                self.draw_text(pm, &label, tx, by, fs, FontWeight::SemiBold, txt_rgba);
            }

            if charging {
                let bs = h * 0.66;
                self.draw_icon(pm, "bolt", x + w - bs - 1.5 * s, y + (h - bs) * 0.5, bs, txt_rgba);
            }
        }

        // Right terminal nub
        let nub_w = (h * 0.14).max(1.8 * s);
        let nub_h = h * 0.40;
        let nub_col = if is_dark {
            Color::from_rgba8(255, 255, 255, 134)
        } else {
            Color::from_rgba8(18, 22, 32, 108)
        };
        if let Some(np) = rounded_rect(x + w + 1.4 * s, y + (h - nub_h) * 0.5, nub_w, nub_h, nub_w * 0.6) {
            fill_color(pm, &np, nub_col);
        }
    }

    fn draw_text(
        &mut self,
        pm: &mut Pixmap,
        s: &str,
        x: f32,
        baseline_y: f32,
        px: f32,
        weight: FontWeight,
        rgba: [u8; 4],
    ) {
        let mut pen_x = x;
        let mut dst = pm.as_mut();
        for ch in s.chars() {
            let g = self.text.glyph(ch, px, weight);
            if g.width > 0.0 && g.height > 0.0 {
                let gx = (pen_x + g.xmin).round() as i32;
                let gy = (baseline_y - g.ymin - g.height).round() as i32;
                let u0 = (g.uv.u0 * self.text.width as f32).round() as u32;
                let v0 = (g.uv.v0 * self.text.height as f32).round() as u32;
                blit_tinted(
                    &mut dst,
                    &self.text.rgba,
                    self.text.width,
                    u0,
                    v0,
                    g.width.round() as u32,
                    g.height.round() as u32,
                    gx,
                    gy,
                    rgba,
                );
            }
            pen_x += g.advance;
        }
    }

    fn draw_icon(&self, pm: &mut Pixmap, name: &str, x: f32, y: f32, size: f32, rgba: [u8; 4]) {
        let uv = self.icons.get(name);
        let sx = (uv.u0 * self.icons.width as f32).round() as i32;
        let sy = (uv.v0 * self.icons.height as f32).round() as i32;
        let sw = ((uv.u1 - uv.u0) * self.icons.width as f32).round().max(1.0) as i32;
        let sh = ((uv.v1 - uv.v0) * self.icons.height as f32).round().max(1.0) as i32;
        let dw = size.round().max(1.0) as i32;
        let dh = size.round().max(1.0) as i32;
        let dx0 = x.round() as i32;
        let dy0 = y.round() as i32;
        let mut dst = pm.as_mut();
        let pw = dst.width() as i32;
        let ph = dst.height() as i32;
        let data = dst.data_mut();

        for dy in 0..dh {
            let py = dy0 + dy;
            if py < 0 || py >= ph {
                continue;
            }
            let ty = sy + ((dy as f32 + 0.5) * sh as f32 / dh as f32) as i32;
            for dx in 0..dw {
                let px = dx0 + dx;
                if px < 0 || px >= pw {
                    continue;
                }
                let tx = sx + ((dx as f32 + 0.5) * sw as f32 / dw as f32) as i32;
                let si = ((ty.clamp(0, self.icons.height as i32 - 1) as u32 * self.icons.width
                    + tx.clamp(0, self.icons.width as i32 - 1) as u32)
                    * 4) as usize;
                let sa = self.icons.rgba[si + 3] as f32 / 255.0;
                if sa < 0.005 {
                    continue;
                }
                blend_pixel(data, ((py * pw + px) * 4) as usize, rgba, sa);
            }
        }
    }
}

fn fill_color(pm: &mut Pixmap, path: &Path, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pm.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w * 0.5).min(h * 0.5);
    let k = 0.55228475 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

#[allow(clippy::too_many_arguments)]
fn blit_tinted(
    dst: &mut PixmapMut<'_>,
    atlas: &[u8],
    atlas_w: u32,
    sx: u32,
    sy: u32,
    sw: u32,
    sh: u32,
    dx0: i32,
    dy0: i32,
    rgba: [u8; 4],
) {
    let pw = dst.width() as i32;
    let ph = dst.height() as i32;
    let data = dst.data_mut();
    for y in 0..sh {
        let py = dy0 + y as i32;
        if py < 0 || py >= ph {
            continue;
        }
        for x in 0..sw {
            let px = dx0 + x as i32;
            if px < 0 || px >= pw {
                continue;
            }
            let si = (((sy + y) * atlas_w + (sx + x)) * 4) as usize;
            let cov = atlas[si + 3] as f32 / 255.0;
            if cov < 0.005 {
                continue;
            }
            blend_pixel(data, ((py * pw + px) * 4) as usize, rgba, cov);
        }
    }
}

fn blend_pixel(data: &mut [u8], di: usize, rgba: [u8; 4], cov: f32) {
    let sa = (rgba[3] as f32 / 255.0) * cov;
    let sr = (rgba[0] as f32 / 255.0) * sa;
    let sg = (rgba[1] as f32 / 255.0) * sa;
    let sb = (rgba[2] as f32 / 255.0) * sa;
    let dr = data[di] as f32 / 255.0;
    let dg = data[di + 1] as f32 / 255.0;
    let db = data[di + 2] as f32 / 255.0;
    let da = data[di + 3] as f32 / 255.0;
    let inv = 1.0 - sa;
    data[di] = ((sr + dr * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
    data[di + 1] = ((sg + dg * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
    data[di + 2] = ((sb + db * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
    data[di + 3] = ((sa + da * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
}
