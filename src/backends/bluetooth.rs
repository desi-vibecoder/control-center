use super::{run_cmd, run_cmd_stdout};

/// Returns `(powered_on, connected_device_or_status)`.
pub fn get_status() -> Option<(bool, String)> {
    let show = run_cmd_stdout("bluetoothctl", &["show"])?;
    let powered = show.lines().any(|l| l.trim().starts_with("Powered: yes"));
    if !powered {
        return Some((false, "Off".into()));
    }
    let connected = run_cmd_stdout("bluetoothctl", &["devices", "Connected"])
        .and_then(|out| {
            out.lines().next().and_then(|line| {
                // Format: "Device AA:BB:CC:DD:EE:FF Device Name"
                let mut parts = line.splitn(3, ' ');
                let _ = parts.next();
                let _ = parts.next();
                parts.next().map(|s| s.trim().to_string())
            })
        })
        .unwrap_or_else(|| "On".into());
    Some((true, connected))
}

pub fn toggle_power() {
    let powered = get_status().map(|(on, _)| on).unwrap_or(false);
    let _ = run_cmd("bluetoothctl", &["power", if powered { "off" } else { "on" }]);
}
