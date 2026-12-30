use crate::config::{Config, ControlConfig, ControlKind, LayoutMode, PanelAnchor};
use crate::state::{AppState, ExpandedCard};

#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px <= self.x + self.w && py <= self.y + self.h
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn inset(&self, pad: f32) -> Self {
        Self {
            x: self.x + pad,
            y: self.y + pad,
            w: (self.w - pad * 2.0).max(0.0),
            h: (self.h - pad * 2.0).max(0.0),
        }
    }

    pub fn scaled_around_center(&self, sx: f32, sy: f32) -> Self {
        let (cx, cy) = self.center();
        let w = self.w * sx;
        let h = self.h * sy;
        Self {
            x: cx - w * 0.5,
            y: cy - h * 0.5,
            w,
            h,
        }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            x: self.x + (other.x - self.x) * t,
            y: self.y + (other.y - self.y) * t,
            w: self.w + (other.w - self.w) * t,
            h: self.h + (other.h - self.h) * t,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TileLayout {
    pub control: ControlConfig,
    pub rect: Rect,
    pub page: usize,
}

#[derive(Debug, Clone)]
pub struct RailItem {
    pub page: usize,
    pub icon: String,
    pub rect: Rect,
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub scale: f32,
    pub is_phone: bool,
    pub panel: Rect,
    pub content_clip: Rect,
    pub status_rect: Rect,
    pub add_btn: Option<Rect>,
    pub power_btn: Option<Rect>,
    pub tile_unit: f32,
    pub gap: f32,
    pub page_height: f32,
    pub tiles: Vec<TileLayout>,
    pub rail: Vec<RailItem>,
    pub expanded_sheet: Rect,
    pub expanded_close_btn: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitTarget {
    Outside,
    AddButton,
    PowerButton,
    RailPage(usize),
    Control(String),
    ConnectivitySub(ConnItem),
    ConnectivityExpand,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaExpand,
    MediaScrubber,
    FocusOption(String),
    PowerOption(PowerAction),
    ExpandedBackdrop,
    ExpandedClose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnItem {
    Airplane,
    Hotspot,
    Wifi,
    Bluetooth,
    AirDrop,
    Vpn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Lock,
    Suspend,
    Reboot,
    PowerOff,
}

pub fn compute_layout(config: &Config, viewport_w: f32, viewport_h: f32, scale: f32) -> Layout {
    let s = scale.max(0.5);
    let cols = config.layout.columns.clamp(2, 6);
    let logical_w = viewport_w / s;
    let logical_h = viewport_h / s;
    let is_phone = match config.layout.mode {
        LayoutMode::Phone => true,
        LayoutMode::Desktop => false,
        LayoutMode::Auto => logical_w <= 600.0,
    };

    let side_margin = (if is_phone { 18.0 } else { config.layout.side_margin }) * s;
    let bar_clearance = if config.status_bar.enabled {
        config.status_bar.height as f32 * s
    } else {
        0.0
    };
    let top_margin = (if is_phone { 12.0 } else { config.layout.top_margin }) * s + bar_clearance;
    let gap = config.layout.tile_gap * s;
    let rail_w = if config.layout.show_page_rail && config.pages.len() > 1 {
        34.0 * s
    } else {
        0.0
    };

    let target_panel_w = if is_phone || config.layout.anchor == PanelAnchor::Fullscreen {
        (viewport_w - side_margin * 2.0).max(260.0 * s)
    } else {
        (config.layout.panel_width * s).min(viewport_w - side_margin * 2.0)
    };

    let grid_w = (target_panel_w - rail_w - if rail_w > 0.0 { 10.0 * s } else { 0.0 }).max(180.0 * s);
    let tile_unit = (grid_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32;

    let status_h = if config.layout.show_status_bar {
        42.0 * s
    } else {
        0.0
    };

    // Place tiles on each page using explicit (col, row) first, then first-fit packing
    let mut all_tiles = Vec::new();
    let mut max_rows = 4usize;

    for (p_idx, page) in config.pages.iter().enumerate() {
        let mut occupied: Vec<(usize, usize)> = Vec::new();
        let mut placed = Vec::with_capacity(page.controls.len());

        for ctrl in &page.controls {
            let cw = ctrl.width.clamp(1, cols);
            let ch = ctrl.height.clamp(1, 4);
            let (col, row) = if let (Some(c), Some(r)) = (ctrl.col, ctrl.row) {
                let c = c.min(cols.saturating_sub(cw));
                (c, r)
            } else {
                find_free_slot(&occupied, cols, cw, ch)
            };
            for dy in 0..ch {
                for dx in 0..cw {
                    occupied.push((col + dx, row + dy));
                }
            }
            max_rows = max_rows.max(row + ch);
            placed.push((ctrl.clone(), col, row, cw, ch));
        }

        for (ctrl, col, row, cw, ch) in placed {
            let x = col as f32 * (tile_unit + gap);
            let y = row as f32 * (tile_unit + gap);
            let w = cw as f32 * tile_unit + (cw - 1) as f32 * gap;
            let h = ch as f32 * tile_unit + (ch - 1) as f32 * gap;
            all_tiles.push(TileLayout {
                control: ctrl,
                rect: Rect::new(x, y, w, h),
                page: p_idx,
            });
        }
    }

    let natural_grid_h = max_rows as f32 * tile_unit + (max_rows.saturating_sub(1) as f32) * gap;
    let panel_pad_v = 12.0 * s;
    let panel_h = (status_h + natural_grid_h + panel_pad_v * 2.0)
        .min(viewport_h - top_margin - 18.0 * s);

    let panel_x = match if is_phone {
        PanelAnchor::TopCenter
    } else {
        config.layout.anchor
    } {
        PanelAnchor::TopLeft => side_margin,
        PanelAnchor::TopCenter | PanelAnchor::Fullscreen => (viewport_w - target_panel_w) * 0.5,
        PanelAnchor::TopRight => viewport_w - target_panel_w - side_margin,
    };
    let panel_y = if is_phone {
        let avail_h = viewport_h - bar_clearance - 30.0 * s;
        bar_clearance + ((avail_h - panel_h) * 0.42).max(10.0 * s)
    } else {
        top_margin
    };
    let panel = Rect::new(panel_x, panel_y, target_panel_w, panel_h);

    let grid_x = panel.x;
    let grid_y = panel.y + status_h + 10.0 * s;
    let grid_visible_h = (panel.h - status_h - 16.0 * s).max(tile_unit * 2.0);
    let page_height = natural_grid_h + 52.0 * s;

    // Offset tiles into screen space relative to page 0 origin
    for t in &mut all_tiles {
        t.rect.x += grid_x;
        t.rect.y += grid_y + t.page as f32 * page_height;
    }

    let status_rect = Rect::new(panel.x, panel.y, grid_w, status_h);
    let btn_size = 34.0 * s;
    let add_btn = if config.layout.show_add_button && config.layout.show_status_bar {
        Some(Rect::new(panel.x, panel.y + (status_h - btn_size) * 0.5, btn_size, btn_size))
    } else {
        None
    };
    let power_btn = if config.layout.show_power_button && config.layout.show_status_bar {
        Some(Rect::new(
            panel.x + grid_w - btn_size,
            panel.y + (status_h - btn_size) * 0.5,
            btn_size,
            btn_size,
        ))
    } else {
        None
    };

    // Right-edge page rail icons (Heart, Music, Sliders, Antenna...)
    let mut rail = Vec::new();
    if rail_w > 0.0 {
        let item_h = 34.0 * s;
        let rail_gap = 8.0 * s;
        let total_rail_h = config.pages.len() as f32 * item_h
            + config.pages.len().saturating_sub(1) as f32 * rail_gap;
        let rail_x = panel.x + grid_w + 10.0 * s;
        let rail_y = grid_y + ((grid_visible_h * 0.5 - total_rail_h * 0.5).max(8.0 * s));
        for (idx, p) in config.pages.iter().enumerate() {
            rail.push(RailItem {
                page: idx,
                icon: p.icon.clone(),
                rect: Rect::new(rail_x, rail_y + idx as f32 * (item_h + rail_gap), rail_w, item_h),
            });
        }
    }

    // Expanded sheet target rect (centered over the grid area, iOS 27 morph card!)
    let sheet_w = (grid_w * 0.96).min(368.0 * s);
    let sheet_h = (grid_visible_h * 0.88).clamp(280.0 * s, 440.0 * s);
    let expanded_sheet = Rect::new(
        grid_x + (grid_w - sheet_w) * 0.5,
        grid_y + (grid_visible_h - sheet_h) * 0.42,
        sheet_w,
        sheet_h,
    );
    let close_sz = 30.0 * s;
    let expanded_close_btn = Rect::new(
        expanded_sheet.x + expanded_sheet.w - close_sz - 14.0 * s,
        expanded_sheet.y + 14.0 * s,
        close_sz,
        close_sz,
    );

    let _ = logical_h;
    Layout {
        viewport_w,
        viewport_h,
        scale: s,
        is_phone,
        panel,
        content_clip: Rect::new(grid_x - 24.0 * s, grid_y - 14.0 * s, grid_w + 48.0 * s, grid_visible_h + 28.0 * s),
        status_rect,
        add_btn,
        power_btn,
        tile_unit,
        gap,
        page_height,
        tiles: all_tiles,
        rail,
        expanded_sheet,
        expanded_close_btn,
    }
}

fn find_free_slot(occupied: &[(usize, usize)], cols: usize, cw: usize, ch: usize) -> (usize, usize) {
    for row in 0..32 {
        for col in 0..=cols.saturating_sub(cw) {
            let mut free = true;
            for dy in 0..ch {
                for dx in 0..cw {
                    if occupied.contains(&(col + dx, row + dy)) {
                        free = false;
                        break;
                    }
                }
                if !free {
                    break;
                }
            }
            if free {
                return (col, row);
            }
        }
    }
    (0, 0)
}

/// Connectivity sub-button rects inside a 2x2 Connectivity card.
pub fn connectivity_sub_rects(card: Rect, s: f32) -> [(ConnItem, Rect); 4] {
    let pad = 12.0 * s;
    let inner = card.inset(pad);
    let g = 10.0 * s;
    let sz = ((inner.w - g) * 0.5).min((inner.h - g) * 0.5);
    let ox = inner.x + (inner.w - (sz * 2.0 + g)) * 0.5;
    let oy = inner.y + (inner.h - (sz * 2.0 + g)) * 0.5;
    [
        (ConnItem::Airplane, Rect::new(ox, oy, sz, sz)),
        (ConnItem::Hotspot, Rect::new(ox + sz + g, oy, sz, sz)),
        (ConnItem::Wifi, Rect::new(ox, oy + sz + g, sz, sz)),
        (ConnItem::Bluetooth, Rect::new(ox + sz + g, oy + sz + g, sz, sz)),
    ]
}

/// Expanded connectivity row rects (6 rows inside `sheet`).
pub fn expanded_connectivity_rows(sheet: Rect, s: f32) -> [(ConnItem, Rect); 6] {
    let items = [
        ConnItem::Airplane,
        ConnItem::Hotspot,
        ConnItem::Wifi,
        ConnItem::Bluetooth,
        ConnItem::AirDrop,
        ConnItem::Vpn,
    ];
    let top = sheet.y + 58.0 * s;
    let pad_x = 16.0 * s;
    let avail_h = (sheet.h - 74.0 * s).max(180.0 * s);
    let row_gap = 8.0 * s;
    let row_h = (avail_h - row_gap * 5.0) / 6.0;
    let row_w = sheet.w - pad_x * 2.0;
    let mut out = [(ConnItem::Airplane, Rect::default()); 6];
    for (i, item) in items.iter().enumerate() {
        out[i] = (
            *item,
            Rect::new(sheet.x + pad_x, top + i as f32 * (row_h + row_gap), row_w, row_h),
        );
    }
    out
}

/// Media transport rects `(prev, play_pause, next, scrubber)` inside a collapsed or wide Media card.
pub fn media_transport_rects(card: Rect, s: f32) -> (Rect, Rect, Rect, Rect) {
    let wide = card.w > card.h * 1.45;
    let btn_sz = if wide { 44.0 * s } else { 32.0 * s };
    let y = if wide {
        card.y + card.h - btn_sz - 14.0 * s
    } else {
        card.y + card.h - btn_sz - 13.0 * s
    };
    let cx = card.x + card.w * 0.5;
    let spacing = if wide { 62.0 * s } else { (card.w * 0.29).max(34.0 * s) };
    let prev = Rect::new(cx - spacing - btn_sz * 0.5, y, btn_sz, btn_sz);
    let play = Rect::new(cx - btn_sz * 0.5, y, btn_sz, btn_sz);
    let next = Rect::new(cx + spacing - btn_sz * 0.5, y, btn_sz, btn_sz);
    let scrub_y = y - if wide { 22.0 * s } else { 14.0 * s };
    let scrub = Rect::new(card.x + 16.0 * s, scrub_y, card.w - 32.0 * s, 10.0 * s);
    (prev, play, next, scrub)
}

pub fn expanded_focus_rows(sheet: Rect, count: usize, s: f32) -> Vec<Rect> {
    let n = count.max(1);
    let top = sheet.y + 62.0 * s;
    let pad_x = 16.0 * s;
    let row_gap = 10.0 * s;
    let row_h = ((sheet.h - 82.0 * s) - row_gap * (n.saturating_sub(1) as f32)) / n as f32;
    let row_h = row_h.min(68.0 * s);
    (0..n)
        .map(|i| {
            Rect::new(
                sheet.x + pad_x,
                top + i as f32 * (row_h + row_gap),
                sheet.w - pad_x * 2.0,
                row_h,
            )
        })
        .collect()
}

pub fn expanded_power_rows(sheet: Rect, s: f32) -> [(PowerAction, Rect); 4] {
    let actions = [
        PowerAction::Lock,
        PowerAction::Suspend,
        PowerAction::Reboot,
        PowerAction::PowerOff,
    ];
    let top = sheet.y + 64.0 * s;
    let pad_x = 16.0 * s;
    let row_gap = 12.0 * s;
    let row_h = ((sheet.h - 86.0 * s) - row_gap * 3.0) / 4.0;
    let mut out = [(PowerAction::Lock, Rect::default()); 4];
    for (i, a) in actions.iter().enumerate() {
        out[i] = (
            *a,
            Rect::new(sheet.x + pad_x, top + i as f32 * (row_h + row_gap), sheet.w - pad_x * 2.0, row_h),
        );
    }
    out
}

/// Unified hit-test against active page, header controls, right-edge rail, and expanded morph sheet.
pub fn hit_test(layout: &Layout, config: &Config, state: &AppState, px: f32, py: f32) -> HitTarget {
    if let Some(exp) = state.expanded {
        if layout.expanded_close_btn.contains(px, py) {
            return HitTarget::ExpandedClose;
        }
        if !layout.expanded_sheet.contains(px, py) {
            return HitTarget::ExpandedBackdrop;
        }
        match exp {
            ExpandedCard::Connectivity => {
                for (item, r) in expanded_connectivity_rows(layout.expanded_sheet, layout.scale) {
                    if r.contains(px, py) {
                        return HitTarget::ConnectivitySub(item);
                    }
                }
            }
            ExpandedCard::Media => {
                let (prev, play, next, scrub) =
                    media_transport_rects(layout.expanded_sheet, layout.scale);
                if prev.contains(px, py) {
                    return HitTarget::MediaPrev;
                }
                if play.contains(px, py) {
                    return HitTarget::MediaPlayPause;
                }
                if next.contains(px, py) {
                    return HitTarget::MediaNext;
                }
                if scrub.inset(-8.0 * layout.scale).contains(px, py) {
                    return HitTarget::MediaScrubber;
                }
            }
            ExpandedCard::Focus => {
                let rows = expanded_focus_rows(
                    layout.expanded_sheet,
                    config.focus_modes.len(),
                    layout.scale,
                );
                for (mode, r) in config.focus_modes.iter().zip(rows.into_iter()) {
                    if r.contains(px, py) {
                        return HitTarget::FocusOption(mode.id.clone());
                    }
                }
            }
            ExpandedCard::Power => {
                for (action, r) in expanded_power_rows(layout.expanded_sheet, layout.scale) {
                    if r.contains(px, py) {
                        return HitTarget::PowerOption(action);
                    }
                }
            }
        }
        return HitTarget::ExpandedBackdrop;
    }

    if let Some(r) = layout.add_btn {
        if r.contains(px, py) {
            return HitTarget::AddButton;
        }
    }
    if let Some(r) = layout.power_btn {
        if r.contains(px, py) {
            return HitTarget::PowerButton;
        }
    }
    for item in &layout.rail {
        if item.rect.inset(-3.0 * layout.scale).contains(px, py) {
            return HitTarget::RailPage(item.page);
        }
    }

    let scroll_y = state.page_spring.value * layout.page_height;
    for tile in &layout.tiles {
        let mut r = tile.rect;
        r.y -= scroll_y;
        if !r.contains(px, py) {
            continue;
        }
        match tile.control.kind {
            ControlKind::Connectivity => {
                for (item, sr) in connectivity_sub_rects(r, layout.scale) {
                    if sr.contains(px, py) {
                        return HitTarget::ConnectivitySub(item);
                    }
                }
                return HitTarget::ConnectivityExpand;
            }
            ControlKind::Media => {
                let (prev, play, next, scrub) = media_transport_rects(r, layout.scale);
                if prev.contains(px, py) {
                    return HitTarget::MediaPrev;
                }
                if play.contains(px, py) {
                    return HitTarget::MediaPlayPause;
                }
                if next.contains(px, py) {
                    return HitTarget::MediaNext;
                }
                if r.w > r.h * 1.45 && scrub.inset(-8.0 * layout.scale).contains(px, py) {
                    return HitTarget::MediaScrubber;
                }
                return HitTarget::MediaExpand;
            }
            _ => return HitTarget::Control(tile.control.id.clone()),
        }
    }

    HitTarget::Outside
}

/// Find the current scrolled screen-space rect for a control by ID.
pub fn control_rect(layout: &Layout, state: &AppState, id: &str) -> Option<(Rect, ControlConfig)> {
    let scroll_y = state.page_spring.value * layout.page_height;
    layout.tiles.iter().find(|t| t.control.id == id).map(|t| {
        let mut r = t.rect;
        r.y -= scroll_y;
        (r, t.control.clone())
    })
}
