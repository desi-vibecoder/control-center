use super::{run_cmd, run_cmd_stdout};
use std::fs;
use std::path::Path;

pub fn get_brightness() -> Option<f32> {
    if let Some(cur) = run_cmd_stdout("brightnessctl", &["get"]) {
        if let Some(max) = run_cmd_stdout("brightnessctl", &["max"]) {
            if let (Ok(c), Ok(m)) = (cur.parse::<f32>(), max.parse::<f32>()) {
                if m > 0.0 {
                    return Some((c / m).clamp(0.0, 1.0));
                }
            }
        }
    }

    // Direct sysfs fallback (works cleanly on laptops and mobile ARM devices)
    let dir = Path::new("/sys/class/backlight");
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        let cur = fs::read_to_string(p.join("brightness"))
            .ok()?
            .trim()
            .parse::<f32>()
            .ok()?;
        let max = fs::read_to_string(p.join("max_brightness"))
            .ok()?
            .trim()
            .parse::<f32>()
            .ok()?;
        if max > 0.0 {
            return Some((cur / max).clamp(0.0, 1.0));
        }
    }
    None
}

pub fn set_brightness(value: f32) {
    let pct = format!("{}%", (value.clamp(0.01, 1.0) * 100.0).round() as u32);
    if run_cmd("brightnessctl", &["-q", "set", &pct])
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return;
    }

    let dir = Path::new("/sys/class/backlight");
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(max_s) = fs::read_to_string(p.join("max_brightness")) {
                if let Ok(max) = max_s.trim().parse::<f32>() {
                    let target = ((value.clamp(0.01, 1.0)) * max).round() as u32;
                    let _ = fs::write(p.join("brightness"), target.to_string());
                    break;
                }
            }
        }
    }
}
