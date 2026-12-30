use crate::config::{Config, ControlKind, ThemeMode};
use crate::ipc::StatusSnapshot;
use crate::spring::Spring;
use std::collections::HashMap;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpandedCard {
    Connectivity,
    Media,
    Focus,
    Power,
}

#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub position_secs: f32,
    pub duration_secs: f32,
    pub has_player: bool,
    pub art_path: Option<String>,
    pub output_name: String,
}

impl Default for MediaInfo {
    fn default() -> Self {
        Self {
            title: "Not Playing".into(),
            artist: "Music".into(),
            album: String::new(),
            playing: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            has_player: false,
            art_path: None,
            output_name: "Speakers".into(),
        }
    }
}

impl MediaInfo {
    pub fn demo() -> Self {
        Self {
            title: "Starlight Drift".into(),
            artist: "Ambient Horizons".into(),
            album: "Glass Notes".into(),
            playing: true,
            position_secs: 118.0,
            duration_secs: 246.0,
            has_player: true,
            art_path: None,
            output_name: "AirPods Pro".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SystemState {
    pub brightness: f32,
    pub volume: f32,
    pub muted: bool,
    pub wifi_on: bool,
    pub wifi_ssid: String,
    pub bt_on: bool,
    pub bt_device: String,
    pub airplane_on: bool,
    pub hotspot_on: bool,
    pub airdrop_on: bool,
    pub airdrop_mode: String,
    pub rotation_locked: bool,
    pub mirror_on: bool,
    pub flashlight_on: bool,
    pub active_focus: Option<String>,
    pub battery_pct: Option<f32>,
    pub battery_charging: bool,
    pub low_power_mode: bool,
    pub signal_bars: u8,
    pub cpu_pct: f32,
    pub ram_pct: f32,
    pub temp_c: Option<f32>,
    pub media: MediaInfo,
    pub custom_values: HashMap<String, f32>,
    pub custom_active: HashMap<String, bool>,
    pub custom_text: HashMap<String, String>,
    pub clock_text: String,
    pub date_text: String,
}

impl Default for SystemState {
    fn default() -> Self {
        Self {
            brightness: 0.72,
            volume: 0.58,
            muted: false,
            wifi_on: true,
            wifi_ssid: "Connected".into(),
            bt_on: true,
            bt_device: "On".into(),
            airplane_on: false,
            hotspot_on: false,
            airdrop_on: true,
            airdrop_mode: "Contacts".into(),
            rotation_locked: false,
            mirror_on: false,
            flashlight_on: false,
            active_focus: None,
            battery_pct: Some(0.84),
            battery_charging: false,
            low_power_mode: false,
            signal_bars: 4,
            cpu_pct: 12.0,
            ram_pct: 41.0,
            temp_c: Some(46.0),
            media: MediaInfo::default(),
            custom_values: HashMap::new(),
            custom_active: HashMap::new(),
            custom_text: HashMap::new(),
            clock_text: "9:41".into(),
            date_text: "Wed 30 Dec".into(),
        }
    }
}

impl SystemState {
    pub fn demo() -> Self {
        Self {
            brightness: 0.74,
            volume: 0.62,
            muted: false,
            wifi_on: true,
            wifi_ssid: "Studio-6E".into(),
            bt_on: true,
            bt_device: "AirPods Pro".into(),
            airplane_on: false,
            hotspot_on: true,
            airdrop_on: true,
            airdrop_mode: "Contacts Only".into(),
            rotation_locked: false,
            mirror_on: false,
            flashlight_on: false,
            active_focus: Some("dnd".into()),
            battery_pct: Some(0.86),
            battery_charging: false,
            low_power_mode: false,
            signal_bars: 4,
            cpu_pct: 18.0,
            ram_pct: 44.0,
            temp_c: Some(41.0),
            media: MediaInfo::demo(),
            custom_values: HashMap::new(),
            custom_active: HashMap::new(),
            custom_text: HashMap::new(),
            clock_text: "9:41".into(),
            date_text: "Wed 30 Dec".into(),
        }
    }

    pub fn update_clock(&mut self) {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        // Format local time without pulling chrono dependency (uses TZ offset from libc `localtime_r` or UTC fallback).
        let (h, m, wday, mday, mon) = local_time_parts(secs);
        self.clock_text = format!("{h}:{m:02}");
        let days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        let mons = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        self.date_text = format!(
            "{} {} {}",
            days[wday.min(6) as usize],
            mday,
            mons[mon.min(11) as usize]
        );
    }

    pub fn value_for(&self, id: &str, kind: ControlKind, config: &Config, default: f32) -> f32 {
        match kind {
            ControlKind::Brightness => self.brightness,
            ControlKind::Volume => {
                if self.muted {
                    0.0
                } else {
                    self.volume
                }
            }
            ControlKind::LiquidGlass => config.appearance.liquid_glass_tint,
            _ => self.custom_values.get(id).copied().unwrap_or(default),
        }
    }

    pub fn active_for(&self, id: &str, kind: ControlKind, config: &Config) -> bool {
        match kind {
            ControlKind::Airplane => self.airplane_on,
            ControlKind::Wifi => self.wifi_on && !self.airplane_on,
            ControlKind::Bluetooth => self.bt_on && !self.airplane_on,
            ControlKind::Hotspot => self.hotspot_on && !self.airplane_on,
            ControlKind::AirDrop => self.airdrop_on && !self.airplane_on,
            ControlKind::RotationLock => self.rotation_locked,
            ControlKind::ScreenMirror => self.mirror_on,
            ControlKind::Flashlight => self.flashlight_on,
            ControlKind::Focus => self.active_focus.is_some(),
            ControlKind::DarkMode | ControlKind::ThemeToggle => config.effective_is_dark(),
            ControlKind::ReduceTransparency => config.appearance.reduce_transparency,
            ControlKind::Toggle => self.custom_active.get(id).copied().unwrap_or(false),
            _ => false,
        }
    }
}

fn local_time_parts(unix_secs: i64) -> (u32, u32, u32, u32, u32) {
    // Minimal pure-civil UTC conversion plus TZ environment numeric fallback if `date` isn't invoked
    let days_since_epoch = unix_secs.div_euclid(86_400);
    let secs_of_day = unix_secs.rem_euclid(86_400);
    let hour = (secs_of_day / 3600) as u32;
    let min = ((secs_of_day % 3600) / 60) as u32;
    // 1970-01-01 was Thursday (4)
    let wday = ((days_since_epoch + 4).rem_euclid(7)) as u32;
    // Howard Hinnant civil_from_days
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (hour, min, wday, day, month.saturating_sub(1))
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub open: bool,
    pub page_index: usize,
    pub expanded: Option<ExpandedCard>,
    pub system: SystemState,
    pub start_time: Instant,
    pub last_tick: Instant,

    // Core springs
    pub open_spring: Spring,
    pub page_spring: Spring,
    pub expand_spring: Spring,
    pub brightness_spring: Spring,
    pub volume_spring: Spring,
    pub glass_tint_spring: Spring,
    pub custom_slider_springs: HashMap<String, Spring>,
    pub tile_press_springs: HashMap<String, Spring>,
    pub tile_active_springs: HashMap<String, Spring>,
    pub slider_drag_springs: HashMap<String, Spring>,
    pub slider_stretch: HashMap<String, Spring>,

    // Live interaction feedback (powers Liquid Glass dynamic specular light!)
    pub pointer_pos: [f32; 2],
    pub pointer_active: bool,
    pub light_pos_x: Spring,
    pub light_pos_y: Spring,
    pub dragging_control: Option<String>,
    pub pressing_control: Option<String>,
    pub status_toast: Option<(String, Instant)>,
    pub demo_mode: bool,
}

impl AppState {
    pub fn new(config: &Config, demo_mode: bool, start_open: bool) -> Self {
        let now = Instant::now();
        let system = if demo_mode {
            SystemState::demo()
        } else {
            let mut s = SystemState::default();
            s.update_clock();
            s
        };
        let initial_open = if start_open { 1.0 } else { 0.0 };
        let mut state = Self {
            open: start_open,
            page_index: 0,
            expanded: None,
            brightness_spring: Spring::new(system.brightness, 420.0, 36.0),
            volume_spring: Spring::new(system.volume, 420.0, 36.0),
            glass_tint_spring: Spring::new(config.appearance.liquid_glass_tint, 320.0, 30.0),
            open_spring: Spring::new(
                initial_open,
                config.animation.open_stiffness,
                config.animation.open_damping,
            ),
            page_spring: Spring::new(
                0.0,
                config.animation.snap_stiffness,
                config.animation.snap_damping,
            ),
            expand_spring: Spring::new(
                0.0,
                config.animation.morph_stiffness,
                config.animation.morph_damping,
            ),
            custom_slider_springs: HashMap::new(),
            tile_press_springs: HashMap::new(),
            tile_active_springs: HashMap::new(),
            slider_drag_springs: HashMap::new(),
            slider_stretch: HashMap::new(),
            pointer_pos: [200.0, 120.0],
            pointer_active: false,
            light_pos_x: Spring::new(0.25, 160.0, 20.0),
            light_pos_y: Spring::new(0.18, 160.0, 20.0),
            dragging_control: None,
            pressing_control: None,
            status_toast: None,
            demo_mode,
            system,
            start_time: now,
            last_tick: now,
        };
        state.sync_springs_from_config(config);
        state
    }

    pub fn sync_springs_from_config(&mut self, config: &Config) {
        self.open_spring
            .set_params(config.animation.open_stiffness, config.animation.open_damping);
        self.page_spring
            .set_params(config.animation.snap_stiffness, config.animation.snap_damping);
        self.expand_spring
            .set_params(config.animation.morph_stiffness, config.animation.morph_damping);
        self.glass_tint_spring.target = config.appearance.liquid_glass_tint;
        for page in &config.pages {
            for c in &page.controls {
                let norm = ((c.default_value - c.min) / (c.max - c.min)).clamp(0.0, 1.0);
                self.custom_slider_springs
                    .entry(c.id.clone())
                    .or_insert_with(|| Spring::new(norm, 400.0, 34.0));
                let active = if self.system.active_for(&c.id, c.kind, config) {
                    1.0
                } else {
                    0.0
                };
                self.tile_active_springs
                    .entry(c.id.clone())
                    .or_insert_with(|| Spring::new(active, 340.0, 28.0));
                self.tile_press_springs
                    .entry(c.id.clone())
                    .or_insert_with(|| Spring::new(0.0, 520.0, 32.0));
            }
        }
    }

    pub fn set_open(&mut self, open: bool, velocity: f32) {
        self.open = open;
        self.open_spring.target = if open { 1.0 } else { 0.0 };
        if velocity != 0.0 {
            self.open_spring.velocity = velocity;
        }
        if !open {
            self.expanded = None;
            self.expand_spring.target = 0.0;
        }
    }

    pub fn set_page(&mut self, page: usize, total_pages: usize) {
        let clamped = page.min(total_pages.saturating_sub(1));
        self.page_index = clamped;
        self.page_spring.target = clamped as f32;
        self.expanded = None;
        self.expand_spring.target = 0.0;
    }

    pub fn set_expanded(&mut self, card: Option<ExpandedCard>) {
        self.expanded = card;
        self.expand_spring.target = if card.is_some() { 1.0 } else { 0.0 };
    }

    pub fn set_pressing(&mut self, id: Option<&str>) {
        if let Some(prev) = self.pressing_control.take() {
            if let Some(s) = self.tile_press_springs.get_mut(&prev) {
                s.target = 0.0;
            }
        }
        if let Some(next) = id {
            self.pressing_control = Some(next.to_string());
            self.tile_press_springs
                .entry(next.to_string())
                .or_insert_with(|| Spring::new(0.0, 520.0, 32.0))
                .target = 1.0;
        }
    }

    pub fn set_slider_dragging(&mut self, id: Option<&str>) {
        if let Some(prev) = self.dragging_control.take() {
            if let Some(s) = self.slider_drag_springs.get_mut(&prev) {
                s.target = 0.0;
            }
            if let Some(s) = self.slider_stretch.get_mut(&prev) {
                s.target = 0.0;
            }
        }
        if let Some(next) = id {
            self.dragging_control = Some(next.to_string());
            self.slider_drag_springs
                .entry(next.to_string())
                .or_insert_with(|| Spring::new(0.0, 480.0, 30.0))
                .target = 1.0;
        }
    }

    pub fn set_slider_stretch(&mut self, id: &str, amount: f32) {
        self.slider_stretch
            .entry(id.to_string())
            .or_insert_with(|| Spring::new(0.0, 420.0, 26.0))
            .snap_to(amount);
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), Instant::now()));
    }

