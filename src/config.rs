use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub appearance: AppearanceConfig,
    pub layout: LayoutConfig,
    pub animation: AnimationConfig,
    pub triggers: TriggersConfig,
    pub status_bar: StatusBarConfig,
    pub backends: BackendsConfig,
    pub focus_modes: Vec<FocusModeConfig>,
    pub pages: Vec<PageConfig>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            appearance: AppearanceConfig::default(),
            layout: LayoutConfig::default(),
            animation: AnimationConfig::default(),
            triggers: TriggersConfig::default(),
            status_bar: StatusBarConfig::default(),
            backends: BackendsConfig::default(),
            focus_modes: default_focus_modes(),
            pages: default_pages(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeMode {
    Auto,
    Dark,
    Light,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::Dark
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct AppearanceConfig {
    /// "dark", "light", or "auto"
    pub theme: ThemeMode,
    /// iOS 27 continuous Liquid Glass material slider:
    /// 0.0 = Ultra-Clear, 0.48 = iOS 27 Default, 1.0 = Fully Tinted
    pub liquid_glass_tint: f32,
    /// Dual-Kawase blur intensity multiplier (0.2..=2.5)
    pub blur_radius: f32,
    /// Optical edge lensing refraction strength (0.0..=2.0)
    pub refraction: f32,
    /// Subtle chromatic dispersion on glass bevel rims (0.0..=1.5)
    pub dispersion: f32,
    /// Accessibility: frostier, higher-opacity glass surfaces
    pub reduce_transparency: bool,
    /// Accessibility: stronger glass border rims and contrast
    pub increase_contrast: bool,
    /// Superellipse curvature exponent (4.0..=5.0 feels most like iOS squircles)
    pub corner_curvature: f32,
    /// Dimming overlay behind Control Center when open (0.0..=0.75)
    pub backdrop_dim: f32,
    /// Optional custom TTF/OTF font file path
    pub font_path: Option<String>,
    /// Optional custom backdrop wallpaper for demo mode or fallback
    pub wallpaper_path: Option<String>,
    /// Optional custom glass tint base color (#RGB, #RRGGBB, #RRGGBBAA, rgb(), rgba())
    pub tint_color: Option<String>,
    /// Request Wayland compositor native background blur via ext-background-effect-v1
    pub compositor_blur: bool,
    /// Capture one-shot backdrop snapshot via wlr-screencopy for live optical refraction
    pub screencopy_refraction: bool,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            liquid_glass_tint: 0.46,
            blur_radius: 1.15,
            refraction: 1.0,
            dispersion: 0.65,
            reduce_transparency: false,
            increase_contrast: false,
            corner_curvature: 4.4,
            backdrop_dim: 0.22,
            font_path: None,
            wallpaper_path: None,
            tint_color: None,
            compositor_blur: true,
            screencopy_refraction: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LayoutMode {
    Auto,
    Desktop,
    Phone,
}

impl Default for LayoutMode {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PanelAnchor {
    TopRight,
    TopLeft,
    TopCenter,
    Fullscreen,
}

impl Default for PanelAnchor {
    fn default() -> Self {
        Self::TopRight
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct LayoutConfig {
    pub mode: LayoutMode,
    pub columns: usize,
    pub panel_width: f32,
    pub anchor: PanelAnchor,
    pub top_margin: f32,
    pub side_margin: f32,
    pub tile_gap: f32,
    pub show_status_bar: bool,
    pub show_page_rail: bool,
    pub show_power_button: bool,
    pub show_add_button: bool,
    pub touch_mode: bool,
    pub touch_min_target: f32,
    /// Target Wayland output name, "primary", or "all"
    pub monitor: String,
    /// Click/tap empty scrim outside the panel to dismiss
    pub dismiss_on_outside_tap: bool,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            mode: LayoutMode::Auto,
            columns: 4,
            panel_width: 392.0,
            anchor: PanelAnchor::TopRight,
            top_margin: 14.0,
            side_margin: 14.0,
            tile_gap: 14.0,
            show_status_bar: true,
            show_page_rail: true,
            show_power_button: true,
            show_add_button: true,
            touch_mode: false,
            touch_min_target: 48.0,
            monitor: "primary".to_string(),
            dismiss_on_outside_tap: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct AnimationConfig {
    pub open_stiffness: f32,
    pub open_damping: f32,
    pub snap_stiffness: f32,
    pub snap_damping: f32,
    pub morph_stiffness: f32,
    pub morph_damping: f32,
    pub slider_rubber_band: bool,
    pub reduced_motion: bool,
}

impl Default for AnimationConfig {
    fn default() -> Self {
        Self {
            open_stiffness: 340.0,
            open_damping: 30.0,
            snap_stiffness: 380.0,
            snap_damping: 34.0,
            morph_stiffness: 360.0,
            morph_damping: 31.0,
            slider_rubber_band: true,
            reduced_motion: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TriggerEdge {
    TopLeft,
    TopCenter,
    TopRight,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct TriggersConfig {
    pub enabled: bool,
    /// Any combination of "top-left", "top-center", "top-right"
    pub edges: Vec<TriggerEdge>,
    pub width: u32,
    pub height: u32,
    pub swipe_threshold: f32,
    pub top_left_page: Option<usize>,
    pub top_center_page: Option<usize>,
    pub top_right_page: Option<usize>,
    /// Show a subtle translucent grabber capsule along each active trigger edge
    pub show_grabber_pill: bool,
}

impl Default for TriggersConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            edges: vec![TriggerEdge::TopRight],
            width: 150,
            height: 10,
            swipe_threshold: 34.0,
            top_left_page: Some(0),
            top_center_page: Some(1),
            top_right_page: Some(0),
            show_grabber_pill: false,
        }
    }
}

impl TriggersConfig {
    pub fn page_for_edge(&self, edge: TriggerEdge) -> usize {
        match edge {
            TriggerEdge::TopLeft => self.top_left_page.unwrap_or(0),
            TriggerEdge::TopCenter => self.top_center_page.unwrap_or(0),
            TriggerEdge::TopRight => self.top_right_page.unwrap_or(0),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct MacMenuItem {
    pub label: String,
    pub command: Option<String>,
}

impl Default for MacMenuItem {
    fn default() -> Self {
        Self {
            label: "Menu".into(),
            command: None,
        }
    }
}

fn default_macos_menu_items() -> Vec<MacMenuItem> {
    vec![
        MacMenuItem { label: "File".into(), command: None },
        MacMenuItem { label: "Edit".into(), command: None },
        MacMenuItem { label: "View".into(), command: None },
        MacMenuItem { label: "Window".into(), command: None },
        MacMenuItem { label: "Help".into(), command: None },
    ]
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct StatusBarConfig {
    /// Enable the standalone iOS 27 style top status bar Wayland layer surface
    pub enabled: bool,
    /// Height in logical px (32..=54; iOS 27 portrait ~42, sleek desktop ~34)
    pub height: u32,
    /// Reserve compositor screen space (exclusive_zone = height) instead of floating over windows
    pub reserve_space: bool,
    /// Translucent Liquid Glass pill/bar background vs completely transparent over wallpaper
    pub glass_background: bool,
    pub show_clock: bool,
    pub show_focus_icon: bool,
    pub show_dynamic_island: bool,
    pub show_signal: bool,
    pub show_wifi: bool,
    pub show_battery: bool,
    /// Show numeric percentage inside the iOS 27 battery capsule
    pub show_battery_percentage: bool,
    /// Red battery fill threshold (0.0..=0.5, default 0.20 like iOS)
    pub battery_low_threshold: f32,
    /// Tapping/swiping down on the left/center/right thirds opens Control Center
    pub tap_to_open: bool,
    /// Show optional macOS-style menu items on the left side of the top bar on wider displays
    pub show_macos_menu: bool,
    /// Minimum logical display width before showing the macOS-style menu bar
    pub macos_menu_min_width: u32,
    /// Bold app/workspace label shown at the start of the macOS menu bar
    pub macos_menu_app_name: String,
    /// Configurable macOS top-bar menu labels and optional click commands
    pub macos_menu_items: Vec<MacMenuItem>,
}

impl Default for StatusBarConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            height: 36,
            reserve_space: true,
            glass_background: false,
            show_clock: true,
            show_focus_icon: true,
            show_dynamic_island: false,
            show_signal: true,
            show_wifi: true,
            show_battery: true,
            show_battery_percentage: true,
            battery_low_threshold: 0.20,
            tap_to_open: true,
            show_macos_menu: true,
            macos_menu_min_width: 900,
            macos_menu_app_name: "Desktop".into(),
            macos_menu_items: default_macos_menu_items(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct BackendsConfig {
    pub audio: bool,
    pub brightness: bool,
    pub network: bool,
    pub bluetooth: bool,
    pub media: bool,
    pub power: bool,
    pub poll_interval_ms: u64,
    pub demo_mode: bool,
}

impl Default for BackendsConfig {
    fn default() -> Self {
        Self {
            audio: true,
            brightness: true,
            network: true,
            bluetooth: true,
            media: true,
            power: true,
            poll_interval_ms: 2000,
            demo_mode: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct FocusModeConfig {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub color: String,
    pub on_cmd: Option<String>,
    pub off_cmd: Option<String>,
}

impl Default for FocusModeConfig {
    fn default() -> Self {
        Self {
            id: "dnd".to_string(),
            label: "Do Not Disturb".to_string(),
            icon: "moon".to_string(),
            color: "#5E5CE6".to_string(),
            on_cmd: None,
            off_cmd: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct PageConfig {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub controls: Vec<ControlConfig>,
}

impl Default for PageConfig {
    fn default() -> Self {
        Self {
            id: "page".to_string(),
            label: "Controls".to_string(),
            icon: "heart".to_string(),
            controls: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ControlKind {
    Connectivity,
    Media,
    Focus,
    Brightness,
    Volume,
    LiquidGlass,
    Toggle,
    Button,
    Slider,
    Stat,
    Power,
    DarkMode,
    RotationLock,
    Airplane,
    Wifi,
    Bluetooth,
    Hotspot,
    #[serde(rename = "airdrop", alias = "air-drop")]
    AirDrop,
    Flashlight,
    ScreenMirror,
    ThemeToggle,
    ReduceTransparency,
}

impl Default for ControlKind {
    fn default() -> Self {
        Self::Button
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SliderOrientation {
    Vertical,
    Horizontal,
}

impl Default for SliderOrientation {
    fn default() -> Self {
        Self::Vertical
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ControlConfig {
    pub id: String,
    pub kind: ControlKind,
    pub label: String,
    pub sublabel: Option<String>,
    pub icon: Option<String>,
    pub icon_path: Option<String>,
    pub color: Option<String>,
    pub active_color: Option<String>,
    /// Grid span in columns (1..=4)
    pub width: usize,
    /// Grid span in rows (1..=3)
    pub height: usize,
    /// Optional explicit column (0-indexed)
    pub col: Option<usize>,
    /// Optional explicit row (0-indexed)
    pub row: Option<usize>,
    pub orientation: SliderOrientation,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub default_value: f32,
    pub show_value: bool,
    /// Shell command executed on tap (buttons) or fallback toggle
    pub command: Option<String>,
    /// Shell command executed on long-press / secondary action
    pub hold_command: Option<String>,
    /// Shell command printing current numeric value (for custom sliders) or text (for stat tiles)
    pub get_cmd: Option<String>,
    /// Shell command setting slider value ($CC_VALUE and {value} replaced)
    pub set_cmd: Option<String>,
    /// Shell command toggling state (for custom toggles)
    pub toggle_cmd: Option<String>,
    /// Shell command returning exit code 0 or "on"/"true"/"1" when active
    pub state_cmd: Option<String>,
    /// Optional per-control polling interval in milliseconds
    pub poll_ms: Option<u64>,
    /// Close Control Center after running a button tap command
    pub close_on_tap: bool,
    /// Stat source key: "cpu", "ram", "temp", "battery", "net", "custom"
    pub stat_key: Option<String>,
}

impl Default for ControlConfig {
    fn default() -> Self {
        Self {
            id: "control".to_string(),
            kind: ControlKind::Button,
            label: "Control".to_string(),
            sublabel: None,
            icon: None,
            icon_path: None,
            color: None,
            active_color: None,
            width: 1,
            height: 1,
            col: None,
            row: None,
            orientation: SliderOrientation::Vertical,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            default_value: 50.0,
            show_value: false,
            command: None,
            hold_command: None,
            get_cmd: None,
            set_cmd: None,
            toggle_cmd: None,
            state_cmd: None,
            poll_ms: None,
            close_on_tap: false,
            stat_key: None,
        }
    }
}

fn default_focus_modes() -> Vec<FocusModeConfig> {
    vec![
        FocusModeConfig {
            id: "dnd".into(),
            label: "Do Not Disturb".into(),
            icon: "moon".into(),
            color: "#5E5CE6".into(),
            on_cmd: None,
            off_cmd: None,
        },
        FocusModeConfig {
            id: "personal".into(),
            label: "Personal".into(),
            icon: "person".into(),
            color: "#BF5AF2".into(),
            on_cmd: None,
            off_cmd: None,
        },
        FocusModeConfig {
            id: "work".into(),
            label: "Work".into(),
            icon: "briefcase".into(),
            color: "#30D158".into(),
            on_cmd: None,
            off_cmd: None,
        },
        FocusModeConfig {
            id: "sleep".into(),
            label: "Sleep".into(),
            icon: "bed".into(),
            color: "#32ADE6".into(),
            on_cmd: None,
            off_cmd: None,
        },
    ]
}

fn ctrl(id: &str, kind: ControlKind, label: &str, icon: &str, w: usize, h: usize) -> ControlConfig {
    ControlConfig {
        id: id.into(),
        kind,
        label: label.into(),
        icon: Some(icon.into()),
        width: w,
        height: h,
        ..Default::default()
    }
}

pub fn default_pages() -> Vec<PageConfig> {
    let favorites = PageConfig {
        id: "favorites".into(),
        label: "Favorites".into(),
        icon: "heart".into(),
        controls: vec![
            ControlConfig {
                col: Some(0),
                row: Some(0),
                ..ctrl("connectivity", ControlKind::Connectivity, "Connectivity", "antenna", 2, 2)
            },
            ControlConfig {
                col: Some(2),
                row: Some(0),
                ..ctrl("media", ControlKind::Media, "Now Playing", "music", 2, 2)
            },
            ControlConfig {
                col: Some(0),
                row: Some(2),
                active_color: Some("#FF453A".into()),
                ..ctrl("rotation", ControlKind::RotationLock, "Lock Rotation", "rotation-lock", 1, 1)
            },
            ControlConfig {
                col: Some(1),
                row: Some(2),
                active_color: Some("#0A84FF".into()),
                ..ctrl("mirror", ControlKind::ScreenMirror, "Mirror", "mirror", 1, 1)
            },
            ControlConfig {
                col: Some(0),
                row: Some(3),
                active_color: Some("#5E5CE6".into()),
                ..ctrl("focus", ControlKind::Focus, "Focus", "moon", 2, 1)
            },
            ControlConfig {
                col: Some(2),
                row: Some(2),
                orientation: SliderOrientation::Vertical,
                min: 0.0,
                max: 1.0,
                step: 0.01,
                default_value: 0.72,
                ..ctrl("brightness", ControlKind::Brightness, "Display", "sun", 1, 2)
            },
            ControlConfig {
                col: Some(3),
                row: Some(2),
                orientation: SliderOrientation::Vertical,
                min: 0.0,
                max: 1.0,
                step: 0.01,
                default_value: 0.58,
                ..ctrl("volume", ControlKind::Volume, "Sound", "speaker", 1, 2)
            },
            ControlConfig {
                col: Some(0),
                row: Some(4),
                active_color: Some("#FFFFFF".into()),
                ..ctrl("flashlight", ControlKind::Flashlight, "Torch", "flashlight", 1, 1)
            },
            ControlConfig {
                col: Some(1),
                row: Some(4),
                command: Some("gnome-clocks || true".into()),
                close_on_tap: true,
                ..ctrl("timer", ControlKind::Button, "Timer", "timer", 1, 1)
            },
            ControlConfig {
                col: Some(2),
                row: Some(4),
                command: Some("gnome-calculator || true".into()),
                close_on_tap: true,
                ..ctrl("calculator", ControlKind::Button, "Calc", "calculator", 1, 1)
            },
            ControlConfig {
                col: Some(3),
                row: Some(4),
                command: Some("niri msg action screenshot || grim || true".into()),
                close_on_tap: true,
                ..ctrl("screenshot", ControlKind::Button, "Capture", "camera", 1, 1)
            },
            ControlConfig {
                col: Some(0),
                row: Some(5),
                active_color: Some("#32ADE6".into()),
                ..ctrl("dark-mode", ControlKind::DarkMode, "Dark Mode", "contrast", 1, 1)
            },
            ControlConfig {
                col: Some(1),
                row: Some(5),
                active_color: Some("#30D158".into()),
                ..ctrl("battery", ControlKind::Stat, "Battery", "battery", 1, 1)
            },
            ControlConfig {
                col: Some(2),
                row: Some(5),
                active_color: Some("#FF9F0A".into()),
                toggle_cmd: Some("true".into()),
                ..ctrl("caffeine", ControlKind::Toggle, "Caffeine", "cup", 1, 1)
            },
            ControlConfig {
                col: Some(3),
                row: Some(5),
                command: Some("systemctl suspend".into()),
                close_on_tap: true,
                ..ctrl("power", ControlKind::Power, "Power", "power", 1, 1)
            },
        ],
    };

    let media_page = PageConfig {
        id: "media-page".into(),
        label: "Now Playing".into(),
        icon: "music".into(),
        controls: vec![
            ControlConfig {
                col: Some(0),
                row: Some(0),
                ..ctrl("media-large", ControlKind::Media, "Now Playing", "music", 4, 2)
            },
            ControlConfig {
                col: Some(0),
                row: Some(2),
                orientation: SliderOrientation::Horizontal,
                min: 0.0,
                max: 1.0,
                step: 0.01,
                default_value: 0.58,
                show_value: true,
                ..ctrl("volume-wide", ControlKind::Volume, "Volume", "speaker", 4, 1)
            },
            ControlConfig {
                col: Some(0),
                row: Some(3),
                active_color: Some("#0A84FF".into()),
                ..ctrl("bt-audio", ControlKind::Bluetooth, "Bluetooth Audio", "bluetooth", 2, 1)
            },
            ControlConfig {
                col: Some(2),
                row: Some(3),
                active_color: Some("#30D158".into()),
                ..ctrl("airdrop-media", ControlKind::AirDrop, "Share", "airdrop", 2, 1)
            },
        ],
    };

    let appearance_page = PageConfig {
        id: "appearance".into(),
        label: "Glass & System".into(),
        icon: "sliders".into(),
        controls: vec![
            ControlConfig {
                col: Some(0),
                row: Some(0),
                orientation: SliderOrientation::Horizontal,
                min: 0.0,
                max: 1.0,
                step: 0.01,
                default_value: 0.46,
                show_value: true,
                sublabel: Some("Clear  ↔  Tinted".into()),
                ..ctrl("glass-tint", ControlKind::LiquidGlass, "Liquid Glass", "sparkle", 4, 1)
            },
            ControlConfig {
                col: Some(0),
                row: Some(1),
                orientation: SliderOrientation::Horizontal,
                min: 0.0,
                max: 1.0,
                step: 0.01,
                default_value: 0.72,
                show_value: true,
                ..ctrl("brightness-wide", ControlKind::Brightness, "Display", "sun", 4, 1)
            },
            ControlConfig {
                col: Some(0),
                row: Some(2),
                active_color: Some("#0A84FF".into()),
                ..ctrl("theme-toggle", ControlKind::ThemeToggle, "Appearance", "contrast", 2, 1)
            },
            ControlConfig {
                col: Some(2),
                row: Some(2),
                active_color: Some("#BF5AF2".into()),
                ..ctrl("reduce-trans", ControlKind::ReduceTransparency, "Frosted", "layers", 2, 1)
            },
            ControlConfig {
                col: Some(0),
                row: Some(3),
                stat_key: Some("cpu".into()),
                color: Some("#0A84FF".into()),
                ..ctrl("stat-cpu", ControlKind::Stat, "CPU", "cpu", 2, 1)
            },
            ControlConfig {
                col: Some(2),
                row: Some(3),
                stat_key: Some("ram".into()),
                color: Some("#30D158".into()),
                ..ctrl("stat-ram", ControlKind::Stat, "Memory", "memory", 2, 1)
            },
            ControlConfig {
                col: Some(0),
                row: Some(4),
                stat_key: Some("temp".into()),
                color: Some("#FF9F0A".into()),
                ..ctrl("stat-temp", ControlKind::Stat, "Temp", "thermo", 2, 1)
            },
            ControlConfig {
                col: Some(2),
                row: Some(4),
                stat_key: Some("battery".into()),
                color: Some("#30D158".into()),
                ..ctrl("stat-bat", ControlKind::Stat, "Battery", "battery", 2, 1)
            },
        ],
    };

    let connectivity_page = PageConfig {
        id: "connectivity-page".into(),
        label: "Connectivity".into(),
        icon: "antenna".into(),
        controls: vec![
            ControlConfig {
                col: Some(0),
                row: Some(0),
                active_color: Some("#FF9F0A".into()),
                ..ctrl("p-airplane", ControlKind::Airplane, "Airplane Mode", "airplane", 2, 1)
            },
            ControlConfig {
                col: Some(2),
                row: Some(0),
                active_color: Some("#30D158".into()),
                ..ctrl("p-hotspot", ControlKind::Hotspot, "Hotspot", "hotspot", 2, 1)
            },
            ControlConfig {
                col: Some(0),
                row: Some(1),
                active_color: Some("#0A84FF".into()),
                ..ctrl("p-wifi", ControlKind::Wifi, "Wi-Fi", "wifi", 2, 1)
            },
            ControlConfig {
                col: Some(2),
                row: Some(1),
                active_color: Some("#0A84FF".into()),
                ..ctrl("p-bt", ControlKind::Bluetooth, "Bluetooth", "bluetooth", 2, 1)
            },
            ControlConfig {
                col: Some(0),
                row: Some(2),
                active_color: Some("#0A84FF".into()),
                ..ctrl("p-airdrop", ControlKind::AirDrop, "AirDrop", "airdrop", 2, 1)
            },
            ControlConfig {
                col: Some(2),
                row: Some(2),
                active_color: Some("#5E5CE6".into()),
                sublabel: Some("Custom VPN".into()),
                ..ctrl("p-vpn", ControlKind::Toggle, "VPN", "shield", 2, 1)
            },
        ],
    };

    vec![favorites, media_page, appearance_page, connectivity_page]
}

/// Resolve the default XDG config file path.
pub fn default_config_path() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("control-center").join("config.toml");
        }
    }
    let home = env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home)
        .join(".config")
        .join("control-center")
        .join("config.toml")
}

/// Resolve the IPC Unix domain socket path.
pub fn default_socket_path() -> PathBuf {
    if let Ok(runtime) = env::var("XDG_RUNTIME_DIR") {
        if !runtime.trim().is_empty() {
            return PathBuf::from(runtime).join("control-center.sock");
        }
    }
    PathBuf::from("/tmp").join(format!(
        "control-center-{}.sock",
        env::var("USER").unwrap_or_else(|_| "user".into())
    ))
}

impl Config {
    pub fn load_or_create(path: Option<&Path>) -> (Self, PathBuf, Option<String>) {
        let target = path.map(PathBuf::from).unwrap_or_else(default_config_path);
        if !target.exists() {
            let cfg = Self::default();
            if path.is_none() {
                if let Some(parent) = target.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(&target, default_config_toml());
            }
            return (cfg, target, None);
        }

        match fs::read_to_string(&target) {
            Ok(raw) => match toml::from_str::<Config>(&raw) {
                Ok(mut cfg) => {
                    cfg.sanitize();
                    (cfg, target, None)
                }
                Err(e) => {
                    let msg = format!("Failed to parse {}: {e}", target.display());
                    (Self::default(), target, Some(msg))
                }
            },
            Err(e) => {
                let msg = format!("Failed to read {}: {e}", target.display());
                (Self::default(), target, Some(msg))
            }
        }
    }

    pub fn sanitize(&mut self) {
        self.appearance.liquid_glass_tint = self.appearance.liquid_glass_tint.clamp(0.0, 1.0);
        self.appearance.blur_radius = self.appearance.blur_radius.clamp(0.15, 2.5);
        self.appearance.refraction = self.appearance.refraction.clamp(0.0, 2.2);
        self.appearance.dispersion = self.appearance.dispersion.clamp(0.0, 1.6);
        self.appearance.corner_curvature = self.appearance.corner_curvature.clamp(2.4, 6.0);
        self.appearance.backdrop_dim = self.appearance.backdrop_dim.clamp(0.0, 0.85);
        self.layout.columns = self.layout.columns.clamp(2, 6);
        self.layout.panel_width = self.layout.panel_width.clamp(280.0, 720.0);
        self.layout.tile_gap = self.layout.tile_gap.clamp(6.0, 28.0);
        self.layout.touch_min_target = self.layout.touch_min_target.clamp(36.0, 72.0);
        self.triggers.width = self.triggers.width.clamp(48, 800);
        self.triggers.height = self.triggers.height.clamp(4, 48);
        self.triggers.swipe_threshold = self.triggers.swipe_threshold.clamp(12.0, 200.0);
        self.status_bar.height = self.status_bar.height.clamp(24, 60);
        self.status_bar.battery_low_threshold = self.status_bar.battery_low_threshold.clamp(0.05, 0.50);
        if self.pages.is_empty() {
            self.pages = default_pages();
        }
        for page in &mut self.pages {
            for c in &mut page.controls {
                c.width = c.width.clamp(1, self.layout.columns);
                c.height = c.height.clamp(1, 4);
                if c.max <= c.min {
                    c.max = c.min + 1.0;
                }
                c.default_value = c.default_value.clamp(c.min, c.max);
            }
        }
    }

    pub fn effective_is_dark(&self) -> bool {
        match self.appearance.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::Auto => {
                // Respect XDG/GTK dark preference if available, default dark for Control Center
                if let Ok(t) = env::var("GTK_THEME") {
                    let lower = t.to_lowercase();
                    if lower.contains("light") && !lower.contains("dark") {
                        return false;
                    }
                }
                true
            }
        }
    }
}

/// Parse `#RGB`, `#RRGGBB`, `#RRGGBBAA`, `rgb(r,g,b)`, or `rgba(r,g,b,a)` into linear-friendly RGBA `[f32; 4]` (sRGB 0..1).
pub fn parse_color(input: &str) -> Option<[f32; 4]> {
    let s = input.trim();
    if let Some(hex) = s.strip_prefix('#') {
        match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                return Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]);
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                return Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]);
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
                return Some([
                    r as f32 / 255.0,
                    g as f32 / 255.0,
                    b as f32 / 255.0,
                    a as f32 / 255.0,
                ]);
            }
            _ => return None,
        }
    }

    let inner = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(',').map(|p| p.trim()).collect();
    if parts.len() == 3 || parts.len() == 4 {
        let r = parts[0].parse::<f32>().ok()?.clamp(0.0, 255.0) / 255.0;
        let g = parts[1].parse::<f32>().ok()?.clamp(0.0, 255.0) / 255.0;
        let b = parts[2].parse::<f32>().ok()?.clamp(0.0, 255.0) / 255.0;
        let a = if parts.len() == 4 {
            parts[3].parse::<f32>().ok()?.clamp(0.0, 1.0)
        } else {
            1.0
        };
        return Some([r, g, b, a]);
    }
    None
}

pub fn default_config_toml() -> String {
    let mut cfg = Config::default();
    cfg.sanitize();
    let body = toml::to_string_pretty(&cfg).unwrap_or_default();
    format!(
        "# control-center — iOS 27 Liquid Glass Control Center configuration\n\
         # Live-reload via: control-center reload\n\
         # Adjust glass live via: control-center set-glass 0.0..1.0 (0 = Ultra-Clear, 1 = Tinted)\n\n\
         {body}"
    )
}
