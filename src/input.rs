use crate::backends::BackendAction;
use crate::config::{Config, ControlConfig, ControlKind, SliderOrientation, ThemeMode};
use crate::layout::{control_rect, hit_test, ConnItem, HitTarget, Layout, PowerAction, Rect};
use crate::spring::rubber_band_value;
use crate::state::{AppState, ExpandedCard};

#[derive(Debug, Clone)]
pub enum GestureMode {
    Idle,
    Pressed { target: HitTarget, start_x: f32, start_y: f32 },
    DraggingSlider { id: String, rect: Rect, control: ControlConfig, last_sent: f32 },
    DraggingScrubber { rect: Rect },
    SwipingPage { start_y: f32, start_page: f32 },
}

pub struct InputController {
    gesture: GestureMode,
    last_x: f32,
    last_y: f32,
}

impl InputController {
    pub fn new() -> Self {
        Self {
            gesture: GestureMode::Idle,
            last_x: 0.0,
            last_y: 0.0,
        }
    }

    pub fn pointer_move(&mut self, x: f32, y: f32, layout: &Layout, config: &mut Config, state: &mut AppState) -> Vec<BackendAction> {
        let mut actions = Vec::new();
        self.last_x = x;
        self.last_y = y;
        state.pointer_pos = [x, y];
        state.pointer_active = true;
        state.light_pos_x.target = (x / layout.viewport_w.max(1.0)).clamp(0.0, 1.0);
        state.light_pos_y.target = (y / layout.viewport_h.max(1.0)).clamp(0.0, 1.0);

        match &mut self.gesture {
            GestureMode::DraggingSlider { id, rect, control, last_sent } => {
                let horiz = control.orientation == SliderOrientation::Horizontal
                    || (control.width >= 3 && control.height == 1);
                let raw = if horiz {
                    let pad = 16.0 * layout.scale;
                    (x - (rect.x + pad)) / (rect.w - pad * 2.0).max(1.0)
                } else {
                    1.0 - (y - rect.y) / rect.h.max(1.0)
                };
                let (clamped, stretch) = rubber_band_value(raw, 0.55);
                if config.animation.slider_rubber_band {
                    state.set_slider_stretch(id, stretch);
                }
                apply_slider_value(control, clamped, config, state);
                if (clamped - *last_sent).abs() >= 0.015 {
                    *last_sent = clamped;
                    if let Some(a) = slider_backend_action(control, clamped) {
                        actions.push(a);
                    }
                }
            }
            GestureMode::DraggingScrubber { rect } => {
                let frac = ((x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
                if state.system.media.duration_secs > 0.1 {
                    let pos = frac * state.system.media.duration_secs;
                    state.system.media.position_secs = pos;
                    actions.push(BackendAction::MediaSeek(pos));
                }
            }
            GestureMode::SwipingPage { start_y, start_page } => {
                let dy = *start_y - y;
                let max_p = config.pages.len().saturating_sub(1) as f32;
                let raw_p = *start_page + dy / layout.page_height.max(100.0);
                let clamped = raw_p.clamp(-0.25, max_p + 0.25);
                state.page_spring.snap_to(clamped);
            }
            GestureMode::Pressed { start_x, start_y, target } => {
                let dy = y - *start_y;
                let dx = x - *start_x;
                if state.expanded.is_none() && (dy.abs() > 14.0 * layout.scale && dy.abs() > dx.abs()) {
                    if !matches!(target, HitTarget::Control(_)) {
                        state.set_pressing(None);
                        self.gesture = GestureMode::SwipingPage {
                            start_y: *start_y,
                            start_page: state.page_index as f32,
                        };
                    }
                }
            }
            GestureMode::Idle => {}
        }
        actions
    }

    pub fn pointer_down(&mut self, x: f32, y: f32, layout: &Layout, config: &mut Config, state: &mut AppState) -> Vec<BackendAction> {
        let mut actions = Vec::new();
        self.last_x = x;
        self.last_y = y;
        state.light_pos_x.target = (x / layout.viewport_w.max(1.0)).clamp(0.0, 1.0);
        state.light_pos_y.target = (y / layout.viewport_h.max(1.0)).clamp(0.0, 1.0);

        let target = hit_test(layout, config, state, x, y);
        match &target {
            HitTarget::Control(id) => {
                if let Some((rect, ctrl)) = control_rect(layout, state, id) {
                    if matches!(
                        ctrl.kind,
                        ControlKind::Brightness | ControlKind::Volume | ControlKind::LiquidGlass | ControlKind::Slider
                    ) {
                        let horiz = ctrl.orientation == SliderOrientation::Horizontal
                            || (ctrl.width >= 3 && ctrl.height == 1);
                        let raw = if horiz {
                            let pad = 16.0 * layout.scale;
                            ((x - (rect.x + pad)) / (rect.w - pad * 2.0).max(1.0)).clamp(0.0, 1.0)
                        } else {
                            (1.0 - (y - rect.y) / rect.h.max(1.0)).clamp(0.0, 1.0)
                        };
                        state.set_slider_dragging(Some(id));
                        apply_slider_value(&ctrl, raw, config, state);
                        if let Some(a) = slider_backend_action(&ctrl, raw) {
                            actions.push(a);
                        }
                        self.gesture = GestureMode::DraggingSlider {
                            id: id.clone(),
                            rect,
                            control: ctrl,
                            last_sent: raw,
                        };
                        return actions;
                    }
                }
                state.set_pressing(Some(id));
            }
            HitTarget::MediaScrubber => {
                let scrub_r = if state.expanded == Some(ExpandedCard::Media) {
                    crate::layout::media_transport_rects(layout.expanded_sheet, layout.scale).3
                } else {
                    layout
                        .tiles
                        .iter()
                        .find(|t| t.control.kind == ControlKind::Media)
                        .map(|t| {
                            let mut r = t.rect;
                            r.y -= state.page_spring.value * layout.page_height;
                            crate::layout::media_transport_rects(r, layout.scale).3
                        })
                        .unwrap_or_default()
                };
                self.gesture = GestureMode::DraggingScrubber { rect: scrub_r };
                return actions;
            }
            _ => {}
        }

        self.gesture = GestureMode::Pressed {
            target,
            start_x: x,
            start_y: y,
        };
        actions
    }

    pub fn pointer_up(&mut self, _x: f32, _y: f32, layout: &Layout, config: &mut Config, state: &mut AppState) -> (Vec<BackendAction>, bool) {
        let mut actions = Vec::new();
        let mut should_close = false;
        let prev = std::mem::replace(&mut self.gesture, GestureMode::Idle);
        state.set_pressing(None);

        match prev {
            GestureMode::DraggingSlider { id, control, last_sent, .. } => {
                state.set_slider_dragging(None);
                if let Some(a) = slider_backend_action(&control, last_sent) {
                    actions.push(a);
                }
                let _ = id;
            }
            GestureMode::SwipingPage { start_y, start_page } => {
                let dy = self.last_y - start_y;
                let max_p = config.pages.len().saturating_sub(1);
                if start_page <= 0.1 && dy > 110.0 * layout.scale {
                    state.set_open(false, -3.5);
                    should_close = true;
                } else {
                    let target = state.page_spring.value.round().clamp(0.0, max_p as f32) as usize;
                    state.set_page(target, config.pages.len());
                }
            }
            GestureMode::Pressed { target, .. } => {
                let (mut a, close) = activate_target(target, config, state);
                actions.append(&mut a);
                should_close = close;
            }
            _ => {}
        }
        (actions, should_close)
    }

    pub fn scroll(&mut self, delta_y: f32, config: &Config, state: &mut AppState) {
        if state.expanded.is_some() {
            return;
        }
        let next = if delta_y > 0.0 {
            (state.page_index + 1).min(config.pages.len().saturating_sub(1))
        } else {
            state.page_index.saturating_sub(1)
        };
        if next != state.page_index {
            state.set_page(next, config.pages.len());
        }
    }
}

fn activate_target(target: HitTarget, config: &mut Config, state: &mut AppState) -> (Vec<BackendAction>, bool) {
    let mut actions = Vec::new();
    let mut close = false;
    match target {
        HitTarget::Outside if config.layout.dismiss_on_outside_tap => {
            state.set_open(false, 0.0);
            close = true;
        }
        HitTarget::ExpandedBackdrop | HitTarget::ExpandedClose => {
            state.set_expanded(None);
        }
        HitTarget::RailPage(p) => {
            state.set_page(p, config.pages.len());
        }
        HitTarget::PowerButton => {
            state.set_expanded(Some(ExpandedCard::Power));
        }
        HitTarget::AddButton => {
            // Jump straight to Glass & System customization page
            let idx = config
                .pages
                .iter()
                .position(|p| p.id == "appearance" || p.controls.iter().any(|c| c.kind == ControlKind::LiquidGlass))
                .unwrap_or(0);
            state.set_page(idx, config.pages.len());
            state.toast("Liquid Glass & Controls");
        }
        HitTarget::ConnectivityExpand => state.set_expanded(Some(ExpandedCard::Connectivity)),
        HitTarget::MediaExpand => state.set_expanded(Some(ExpandedCard::Media)),
        HitTarget::ConnectivitySub(item) => match item {
            ConnItem::Airplane => {
                state.system.airplane_on = !state.system.airplane_on;
                actions.push(BackendAction::ToggleAirplane);
            }
            ConnItem::Hotspot => {
                state.system.hotspot_on = !state.system.hotspot_on;
                actions.push(BackendAction::ToggleHotspot);
            }
            ConnItem::Wifi => {
                state.system.wifi_on = !state.system.wifi_on;
                actions.push(BackendAction::ToggleWifi);
            }
            ConnItem::Bluetooth => {
                state.system.bt_on = !state.system.bt_on;
                actions.push(BackendAction::ToggleBluetooth);
            }
            ConnItem::AirDrop => {
                state.system.airdrop_on = !state.system.airdrop_on;
                state.system.airdrop_mode = if state.system.airdrop_on {
                    "Contacts Only".into()
                } else {
                    "Off".into()
                };
                actions.push(BackendAction::ToggleAirDrop);
            }
            ConnItem::Vpn => {
                let cur = state.system.custom_active.get("p-vpn").copied().unwrap_or(false);
                state.system.custom_active.insert("p-vpn".into(), !cur);
                if let Some(ctrl) = find_control(config, "p-vpn") {
                    if let Some(cmd) = ctrl.toggle_cmd.or(ctrl.command) {
                        actions.push(BackendAction::RunCommand(cmd));
                    }
                }
            }
        },
        HitTarget::MediaPrev => {
            actions.push(BackendAction::MediaPrev);
            state.system.media.position_secs = 0.0;
        }
        HitTarget::MediaPlayPause => {
            state.system.media.playing = !state.system.media.playing;
            actions.push(BackendAction::MediaPlayPause);
        }
        HitTarget::MediaNext => {
            actions.push(BackendAction::MediaNext);
            state.system.media.position_secs = 0.0;
        }
        HitTarget::FocusOption(id) => {
            if state.system.active_focus.as_deref() == Some(id.as_str()) {
                if let Some(m) = config.focus_modes.iter().find(|m| m.id == id) {
                    if let Some(cmd) = &m.off_cmd {
                        actions.push(BackendAction::RunCommand(cmd.clone()));
                    }
                }
                state.system.active_focus = None;
            } else {
                if let Some(m) = config.focus_modes.iter().find(|m| m.id == id) {
                    if let Some(cmd) = &m.on_cmd {
                        actions.push(BackendAction::RunCommand(cmd.clone()));
                    }
                    state.toast(format!("{} On", m.label));
                }
                state.system.active_focus = Some(id);
            }
            state.set_expanded(None);
        }
        HitTarget::PowerOption(action) => {
            let cmd = match action {
                PowerAction::Lock => "loginctl lock-session",
                PowerAction::Suspend => "systemctl suspend",
                PowerAction::Reboot => "systemctl reboot",
                PowerAction::PowerOff => "systemctl poweroff",
            };
            state.toast(format!("Power: {cmd}"));
            actions.push(BackendAction::RunCommand(cmd.into()));
            state.set_expanded(None);
            state.set_open(false, 0.0);
            close = true;
        }
        HitTarget::Control(id) => {
            if let Some(ctrl) = find_control(config, &id) {
                match ctrl.kind {
                    ControlKind::Focus => state.set_expanded(Some(ExpandedCard::Focus)),
                    ControlKind::Power => state.set_expanded(Some(ExpandedCard::Power)),
                    ControlKind::DarkMode | ControlKind::ThemeToggle => {
                        let next_dark = !config.effective_is_dark();
                        config.appearance.theme = if next_dark {
                            ThemeMode::Dark
                        } else {
                            ThemeMode::Light
                        };
                        state.toast(if next_dark { "Dark Mode" } else { "Light Mode" });
                    }
                    ControlKind::ReduceTransparency => {
                        config.appearance.reduce_transparency = !config.appearance.reduce_transparency;
                        state.toast(if config.appearance.reduce_transparency {
                            "Frosted Glass On"
                        } else {
                            "Dynamic Liquid Glass"
                        });
                    }
                    ControlKind::RotationLock => {
                        state.system.rotation_locked = !state.system.rotation_locked;
                        if let Some(cmd) = ctrl.command.or(ctrl.toggle_cmd) {
                            actions.push(BackendAction::RunCommand(cmd));
                        }
                    }
                    ControlKind::ScreenMirror => {
                        state.system.mirror_on = !state.system.mirror_on;
                        if let Some(cmd) = ctrl.command.or(ctrl.toggle_cmd) {
                            actions.push(BackendAction::RunCommand(cmd));
                        }
                    }
                    ControlKind::Flashlight => {
                        state.system.flashlight_on = !state.system.flashlight_on;
                        if let Some(cmd) = ctrl.command.or(ctrl.toggle_cmd) {
                            actions.push(BackendAction::RunCommand(cmd));
                        }
                    }
                    ControlKind::Airplane => {
                        state.system.airplane_on = !state.system.airplane_on;
                        actions.push(BackendAction::ToggleAirplane);
                    }
                    ControlKind::Wifi => {
                        state.system.wifi_on = !state.system.wifi_on;
                        actions.push(BackendAction::ToggleWifi);
                    }
                    ControlKind::Bluetooth => {
                        state.system.bt_on = !state.system.bt_on;
                        actions.push(BackendAction::ToggleBluetooth);
                    }
                    ControlKind::Hotspot => {
                        state.system.hotspot_on = !state.system.hotspot_on;
                        actions.push(BackendAction::ToggleHotspot);
                    }
                    ControlKind::AirDrop => {
                        state.system.airdrop_on = !state.system.airdrop_on;
                        actions.push(BackendAction::ToggleAirDrop);
                    }
                    ControlKind::Toggle => {
                        let cur = state.system.custom_active.get(&id).copied().unwrap_or(false);
                        state.system.custom_active.insert(id.clone(), !cur);
                        actions.push(BackendAction::ToggleCustom {
                            id,
                            toggle_cmd: ctrl.toggle_cmd,
                            command: ctrl.command,
                            current: cur,
                        });
                    }
                    ControlKind::Button => {
                        if let Some(cmd) = ctrl.command {
                            actions.push(BackendAction::RunCommand(cmd));
                        } else {
                            state.toast(ctrl.label);
                        }
                        if ctrl.close_on_tap {
                            state.set_open(false, 0.0);
                            close = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    (actions, close)
}

fn find_control(config: &Config, id: &str) -> Option<ControlConfig> {
    for p in &config.pages {
        if let Some(c) = p.controls.iter().find(|c| c.id == id) {
            return Some(c.clone());
        }
    }
    None
}

fn apply_slider_value(ctrl: &ControlConfig, norm: f32, config: &mut Config, state: &mut AppState) {
    let v = norm.clamp(0.0, 1.0);
    match ctrl.kind {
        ControlKind::Brightness => {
            state.system.brightness = v;
            state.brightness_spring.snap_to(v);
        }
        ControlKind::Volume => {
            state.system.volume = v;
            state.system.muted = v <= 0.005;
            state.volume_spring.snap_to(v);
        }
        ControlKind::LiquidGlass => {
            config.appearance.liquid_glass_tint = v;
            state.glass_tint_spring.snap_to(v);
        }
        _ => {
            state.system.custom_values.insert(ctrl.id.clone(), v);
            state
                .custom_slider_springs
                .entry(ctrl.id.clone())
                .or_insert_with(|| crate::spring::Spring::new(v, 400.0, 34.0))
                .snap_to(v);
        }
    }
}

fn slider_backend_action(ctrl: &ControlConfig, norm: f32) -> Option<BackendAction> {
    match ctrl.kind {
        ControlKind::Brightness => Some(BackendAction::SetBrightness(norm)),
        ControlKind::Volume => Some(BackendAction::SetVolume(norm)),
        ControlKind::LiquidGlass => None,
        ControlKind::Slider => ctrl.set_cmd.as_ref().map(|cmd| BackendAction::SetCustomSlider {
            id: ctrl.id.clone(),
            set_cmd: cmd.clone(),
            value: norm,
            min: ctrl.min,
            max: ctrl.max,
        }),
        _ => None,
    }
}