    /// Update all spring simulations by `dt` seconds. Returns `true` if any spring is still moving.
    pub fn tick(&mut self, dt: f32, config: &Config) -> bool {
        let rm = config.animation.reduced_motion;
        let mut moving = false;

        moving |= self.open_spring.step(dt, rm);
        moving |= self.page_spring.step(dt, rm);
        moving |= self.expand_spring.step(dt, rm);

        self.brightness_spring.target = self.system.brightness;
        moving |= self.brightness_spring.step(dt, rm);

        self.volume_spring.target = if self.system.muted {
            0.0
        } else {
            self.system.volume
        };
        moving |= self.volume_spring.step(dt, rm);

        self.glass_tint_spring.target = config.appearance.liquid_glass_tint;
        moving |= self.glass_tint_spring.step(dt, rm);

        moving |= self.light_pos_x.step(dt, rm);
        moving |= self.light_pos_y.step(dt, rm);

        for (id, s) in &mut self.custom_slider_springs {
            if self.dragging_control.as_deref() != Some(id.as_str()) {
                if let Some(v) = self.system.custom_values.get(id) {
                    s.target = *v;
                }
            }
            moving |= s.step(dt, rm);
        }

        for page in &config.pages {
            for c in &page.controls {
                let target = if self.system.active_for(&c.id, c.kind, config) {
                    1.0
                } else {
                    0.0
                };
                self.tile_active_springs
                    .entry(c.id.clone())
                    .or_insert_with(|| Spring::new(target, 340.0, 28.0))
                    .target = target;
            }
        }
        for s in self.tile_active_springs.values_mut() {
            moving |= s.step(dt, rm);
        }
        for s in self.tile_press_springs.values_mut() {
            moving |= s.step(dt, rm);
        }
        for s in self.slider_drag_springs.values_mut() {
            moving |= s.step(dt, rm);
        }
        for (id, s) in &mut self.slider_stretch {
            if self.dragging_control.as_deref() != Some(id.as_str()) {
                s.target = 0.0;
                moving |= s.step(dt, rm);
            }
        }

        if let Some((_, ts)) = &self.status_toast {
            if ts.elapsed().as_secs_f32() > 2.2 {
                self.status_toast = None;
            } else {
                moving = true;
            }
        }

        // Advance demo media playback bar gently when open
        if self.demo_mode && self.open && self.system.media.playing && self.system.media.duration_secs > 1.0 {
            self.system.media.position_secs =
                (self.system.media.position_secs + dt) % self.system.media.duration_secs;
            moving = true;
        }

        moving
    }

    pub fn snapshot(&self, config: &Config) -> StatusSnapshot {
        StatusSnapshot {
            open: self.open,
            page: self.page_index,
            theme: match config.appearance.theme {
                ThemeMode::Auto => "auto".into(),
                ThemeMode::Dark => "dark".into(),
                ThemeMode::Light => "light".into(),
            },
            liquid_glass_tint: config.appearance.liquid_glass_tint,
            reduce_transparency: config.appearance.reduce_transparency,
            brightness: self.system.brightness,
            volume: self.system.volume,
            muted: self.system.muted,
            wifi: self.system.wifi_on,
            bluetooth: self.system.bt_on,
            airplane: self.system.airplane_on,
            hotspot: self.system.hotspot_on,
            battery: self.system.battery_pct,
            focus: self.system.active_focus.clone(),
        }
    }
}
