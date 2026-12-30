pub mod audio;
pub mod bluetooth;
pub mod brightness;
pub mod custom;
pub mod media;
pub mod network;
pub mod power;

use crate::config::{BackendsConfig, Config, ControlConfig, ControlKind};
use crate::state::MediaInfo;
use std::collections::HashMap;
use std::process::{Command, Output};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum BackendAction {
    SetBrightness(f32),
    SetVolume(f32),
    ToggleMute,
    ToggleWifi,
    ToggleBluetooth,
    ToggleAirplane,
    ToggleHotspot,
    ToggleAirDrop,
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    MediaSeek(f32),
    RunCommand(String),
    SetCustomSlider {
        id: String,
        set_cmd: String,
        value: f32,
        min: f32,
        max: f32,
    },
    ToggleCustom {
        id: String,
        toggle_cmd: Option<String>,
        command: Option<String>,
        current: bool,
    },
    RefreshNow,
    UpdateConfig(BackendsConfig, Vec<ControlConfig>),
    Shutdown,
}

#[derive(Debug, Clone, Default)]
pub struct PollSnapshot {
    pub brightness: Option<f32>,
    pub volume: Option<(f32, bool)>,
    pub wifi: Option<(bool, String)>,
    pub bluetooth: Option<(bool, String)>,
    pub airplane: Option<bool>,
    pub hotspot: Option<bool>,
    pub media: Option<MediaInfo>,
    pub battery: Option<(f32, bool)>,
    pub cpu_pct: Option<f32>,
    pub ram_pct: Option<f32>,
    pub temp_c: Option<f32>,
    pub custom_values: HashMap<String, f32>,
    pub custom_active: HashMap<String, bool>,
    pub custom_text: HashMap<String, String>,
}

pub struct BackendWorker {
    tx: Sender<BackendAction>,
    pub rx: Receiver<PollSnapshot>,
}

