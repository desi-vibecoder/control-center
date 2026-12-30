use crate::icons::UvRect;
use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use std::fs;
use std::process::Command;

pub const TEXT_ATLAS_SIZE: u32 = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Regular,
    Medium,
    SemiBold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    ch: char,
    px: u16,
    weight: FontWeight,
}

#[derive(Debug, Clone, Copy)]
pub struct GlyphInfo {
    pub uv: UvRect,
    pub width: f32,
    pub height: f32,
    pub xmin: f32,
    pub ymin: f32,
    pub advance: f32,
}

pub struct TextEngine {
    regular: Font,
    medium: Font,
    semibold: Font,
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    cursor_x: u32,
    cursor_y: u32,
    shelf_h: u32,
    cache: HashMap<GlyphKey, GlyphInfo>,
    pub dirty: bool,
}

impl TextEngine {
    pub fn new(custom_font_path: Option<&str>) -> Self {
        let regular_bytes = load_font_bytes(
            custom_font_path,
            &[
                "/usr/share/fonts/opentype/inter/Inter-Regular.otf",
                "/usr/share/fonts/TTF/Inter-Regular.ttf",
                "/usr/share/fonts/inter/Inter-Regular.ttf",
                "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
                "/usr/share/fonts/TTF/AdwaitaSans-Regular.ttf",
                "/usr/share/fonts/cantarell/Cantarell-Regular.otf",
                "/usr/share/fonts/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ],
            "Inter:style=Regular",
        );
        let medium_bytes = load_font_bytes(
            custom_font_path,
            &[
                "/usr/share/fonts/opentype/inter/Inter-Medium.otf",
                "/usr/share/fonts/TTF/Inter-Medium.ttf",
                "/usr/share/fonts/inter/Inter-Medium.ttf",
                "/usr/share/fonts/truetype/inter/Inter-Medium.ttf",
                "/usr/share/fonts/cantarell/Cantarell-VF.otf",
                "/usr/share/fonts/noto/NotoSans-Medium.ttf",
            ],
            "Inter:style=Medium",
        );
        let semibold_bytes = load_font_bytes(
            custom_font_path,
            &[
                "/usr/share/fonts/opentype/inter/Inter-SemiBold.otf",
                "/usr/share/fonts/opentype/inter/Inter-Bold.otf",
                "/usr/share/fonts/TTF/Inter-SemiBold.ttf",
                "/usr/share/fonts/TTF/Inter-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            ],
            "Inter:style=SemiBold",
        );

        let settings = FontSettings {
            scale: 48.0,
            ..FontSettings::default()
        };
        let regular = Font::from_bytes(regular_bytes, settings).expect("load regular font");
        let medium = Font::from_bytes(medium_bytes, settings).unwrap_or_else(|_| regular.clone());
        let semibold = Font::from_bytes(semibold_bytes, settings).unwrap_or_else(|_| medium.clone());

        Self {
            regular,
            medium,
            semibold,
            rgba: vec![0; (TEXT_ATLAS_SIZE * TEXT_ATLAS_SIZE * 4) as usize],
            width: TEXT_ATLAS_SIZE,
            height: TEXT_ATLAS_SIZE,
            cursor_x: 1,
            cursor_y: 1,
            shelf_h: 0,
            cache: HashMap::new(),
            dirty: true,
        }
    }

    fn font(&self, weight: FontWeight) -> &Font {
        match weight {
            FontWeight::Regular => &self.regular,
            FontWeight::Medium => &self.medium,
            FontWeight::SemiBold => &self.semibold,
        }
    }

    pub fn glyph(&mut self, ch: char, px: f32, weight: FontWeight) -> GlyphInfo {
        let px_q = px.round().clamp(6.0, 128.0) as u16;
        let key = GlyphKey {
            ch,
            px: px_q,
            weight,
        };
        if let Some(info) = self.cache.get(&key) {
            return *info;
        }
        let (metrics, bitmap) = self.font(weight).rasterize(ch, px_q as f32);
        let w = metrics.width as u32;
        let h = metrics.height as u32;

        if w == 0 || h == 0 {
            let info = GlyphInfo {
                uv: UvRect {
                    u0: 0.0,
                    v0: 0.0,
                    u1: 0.0,
                    v1: 0.0,
                },
                width: 0.0,
                height: 0.0,
                xmin: metrics.xmin as f32,
                ymin: metrics.ymin as f32,
                advance: metrics.advance_width,
            };
            self.cache.insert(key, info);
            return info;
        }

        if self.cursor_x + w + 2 >= self.width {
            self.cursor_x = 1;
            self.cursor_y += self.shelf_h + 2;
            self.shelf_h = 0;
        }
        if self.cursor_y + h + 2 >= self.height {
            // Reset shelf cache when completely full
            self.rgba.fill(0);
            self.cache.clear();
            self.cursor_x = 1;
            self.cursor_y = 1;
            self.shelf_h = 0;
        }

        let ox = self.cursor_x;
        let oy = self.cursor_y;
        for y in 0..h {
            for x in 0..w {
                let cov = bitmap[(y * w + x) as usize];
                let dst = (((oy + y) * self.width + (ox + x)) * 4) as usize;
                // Premultiplied white glyph mask
                self.rgba[dst] = cov;
                self.rgba[dst + 1] = cov;
                self.rgba[dst + 2] = cov;
                self.rgba[dst + 3] = cov;
            }
        }
        self.cursor_x += w + 2;
        self.shelf_h = self.shelf_h.max(h);
        self.dirty = true;

        let info = GlyphInfo {
            uv: UvRect {
                u0: ox as f32 / self.width as f32,
                v0: oy as f32 / self.height as f32,
                u1: (ox + w) as f32 / self.width as f32,
                v1: (oy + h) as f32 / self.height as f32,
            },
            width: w as f32,
            height: h as f32,
            xmin: metrics.xmin as f32,
            ymin: metrics.ymin as f32,
            advance: metrics.advance_width,
        };
        self.cache.insert(key, info);
        info
    }

    pub fn measure(&self, text: &str, px: f32, weight: FontWeight) -> f32 {
        let f = self.font(weight);
        text.chars().map(|c| f.metrics(c, px).advance_width).sum()
    }

    pub fn truncate(&self, text: &str, px: f32, weight: FontWeight, max_width: f32) -> String {
        if max_width <= 4.0 {
            return String::new();
        }
        if self.measure(text, px, weight) <= max_width {
            return text.to_string();
        }
        let ell = "…";
        let ell_w = self.measure(ell, px, weight);
        let mut out = String::new();
        let mut cur = 0.0;
        let f = self.font(weight);
        for ch in text.chars() {
            let adv = f.metrics(ch, px).advance_width;
            if cur + adv + ell_w > max_width {
                break;
            }
            out.push(ch);
            cur += adv;
        }
        out.push_str(ell);
        out
    }

    pub fn ascent(&self, px: f32, weight: FontWeight) -> f32 {
        self.font(weight)
            .horizontal_line_metrics(px)
            .map(|m| m.ascent)
            .unwrap_or(px * 0.8)
    }
}

fn load_font_bytes(custom: Option<&str>, candidates: &[&str], fc_query: &str) -> Vec<u8> {
    if let Some(p) = custom {
        if let Ok(b) = fs::read(p) {
            return b;
        }
    }
    for path in candidates {
        if let Ok(b) = fs::read(path) {
            return b;
        }
    }
    if let Ok(out) = Command::new("fc-match").args(["-f", "%{file}", fc_query]).output() {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !p.is_empty() {
            if let Ok(b) = fs::read(&p) {
                return b;
            }
        }
    }
    if let Ok(out) = Command::new("fc-match").args(["-f", "%{file}", "sans-serif"]).output() {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !p.is_empty() {
            if let Ok(b) = fs::read(&p) {
                return b;
            }
        }
    }
    fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf")
        .expect("no usable system sans-serif font found")
}
