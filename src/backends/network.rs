use super::{run_cmd, run_cmd_stdout};

/// Returns `(wifi_enabled, ssid_or_state)`.
pub fn get_wifi_status() -> Option<(bool, String)> {
    let enabled = run_cmd_stdout("nmcli", &["radio", "wifi"])?
        .to_lowercase()
        .contains("enabled");
    if !enabled {
        return Some((false, "Off".into()));
    }
    let ssid = run_cmd_stdout(
        "nmcli",
        &["-t", "-f", "ACTIVE,SSID", "device", "wifi", "list", "--rescan", "no"],
    )
    .and_then(|out| {
        out.lines()
            .find_map(|line| line.strip_prefix("yes:"))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    })
    .unwrap_or_else(|| "On".into());
    Some((true, ssid))
}

pub fn toggle_wifi() {
    let on = run_cmd_stdout("nmcli", &["radio", "wifi"])
        .map(|s| s.to_lowercase().contains("enabled"))
        .unwrap_or(false);
    let _ = run_cmd("nmcli", &["radio", "wifi", if on { "off" } else { "on" }]);
}

pub fn get_airplane_mode() -> Option<bool> {
    let out = run_cmd_stdout("nmcli", &["radio", "all"])?;
    // When both wifi and wwan lines are disabled, treat as airplane mode
    let lower = out.to_lowercase();
    let lines: Vec<&str> = lower.lines().skip(1).collect();
    if lines.is_empty() {
        return None;
    }
    Some(lines.iter().all(|l| !l.contains("enabled")))
}

pub fn toggle_airplane() {
    let currently_airplane = get_airplane_mode().unwrap_or(false);
    let _ = run_cmd(
        "nmcli",
        &["radio", "all", if currently_airplane { "on" } else { "off" }],
    );
}

pub fn get_hotspot_active() -> Option<bool> {
    let out = run_cmd_stdout("nmcli", &["-t", "-f", "NAME,TYPE,DEVICE", "connection", "show", "--active"])?;
    Some(out.lines().any(|l| {
        let lower = l.to_lowercase();
        lower.contains("hotspot") || lower.contains("ap:")
    }))
}

pub fn toggle_hotspot() {
    if get_hotspot_active().unwrap_or(false) {
        let _ = run_cmd("nmcli", &["connection", "down", "Hotspot"]);
    } else {
        let _ = run_cmd("nmcli", &["connection", "up", "Hotspot"]);
    }
}
