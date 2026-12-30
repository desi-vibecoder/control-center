use std::process::{Command, Stdio};

pub fn run_detached(cmd: &str, value_env: Option<String>) {
    let mut c = Command::new("sh");
    c.arg("-c")
        .arg(cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(v) = value_env {
        c.env("CC_VALUE", v);
    }
    let _ = c.spawn();
}

pub fn run_slider_set(template: &str, value: f32) {
    let val_str = if value.abs() >= 10.0 {
        format!("{:.0}", value.round())
    } else {
        format!("{:.2}", value)
    };
    let expanded = template.replace("{value}", &val_str);
    run_detached(&expanded, Some(val_str));
}

pub fn read_text(cmd: &str) -> Option<String> {
    let out = Command::new("sh").arg("-c").arg(cmd).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn read_number(cmd: &str) -> Option<f32> {
    let txt = read_text(cmd)?;
    let cleaned = txt
        .split_whitespace()
        .next()?
        .trim_end_matches('%');
    cleaned.parse::<f32>().ok()
}

pub fn read_bool(cmd: &str) -> Option<bool> {
    let out = Command::new("sh").arg("-c").arg(cmd).output().ok()?;
    let txt = String::from_utf8_lossy(&out.stdout).trim().to_lowercase();
    if !txt.is_empty() {
        return match txt.as_str() {
            "1" | "true" | "on" | "yes" | "enabled" | "active" => Some(true),
            "0" | "false" | "off" | "no" | "disabled" | "inactive" => Some(false),
            _ => Some(out.status.success()),
        };
    }
    Some(out.status.success())
}
