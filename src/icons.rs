use std::collections::HashMap;
use std::f32::consts::PI;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

pub const ICON_CELL: u32 = 96;
const ATLAS_COLS: u32 = 8;
const ATLAS_ROWS: u32 = 8;
pub const ICON_ATLAS_SIZE: u32 = ICON_CELL * ATLAS_COLS;

#[derive(Debug, Clone, Copy)]
pub struct UvRect {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
}

pub struct IconAtlas {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    coords: HashMap<String, UvRect>,
    next_slot: u32,
}

impl IconAtlas {
    pub fn new() -> Self {
        let mut atlas = Self {
            rgba: vec![0; (ICON_ATLAS_SIZE * ICON_ATLAS_SIZE * 4) as usize],
            width: ICON_ATLAS_SIZE,
            height: ICON_ATLAS_SIZE,
            coords: HashMap::new(),
            next_slot: 0,
        };
        let builtins = [
            "heart",
            "music",
            "sliders",
            "antenna",
            "airplane",
            "wifi",
            "bluetooth",
            "hotspot",
            "airdrop",
            "shield",
            "rotation-lock",
            "mirror",
            "moon",
            "person",
            "briefcase",
            "bed",
            "sun",
            "speaker",
            "speaker-0",
            "speaker-1",
            "speaker-2",
            "speaker-3",
            "flashlight",
            "timer",
            "calculator",
            "camera",
            "contrast",
            "battery",
            "cup",
            "power",
            "plus",
            "sparkle",
            "layers",
            "cpu",
            "memory",
            "thermo",
            "play",
            "pause",
            "next",
            "prev",
            "chevron-right",
            "lock",
            "reboot",
            "sleep",
            "check",
            "close",
            "wifi-off",
            "globe",
            "bolt",
        ];
        for name in builtins {
            let pm = rasterize_builtin(name, ICON_CELL);
            atlas.insert_pixmap(name, &pm);
        }
        atlas
    }

    pub fn get(&self, name: &str) -> UvRect {
        self.coords
            .get(name)
            .or_else(|| self.coords.get("sparkle"))
            .copied()
            .unwrap_or(UvRect {
                u0: 0.0,
                v0: 0.0,
                u1: 1.0,
                v1: 1.0,
            })
    }

    pub fn insert_image_file(&mut self, key: &str, path: &str) -> bool {
        if self.coords.contains_key(key) {
            return true;
        }
        if self.next_slot >= ATLAS_COLS * ATLAS_ROWS {
            return false;
        }
        let Ok(img) = image::open(path) else {
            return false;
        };
        let resized = img
            .resize_exact(ICON_CELL, ICON_CELL, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
        let col = self.next_slot % ATLAS_COLS;
        let row = self.next_slot / ATLAS_COLS;
        let ox = col * ICON_CELL;
        let oy = row * ICON_CELL;
        for y in 0..ICON_CELL {
            for x in 0..ICON_CELL {
                let p = resized.get_pixel(x, y);
                let a = p[3] as f32 / 255.0;
                let dst = (((oy + y) * self.width + (ox + x)) * 4) as usize;
                self.rgba[dst] = (p[0] as f32 * a).round() as u8;
                self.rgba[dst + 1] = (p[1] as f32 * a).round() as u8;
                self.rgba[dst + 2] = (p[2] as f32 * a).round() as u8;
                self.rgba[dst + 3] = p[3];
            }
        }
        self.record_slot(key, col, row);
        true
    }

    fn insert_pixmap(&mut self, name: &str, pm: &Pixmap) {
        if self.next_slot >= ATLAS_COLS * ATLAS_ROWS {
            return;
        }
        let col = self.next_slot % ATLAS_COLS;
        let row = self.next_slot / ATLAS_COLS;
        let ox = col * ICON_CELL;
        let oy = row * ICON_CELL;
        let src = pm.data();
        for y in 0..ICON_CELL {
            let s_row = (y * ICON_CELL * 4) as usize;
            let d_row = (((oy + y) * self.width + ox) * 4) as usize;
            let len = (ICON_CELL * 4) as usize;
            self.rgba[d_row..d_row + len].copy_from_slice(&src[s_row..s_row + len]);
        }
        self.record_slot(name, col, row);
    }

    fn record_slot(&mut self, name: &str, col: u32, row: u32) {
        let pad = 0.5 / self.width as f32;
        let cell = ICON_CELL as f32 / self.width as f32;
        let u0 = col as f32 * cell + pad;
        let v0 = row as f32 * cell + pad;
        self.coords.insert(
            name.to_string(),
            UvRect {
                u0,
                v0,
                u1: u0 + cell - 2.0 * pad,
                v1: v0 + cell - 2.0 * pad,
            },
        );
        self.next_slot += 1;
    }
}

fn white_paint() -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::WHITE);
    p.anti_alias = true;
    p
}

