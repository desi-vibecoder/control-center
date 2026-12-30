use super::{run_cmd, run_cmd_stdout};

/// Returns `(volume_0_to_1, is_muted)` using PipeWire `wpctl`, falling back to `pactl`.
pub fn get_volume() -> Option<(f32, bool)> {
    if let Some(out) = run_cmd_stdout("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
        // Example: "Volume: 0.65" or "Volume: 0.65 [MUTED]"
        let muted = out.contains("[MUTED]");
        for token in out.split_whitespace() {
            if let Ok(v) = token.parse::<f32>() {
                return Some((v.clamp(0.0, 1.5).min(1.0), muted));
            }
        }
    }

    if let Some(vol_out) = run_cmd_stdout("pactl", &["get-sink-volume", "@DEFAULT_SINK@"]) {
        let pct = vol_out
            .split('/')
            .find_map(|seg| seg.trim().strip_suffix('%')?.trim().parse::<f32>().ok())?;
        let muted = run_cmd_stdout("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])
            .map(|m| m.to_lowercase().contains("yes"))
            .unwrap_or(false);
        return Some(((pct / 100.0).clamp(0.0, 1.0), muted));
    }

    None
}

pub fn set_volume(value: f32) {
    let v = value.clamp(0.0, 1.0);
    let formatted = format!("{v:.2}");
    if run_cmd("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &formatted])
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        if v > 0.01 {
            let _ = run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"]);
        }
        return;
    }

    let pct = format!("{}%", (v * 100.0).round() as u32);
    let _ = run_cmd("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &pct]);
}

pub fn toggle_mute() {
    if run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return;
    }
    let _ = run_cmd("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "toggle"]);
}