impl BackendWorker {
    pub fn spawn(config: &Config, demo_mode: bool) -> Self {
        let (atx, arx) = mpsc::channel::<BackendAction>();
        let (utx, urx) = mpsc::channel::<PollSnapshot>();

        let mut backends = config.backends.clone();
        backends.demo_mode |= demo_mode;
        let mut custom_controls = collect_custom_controls(config);

        let _ = thread::Builder::new().name("cc-backends".into()).spawn(move || {
            let mut power_sampler = power::PowerSampler::new();
            let mut last_poll = Instant::now() - Duration::from_secs(60);

            loop {
                let poll_interval = Duration::from_millis(backends.poll_interval_ms.clamp(500, 30_000));
                let wait = poll_interval.saturating_sub(last_poll.elapsed());

                match arx.recv_timeout(wait) {
                    Ok(BackendAction::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Ok(BackendAction::UpdateConfig(next_cfg, next_controls)) => {
                        backends = next_cfg;
                        custom_controls = next_controls;
                        last_poll = Instant::now() - poll_interval;
                    }
                    Ok(action) => {
                        if !backends.demo_mode {
                            execute_action(&action, &backends);
                        }
                        if matches!(action, BackendAction::RefreshNow)
                            || !matches!(
                                action,
                                BackendAction::SetBrightness(_)
                                    | BackendAction::SetVolume(_)
                                    | BackendAction::SetCustomSlider { .. }
                            )
                        {
                            last_poll = Instant::now() - poll_interval;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }

                if last_poll.elapsed() >= poll_interval {
                    last_poll = Instant::now();
                    if !backends.demo_mode {
                        let snap = poll_all(&backends, &custom_controls, &mut power_sampler);
                        if utx.send(snap).is_err() {
                            break;
                        }
                    }
                }
            }
        });

        Self { tx: atx, rx: urx }
    }

    pub fn send(&self, action: BackendAction) {
        let _ = self.tx.send(action);
    }

    pub fn update_config(&self, config: &Config, demo_mode: bool) {
        let mut b = config.backends.clone();
        b.demo_mode |= demo_mode;
        self.send(BackendAction::UpdateConfig(b, collect_custom_controls(config)));
    }
}

pub fn collect_custom_controls(config: &Config) -> Vec<ControlConfig> {
    let mut out = Vec::new();
    for page in &config.pages {
        for c in &page.controls {
            if matches!(c.kind, ControlKind::Slider | ControlKind::Toggle | ControlKind::Stat)
                && (c.get_cmd.is_some() || c.state_cmd.is_some())
            {
                out.push(c.clone());
            }
        }
    }
    out
}

fn execute_action(action: &BackendAction, backends: &BackendsConfig) {
    match action {
        BackendAction::SetBrightness(v) if backends.brightness => brightness::set_brightness(*v),
        BackendAction::SetVolume(v) if backends.audio => audio::set_volume(*v),
        BackendAction::ToggleMute if backends.audio => audio::toggle_mute(),
        BackendAction::ToggleWifi if backends.network => network::toggle_wifi(),
        BackendAction::ToggleAirplane if backends.network => network::toggle_airplane(),
        BackendAction::ToggleHotspot if backends.network => network::toggle_hotspot(),
        BackendAction::ToggleBluetooth if backends.bluetooth => bluetooth::toggle_power(),
        BackendAction::MediaPlayPause if backends.media => media::play_pause(),
        BackendAction::MediaNext if backends.media => media::next(),
        BackendAction::MediaPrev if backends.media => media::previous(),
        BackendAction::MediaSeek(pos) if backends.media => media::seek(*pos),
        BackendAction::RunCommand(cmd) => {
            custom::run_detached(cmd, None);
        }
        BackendAction::SetCustomSlider {
            set_cmd,
            value,
            min,
            max,
            ..
        } => {
            let scaled = min + (max - min) * value.clamp(0.0, 1.0);
            custom::run_slider_set(set_cmd, scaled);
        }
        BackendAction::ToggleCustom {
            toggle_cmd,
            command,
            ..
        } => {
            if let Some(cmd) = toggle_cmd.as_ref().or(command.as_ref()) {
                custom::run_detached(cmd, None);
            }
        }
        _ => {}
    }
}

fn poll_all(
    backends: &BackendsConfig,
    custom_controls: &[ControlConfig],
    power_sampler: &mut power::PowerSampler,
) -> PollSnapshot {
    let mut snap = PollSnapshot::default();
    if backends.brightness {
        snap.brightness = brightness::get_brightness();
    }
    if backends.audio {
        snap.volume = audio::get_volume();
    }
    if backends.network {
        snap.wifi = network::get_wifi_status();
        snap.airplane = network::get_airplane_mode();
        snap.hotspot = network::get_hotspot_active();
    }
    if backends.bluetooth {
        snap.bluetooth = bluetooth::get_status();
    }
    if backends.media {
        snap.media = media::get_media_info();
    }
    if backends.power {
        snap.battery = power::read_battery();
        snap.cpu_pct = power_sampler.sample_cpu();
        snap.ram_pct = power::read_ram_pct();
        snap.temp_c = power::read_temp_c();
    }
    for c in custom_controls {
        match c.kind {
            ControlKind::Slider => {
                if let Some(cmd) = &c.get_cmd {
                    if let Some(val) = custom::read_number(cmd) {
                        let norm = ((val - c.min) / (c.max - c.min)).clamp(0.0, 1.0);
                        snap.custom_values.insert(c.id.clone(), norm);
                    }
                }
            }
            ControlKind::Toggle => {
                if let Some(cmd) = &c.state_cmd {
                    if let Some(active) = custom::read_bool(cmd) {
                        snap.custom_active.insert(c.id.clone(), active);
                    }
                }
            }
            ControlKind::Stat => {
                if let Some(cmd) = &c.get_cmd {
                    if let Some(text) = custom::read_text(cmd) {
                        snap.custom_text.insert(c.id.clone(), text);
                    }
                }
            }
            _ => {}
        }
    }
    snap
}

pub(crate) fn run_cmd(prog: &str, args: &[&str]) -> Option<Output> {
    Command::new(prog).args(args).output().ok()
}

pub(crate) fn run_cmd_stdout(prog: &str, args: &[&str]) -> Option<String> {
    let out = run_cmd(prog, args)?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