fn stroke(w: f32) -> Stroke {
    Stroke {
        width: w,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

fn fill_path(pm: &mut Pixmap, path: &Path) {
    pm.fill_path(path, &white_paint(), FillRule::Winding, Transform::identity(), None);
}

fn stroke_path(pm: &mut Pixmap, path: &Path, w: f32) {
    pm.stroke_path(path, &white_paint(), &stroke(w), Transform::identity(), None);
}

fn circle_path(cx: f32, cy: f32, r: f32) -> Option<Path> {
    PathBuilder::from_circle(cx, cy, r)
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

fn arc_path(cx: f32, cy: f32, r: f32, start_deg: f32, end_deg: f32) -> Option<Path> {
    let steps = 28;
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let a = (start_deg + (end_deg - start_deg) * t) * PI / 180.0;
        let x = cx + r * a.cos();
        let y = cy + r * a.sin();
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.finish()
}

fn line(pm: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, w: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(p) = pb.finish() {
        stroke_path(pm, &p, w);
    }
}

/// Rasterize SF-Symbol-inspired crisp geometric icons inside a 96x96 canvas.
fn rasterize_builtin(name: &str, size: u32) -> Pixmap {
    let mut pm = Pixmap::new(size, size).expect("pixmap");
    let c = size as f32 * 0.5;

    match name {
        "heart" => {
            let mut pb = PathBuilder::new();
            pb.move_to(c, 74.0);
            pb.cubic_to(c - 30.0, 56.0, 14.0, 41.0, 14.0, 29.0);
            pb.cubic_to(14.0, 18.0, 23.0, 12.0, 32.0, 12.0);
            pb.cubic_to(39.0, 12.0, 44.5, 16.0, c, 22.0);
            pb.cubic_to(51.5, 16.0, 57.0, 12.0, 64.0, 12.0);
            pb.cubic_to(73.0, 12.0, 82.0, 18.0, 82.0, 29.0);
            pb.cubic_to(82.0, 41.0, c + 30.0, 56.0, c, 74.0);
            pb.close();
            if let Some(p) = pb.finish() {
                fill_path(&mut pm, &p);
            }
        }
        "music" => {
            // Double eighth note
            let mut pb = PathBuilder::new();
            pb.move_to(37.0, 64.0);
            pb.line_to(37.0, 24.0);
            pb.line_to(71.0, 16.0);
            pb.line_to(71.0, 56.0);
            if let Some(p) = pb.finish() {
                stroke_path(&mut pm, &p, 7.0);
            }
            line(&mut pm, 37.0, 36.0, 71.0, 28.0, 7.5);
            if let Some(p) = circle_path(29.0, 66.0, 11.0) {
                fill_path(&mut pm, &p);
            }
            if let Some(p) = circle_path(63.0, 58.0, 11.0) {
                fill_path(&mut pm, &p);
            }
        }
        "sliders" => {
            for (y, kx) in [(26.0, 60.0), (48.0, 36.0), (70.0, 56.0)] {
                line(&mut pm, 16.0, y, 80.0, y, 6.2);
                if let Some(p) = circle_path(kx, y, 9.5) {
                    fill_path(&mut pm, &p);
                }
            }
        }
        "antenna" => {
            line(&mut pm, c, 44.0, c, 78.0, 6.8);
            if let Some(p) = circle_path(c, 42.0, 6.5) {
                fill_path(&mut pm, &p);
            }
            for r in [18.0, 30.0] {
                if let Some(p) = arc_path(c, 42.0, r, -42.0, 42.0) {
                    stroke_path(&mut pm, &p, 6.0);
                }
                if let Some(p) = arc_path(c, 42.0, r, 138.0, 222.0) {
                    stroke_path(&mut pm, &p, 6.0);
                }
            }
        }
        "airplane" => {
            let mut pb = PathBuilder::new();
            // Crisp diagonal/vertical iOS airplane silhouette
            pb.move_to(c, 12.0);
            pb.cubic_to(c + 5.0, 12.0, c + 6.0, 20.0, c + 6.0, 26.0);
            pb.line_to(c + 6.0, 40.0);
            pb.line_to(82.0, 56.0);
            pb.line_to(82.0, 64.0);
            pb.line_to(c + 6.0, 54.0);
            pb.line_to(c + 5.0, 70.0);
            pb.line_to(62.0, 79.0);
            pb.line_to(62.0, 84.0);
            pb.line_to(c, 80.0);
            pb.line_to(34.0, 84.0);
            pb.line_to(34.0, 79.0);
            pb.line_to(c - 5.0, 70.0);
            pb.line_to(c - 6.0, 54.0);
            pb.line_to(14.0, 64.0);
            pb.line_to(14.0, 56.0);
            pb.line_to(c - 6.0, 40.0);
            pb.line_to(c - 6.0, 26.0);
            pb.cubic_to(c - 6.0, 20.0, c - 5.0, 12.0, c, 12.0);
            pb.close();
            if let Some(p) = pb.finish() {
                fill_path(&mut pm, &p);
            }
        }
        "wifi" | "wifi-off" => {
            if let Some(p) = circle_path(c, 72.0, 6.2) {
                fill_path(&mut pm, &p);
            }
            for r in [18.0, 32.0, 46.0] {
                if let Some(p) = arc_path(c, 72.0, r, 224.0, 316.0) {
                    stroke_path(&mut pm, &p, 6.6);
                }
            }
            if name == "wifi-off" {
                line(&mut pm, 20.0, 20.0, 76.0, 76.0, 7.0);
            }
        }
        "bluetooth" => {
            let mut pb = PathBuilder::new();
            pb.move_to(30.0, 31.0);
            pb.line_to(65.0, 63.0);
            pb.line_to(c, 80.0);
            pb.line_to(c, 16.0);
            pb.line_to(65.0, 33.0);
            pb.line_to(30.0, 65.0);
            if let Some(p) = pb.finish() {
                stroke_path(&mut pm, &p, 6.6);
            }
        }
        "hotspot" => {
            if let Some(p) = rounded_rect(14.0, 34.0, 44.0, 28.0, 14.0) {
                stroke_path(&mut pm, &p, 6.2);
            }
            if let Some(p) = rounded_rect(38.0, 34.0, 44.0, 28.0, 14.0) {
                stroke_path(&mut pm, &p, 6.2);
            }
        }
        "airdrop" => {
            if let Some(p) = circle_path(c, 50.0, 6.5) {
                fill_path(&mut pm, &p);
            }
            for r in [17.0, 28.0, 39.0] {
                if let Some(p) = arc_path(c, 50.0, r, 130.0, 410.0) {
                    stroke_path(&mut pm, &p, 5.6);
                }
            }
        }
        "shield" => {
            let mut pb = PathBuilder::new();
            pb.move_to(c, 13.0);
            pb.line_to(76.0, 24.0);
            pb.line_to(74.0, 50.0);
            pb.cubic_to(72.0, 67.0, 60.0, 77.0, c, 84.0);
            pb.cubic_to(36.0, 77.0, 24.0, 67.0, 22.0, 50.0);
            pb.line_to(20.0, 24.0);
            pb.close();
            if let Some(p) = pb.finish() {
                stroke_path(&mut pm, &p, 6.2);
            }
            let mut cb = PathBuilder::new();
            cb.move_to(35.0, 49.0);
            cb.line_to(45.0, 59.0);
            cb.line_to(63.0, 39.0);
            if let Some(p) = cb.finish() {
                stroke_path(&mut pm, &p, 6.2);
            }
        }
        "rotation-lock" => {
            if let Some(p) = arc_path(c, c, 32.0, 30.0, 300.0) {
                stroke_path(&mut pm, &p, 6.0);
            }
            // Arrow head
            let mut ab = PathBuilder::new();
            ab.move_to(56.0, 14.0);
            ab.line_to(68.0, 22.0);
            ab.line_to(56.0, 30.0);
            if let Some(p) = ab.finish() {
                stroke_path(&mut pm, &p, 5.5);
            }
            // Center padlock
            if let Some(p) = rounded_rect(35.0, 44.0, 26.0, 20.0, 5.0) {
                fill_path(&mut pm, &p);
            }
            if let Some(p) = arc_path(c, 44.0, 8.5, 180.0, 360.0) {
                stroke_path(&mut pm, &p, 5.0);
            }
        }
        "mirror" => {
            if let Some(p) = rounded_rect(14.0, 20.0, 48.0, 36.0, 8.0) {
                stroke_path(&mut pm, &p, 6.0);
            }
            if let Some(p) = rounded_rect(34.0, 40.0, 48.0, 36.0, 8.0) {
                stroke_path(&mut pm, &p, 6.0);
            }
        }
        "moon" => {
            let mut pb = PathBuilder::new();
            // Crisp crescent moon using two smooth cubic arcs
            pb.move_to(58.0, 15.0);
            pb.cubic_to(35.0, 16.0, 18.0, 33.0, 18.0, 54.0);
            pb.cubic_to(18.0, 74.0, 35.0, 84.0, 55.0, 82.0);
            pb.cubic_to(69.0, 80.5, 79.0, 72.0, 82.0, 62.0);
            pb.cubic_to(71.0, 66.0, 56.0, 62.0, 49.0, 49.0);
            pb.cubic_to(43.0, 38.0, 46.0, 24.0, 58.0, 15.0);
            pb.close();
            if let Some(p) = pb.finish() {
                fill_path(&mut pm, &p);
            }
        }
        "person" => {
            if let Some(p) = circle_path(c, 30.0, 15.0) {
                fill_path(&mut pm, &p);
            }
            let mut pb = PathBuilder::new();
            pb.move_to(18.0, 78.0);
            pb.cubic_to(18.0, 58.0, 30.0, 50.0, c, 50.0);
            pb.cubic_to(66.0, 50.0, 78.0, 58.0, 78.0, 78.0);
            pb.close();
            if let Some(p) = pb.finish() {
                fill_path(&mut pm, &p);
            }
        }
        "briefcase" => {
            if let Some(p) = rounded_rect(14.0, 30.0, 68.0, 48.0, 10.0) {
                stroke_path(&mut pm, &p, 6.2);
            }
            if let Some(p) = rounded_rect(35.0, 18.0, 26.0, 14.0, 5.0) {
                stroke_path(&mut pm, &p, 6.0);
            }
            line(&mut pm, 16.0, 51.0, 80.0, 51.0, 5.2);
        }
        "bed" => {
            line(&mut pm, 12.0, 72.0, 12.0, 30.0, 6.5);
            line(&mut pm, 12.0, 58.0, 84.0, 58.0, 6.5);
            line(&mut pm, 84.0, 58.0, 84.0, 72.0, 6.5);
            if let Some(p) = circle_path(28.0, 44.0, 8.5) {
                fill_path(&mut pm, &p);
            }
            if let Some(p) = rounded_rect(42.0, 39.0, 40.0, 18.0, 6.0) {
                fill_path(&mut pm, &p);
            }
        }
        "sun" => {
            if let Some(p) = circle_path(c, c, 15.0) {
                fill_path(&mut pm, &p);
            }
            for i in 0..8 {
                let a = i as f32 * PI * 0.25;
                let x0 = c + 24.0 * a.cos();
                let y0 = c + 24.0 * a.sin();
                let x1 = c + 35.0 * a.cos();
                let y1 = c + 35.0 * a.sin();
                line(&mut pm, x0, y0, x1, y1, 6.8);
            }
        }
        "speaker" | "speaker-0" | "speaker-1" | "speaker-2" | "speaker-3" => {
            let mut pb = PathBuilder::new();
            pb.move_to(16.0, 38.0);
            pb.line_to(30.0, 38.0);
            pb.line_to(48.0, 22.0);
            pb.line_to(48.0, 74.0);
            pb.line_to(30.0, 58.0);
            pb.line_to(16.0, 58.0);
            pb.close();
            if let Some(p) = pb.finish() {
                fill_path(&mut pm, &p);
            }
            let waves = match name {
                "speaker-0" => 0,
                "speaker-1" => 1,
                "speaker-2" | "speaker" => 2,
                _ => 3,
            };
            if waves == 0 {
                line(&mut pm, 60.0, 39.0, 76.0, 57.0, 6.2);
                line(&mut pm, 76.0, 39.0, 60.0, 57.0, 6.2);
            } else {
                for i in 0..waves {
                    let r = 13.0 + i as f32 * 10.5;
                    if let Some(p) = arc_path(47.0, c, r, -42.0, 42.0) {
                        stroke_path(&mut pm, &p, 5.8);
                    }
                }
            }
        }
        "flashlight" => {
            let mut head = PathBuilder::new();
            head.move_to(32.0, 14.0);
            head.line_to(64.0, 14.0);
            head.line_to(64.0, 26.0);
            head.line_to(56.0, 38.0);
            head.line_to(56.0, 82.0);
            head.line_to(40.0, 82.0);
            head.line_to(40.0, 38.0);
            head.line_to(32.0, 26.0);
            head.close();
            if let Some(p) = head.finish() {
                stroke_path(&mut pm, &p, 5.8);
            }
            line(&mut pm, 34.0, 25.0, 62.0, 25.0, 5.5);
            if let Some(p) = rounded_rect(44.0, 47.0, 8.0, 14.0, 4.0) {
                fill_path(&mut pm, &p);
            }
        }
        "timer" => {
            if let Some(p) = circle_path(c, 52.0, 30.0) {
                stroke_path(&mut pm, &p, 6.2);
            }
            line(&mut pm, 40.0, 14.0, 56.0, 14.0, 6.2);
            line(&mut pm, c, 14.0, c, 22.0, 6.2);
            line(&mut pm, c, 52.0, 61.0, 38.0, 6.2);
            line(&mut pm, 70.0, 25.0, 77.0, 31.0, 5.5);
        }
        "calculator" => {
            if let Some(p) = rounded_rect(20.0, 12.0, 56.0, 72.0, 12.0) {
                stroke_path(&mut pm, &p, 6.0);
            }
            if let Some(p) = rounded_rect(30.0, 22.0, 36.0, 16.0, 4.0) {
                fill_path(&mut pm, &p);
            }
            for row in 0..3 {
                for col in 0..3 {
                    let cx = 34.0 + col as f32 * 14.0;
                    let cy = 50.0 + row as f32 * 12.0;
                    if let Some(p) = circle_path(cx, cy, 4.0) {
                        fill_path(&mut pm, &p);
                    }
                }
            }
        }
        "camera" => {
            if let Some(p) = rounded_rect(12.0, 28.0, 72.0, 48.0, 11.0) {
                stroke_path(&mut pm, &p, 6.0);
            }
            let mut bump = PathBuilder::new();
            bump.move_to(34.0, 28.0);
            bump.line_to(39.0, 18.0);
            bump.line_to(57.0, 18.0);
            bump.line_to(62.0, 28.0);
            if let Some(p) = bump.finish() {
                stroke_path(&mut pm, &p, 5.8);
            }
            if let Some(p) = circle_path(c, 52.0, 13.5) {
                stroke_path(&mut pm, &p, 5.8);
            }
        }
        "contrast" => {
            if let Some(p) = circle_path(c, c, 32.0) {
                stroke_path(&mut pm, &p, 6.2);
            }
            let mut half = PathBuilder::new();
            half.move_to(c, 16.0);
            for i in 0..=24 {
                let a = -PI * 0.5 + PI * (i as f32 / 24.0);
                half.line_to(c + 31.0 * a.cos(), c + 31.0 * a.sin());
            }
            half.close();
            if let Some(p) = half.finish() {
                fill_path(&mut pm, &p);
            }
        }
        "battery" => {
            if let Some(p) = rounded_rect(12.0, 28.0, 64.0, 40.0, 9.0) {
                stroke_path(&mut pm, &p, 6.0);
            }
            if let Some(p) = rounded_rect(20.0, 36.0, 42.0, 24.0, 4.5) {
                fill_path(&mut pm, &p);
            }
            if let Some(p) = rounded_rect(80.0, 40.0, 6.0, 16.0, 3.0) {
                fill_path(&mut pm, &p);
            }
        }
        "cup" => {
            if let Some(p) = rounded_rect(20.0, 30.0, 46.0, 42.0, 8.0) {
                stroke_path(&mut pm, &p, 6.0);
            }
            if let Some(p) = arc_path(66.0, 50.0, 12.0, -90.0, 90.0) {
                stroke_path(&mut pm, &p, 6.0);
            }
            line(&mut pm, 16.0, 78.0, 70.0, 78.0, 6.0);
            for sx in [34.0, 50.0] {
                line(&mut pm, sx, 16.0, sx, 22.0, 5.2);
            }
        }
        "power" => {
            if let Some(p) = arc_path(c, 50.0, 28.0, -52.0, 232.0) {
                stroke_path(&mut pm, &p, 7.0);
            }
            line(&mut pm, c, 15.0, c, 46.0, 7.0);
        }
        "plus" => {
            line(&mut pm, c, 20.0, c, 76.0, 7.2);
            line(&mut pm, 20.0, c, 76.0, c, 7.2);
        }
        "sparkle" => {
            let mut pb = PathBuilder::new();
            pb.move_to(c, 12.0);
            pb.quad_to(c + 4.0, c - 4.0, 84.0, c);
            pb.quad_to(c + 4.0, c + 4.0, c, 84.0);
            pb.quad_to(c - 4.0, c + 4.0, 12.0, c);
            pb.quad_to(c - 4.0, c - 4.0, c, 12.0);
            pb.close();
            if let Some(p) = pb.finish() {
                fill_path(&mut pm, &p);
            }
        }
        "layers" => {
            for dy in [-14.0, 0.0, 14.0] {
                let mut pb = PathBuilder::new();
                pb.move_to(c, 34.0 + dy);
                pb.line_to(78.0, 48.0 + dy);
                pb.line_to(c, 62.0 + dy);
                pb.line_to(18.0, 48.0 + dy);
                pb.close();
                if let Some(p) = pb.finish() {
                    if dy < -5.0 {
                        fill_path(&mut pm, &p);
                    } else {
                        stroke_path(&mut pm, &p, 5.2);
                    }
                }
            }
        }
        "cpu" => {
            if let Some(p) = rounded_rect(26.0, 26.0, 44.0, 44.0, 8.0) {
                stroke_path(&mut pm, &p, 6.0);
            }
            if let Some(p) = rounded_rect(38.0, 38.0, 20.0, 20.0, 4.0) {
                fill_path(&mut pm, &p);
            }
            for o in [36.0, c, 60.0] {
                line(&mut pm, o, 14.0, o, 24.0, 5.5);
                line(&mut pm, o, 72.0, o, 82.0, 5.5);
                line(&mut pm, 14.0, o, 24.0, o, 5.5);
                line(&mut pm, 72.0, o, 82.0, o, 5.5);
            }
        }
        "memory" => {
            if let Some(p) = rounded_rect(12.0, 28.0, 72.0, 36.0, 7.0) {
                stroke_path(&mut pm, &p, 6.0);
            }
            for x in [24.0, 42.0, 60.0] {
                if let Some(p) = rounded_rect(x, 38.0, 12.0, 16.0, 3.0) {
                    fill_path(&mut pm, &p);
                }
                line(&mut pm, x + 6.0, 64.0, x + 6.0, 76.0, 5.5);
            }
        }
        "thermo" => {
            if let Some(p) = rounded_rect(40.0, 14.0, 16.0, 44.0, 8.0) {
                stroke_path(&mut pm, &p, 5.8);
            }
            if let Some(p) = circle_path(c, 68.0, 15.0) {
                fill_path(&mut pm, &p);
            }
            line(&mut pm, c, 32.0, c, 64.0, 6.5);
        }
        "play" => {
            let mut pb = PathBuilder::new();
            pb.move_to(28.0, 18.0);
            pb.cubic_to(28.0, 14.0, 32.0, 12.0, 36.0, 14.0);
            pb.line_to(76.0, 44.0);
            pb.cubic_to(80.0, 46.5, 80.0, 49.5, 76.0, 52.0);
            pb.line_to(36.0, 82.0);
            pb.cubic_to(32.0, 84.0, 28.0, 82.0, 28.0, 78.0);
            pb.close();
            if let Some(p) = pb.finish() {
                fill_path(&mut pm, &p);
            }
        }
        "pause" => {
            if let Some(p) = rounded_rect(24.0, 18.0, 17.0, 60.0, 6.0) {
                fill_path(&mut pm, &p);
            }
            if let Some(p) = rounded_rect(55.0, 18.0, 17.0, 60.0, 6.0) {
                fill_path(&mut pm, &p);
            }
        }
        "next" => {
            for x in [16.0, 48.0] {
                let mut pb = PathBuilder::new();
                pb.move_to(x, 26.0);
                pb.line_to(x + 30.0, c);
                pb.line_to(x, 70.0);
                pb.close();
                if let Some(p) = pb.finish() {
                    fill_path(&mut pm, &p);
                }
            }
        }
        "prev" => {
            for x in [80.0, 48.0] {
                let mut pb = PathBuilder::new();
                pb.move_to(x, 26.0);
                pb.line_to(x - 30.0, c);
                pb.line_to(x, 70.0);
                pb.close();
                if let Some(p) = pb.finish() {
                    fill_path(&mut pm, &p);
                }
            }
        }
        "chevron-right" => {
            let mut pb = PathBuilder::new();
            pb.move_to(36.0, 22.0);
            pb.line_to(62.0, c);
            pb.line_to(36.0, 74.0);
            if let Some(p) = pb.finish() {
                stroke_path(&mut pm, &p, 7.5);
            }
        }
        "lock" => {
            if let Some(p) = rounded_rect(22.0, 42.0, 52.0, 40.0, 9.0) {
                fill_path(&mut pm, &p);
            }
            if let Some(p) = arc_path(c, 42.0, 16.0, 180.0, 360.0) {
                stroke_path(&mut pm, &p, 7.5);
            }
        }
        "reboot" => {
            if let Some(p) = arc_path(c, c, 28.0, 35.0, 315.0) {
                stroke_path(&mut pm, &p, 6.8);
            }
            let mut ab = PathBuilder::new();
            ab.move_to(60.0, 16.0);
            ab.line_to(74.0, 26.0);
            ab.line_to(58.0, 36.0);
            if let Some(p) = ab.finish() {
                stroke_path(&mut pm, &p, 6.2);
            }
        }
        "sleep" => {
            line(&mut pm, 24.0, 34.0, 48.0, 34.0, 6.2);
            line(&mut pm, 48.0, 34.0, 24.0, 58.0, 6.2);
            line(&mut pm, 24.0, 58.0, 48.0, 58.0, 6.2);
            line(&mut pm, 54.0, 20.0, 74.0, 20.0, 5.5);
            line(&mut pm, 74.0, 20.0, 54.0, 38.0, 5.5);
            line(&mut pm, 54.0, 38.0, 74.0, 38.0, 5.5);
        }
        "check" => {
            let mut pb = PathBuilder::new();
            pb.move_to(20.0, 50.0);
            pb.line_to(40.0, 70.0);
            pb.line_to(78.0, 28.0);
            if let Some(p) = pb.finish() {
                stroke_path(&mut pm, &p, 8.2);
            }
        }
        "close" => {
            line(&mut pm, 26.0, 26.0, 70.0, 70.0, 7.6);
            line(&mut pm, 70.0, 26.0, 26.0, 70.0, 7.6);
        }
        "bolt" => {
            let mut pb = PathBuilder::new();
            pb.move_to(56.0, 10.0);
            pb.line_to(24.0, 52.0);
            pb.line_to(47.0, 52.0);
            pb.line_to(39.0, 86.0);
            pb.line_to(72.0, 42.0);
            pb.line_to(49.0, 42.0);
            pb.close();
            if let Some(p) = pb.finish() {
                fill_path(&mut pm, &p);
            }
        }
        "globe" | _ => {
            if let Some(p) = circle_path(c, c, 32.0) {
                stroke_path(&mut pm, &p, 5.8);
            }
            line(&mut pm, 16.0, c, 80.0, c, 5.0);
            let mut pb = PathBuilder::new();
            pb.move_to(c, 16.0);
            pb.cubic_to(32.0, 30.0, 32.0, 66.0, c, 80.0);
            pb.cubic_to(64.0, 66.0, 64.0, 30.0, c, 16.0);
            if let Some(p) = pb.finish() {
                stroke_path(&mut pm, &p, 5.0);
            }
        }
    }
    pm
}
