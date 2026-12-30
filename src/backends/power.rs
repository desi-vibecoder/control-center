use std::fs;
use std::path::Path;

pub struct PowerSampler {
    prev_idle: u64,
    prev_total: u64,
}

impl PowerSampler {
    pub fn new() -> Self {
        Self {
            prev_idle: 0,
            prev_total: 0,
        }
    }

    pub fn sample_cpu(&mut self) -> Option<f32> {
        let content = fs::read_to_string("/proc/stat").ok()?;
        let line = content.lines().next()?;
        let nums: Vec<u64> = line
            .split_whitespace()
            .skip(1)
            .filter_map(|s| s.parse::<u64>().ok())
            .collect();
        if nums.len() < 4 {
            return None;
        }
        let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
        let total: u64 = nums.iter().sum();
        if self.prev_total == 0 {
            self.prev_idle = idle;
            self.prev_total = total;
            return Some(0.0);
        }
        let dt = total.saturating_sub(self.prev_total);
        let di = idle.saturating_sub(self.prev_idle);
        self.prev_idle = idle;
        self.prev_total = total;
        if dt == 0 {
            return None;
        }
        Some((((dt - di) as f32 / dt as f32) * 100.0).clamp(0.0, 100.0))
    }
}

pub fn read_ram_pct() -> Option<f32> {
    let mem = fs::read_to_string("/proc/meminfo").ok()?;
    let mut total = 0.0f32;
    let mut avail = 0.0f32;
    for line in mem.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total = rest.split_whitespace().next()?.parse().ok()?;
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail = rest.split_whitespace().next()?.parse().ok()?;
        }
    }
    if total <= 0.0 {
        return None;
    }
    Some((((total - avail) / total) * 100.0).clamp(0.0, 100.0))
}

pub fn read_temp_c() -> Option<f32> {
    let dir = Path::new("/sys/class/thermal");
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<f32> = None;
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("thermal_zone") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(p.join("temp")) {
            if let Ok(milli) = raw.trim().parse::<f32>() {
                let c = if milli > 200.0 { milli / 1000.0 } else { milli };
                if (1.0..130.0).contains(&c) {
                    best = Some(best.map_or(c, |b| b.max(c)));
                }
            }
        }
    }
    best
}

/// Reads battery percentage (`0.0..=1.0`) and charging state with ARM/mobile fallbacks
/// (`energy_*` -> `charge_*` -> `capacity`) matching `idock`.
pub fn read_battery() -> Option<(f32, bool)> {
    let dir = Path::new("/sys/class/power_supply");
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        let kind = fs::read_to_string(p.join("type")).unwrap_or_default();
        if kind.trim() != "Battery" {
            continue;
        }
        let status = fs::read_to_string(p.join("status")).unwrap_or_default();
        let charging = matches!(status.trim(), "Charging" | "Full");

        let pct = read_ratio(&p, "energy_now", "energy_full")
            .or_else(|| read_ratio(&p, "charge_now", "charge_full"))
            .or_else(|| {
                fs::read_to_string(p.join("capacity"))
                    .ok()
                    .and_then(|s| s.trim().parse::<f32>().ok())
                    .map(|c| (c / 100.0).clamp(0.0, 1.0))
            });
        if let Some(v) = pct {
            return Some((v, charging));
        }
    }
    None
}

fn read_ratio(dir: &Path, now_name: &str, full_name: &str) -> Option<f32> {
    let now = fs::read_to_string(dir.join(now_name))
        .ok()?
        .trim()
        .parse::<f32>()
        .ok()?;
    let full = fs::read_to_string(dir.join(full_name))
        .ok()?
        .trim()
        .parse::<f32>()
        .ok()?;
    if full <= 0.0 {
        return None;
    }
    Some((now / full).clamp(0.0, 1.0))
}
