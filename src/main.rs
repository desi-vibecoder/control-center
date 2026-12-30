mod backends;
mod config;
mod demo;
mod icons;
mod input;
mod ipc;
mod layout;
mod render;
mod spring;
mod state;
mod status_bar;
mod tests;
mod text;
mod wayland;

use config::{default_config_toml, default_socket_path, Config, ThemeMode};
use demo::PreviewOptions;
use ipc::{send_command, IpcCommand};
use state::ExpandedCard;
use std::env;
use std::path::{Path, PathBuf};
use std::process;

fn print_help() {
    println!(
        "control-center — iOS 27 Liquid Glass Control Center for Wayland (Rust + wgpu)

USAGE:
  control-center [daemon] [--config <path>] [--demo]
  control-center toggle [--page <N>]
  control-center open [--page <N>]
  control-center close
  control-center status [--json]
  control-center set-glass <0.0..=1.0>
  control-center set-theme <dark|light|auto>
  control-center expand <connectivity|media|focus|power|none>
  control-center reload
  control-center quit
  control-center demo [--config <path>] [--phone]
  control-center render-preview <out.png> [OPTIONS]
  control-center print-config

PREVIEW OPTIONS:
  --width <px>       Output width (default: 1280, phone: 430)
  --height <px>      Output height (default: 800, phone: 900)
  --scale <factor>   UI scale factor (default: 1.0)
  --phone            Use full-width portrait phone layout
  --glass <0..1>     Liquid Glass material slider (0 = Ultra-Clear, 1 = Tinted)
  --theme <mode>     dark | light | auto
  --page <N>         Page index (0-based)
  --expand <card>    connectivity | media | focus | power
  --wallpaper <path> Custom backdrop image for optical refraction"
    );
}

fn parse_flag_value(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find_map(|w| {
        if w[0] == name {
            Some(w[1].clone())
        } else {
            None
        }
    })
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("error: {e}");
        process::exit(1);
    }
}

fn run(args: &[String]) -> Result<(), String> {
    if has_flag(args, "--help") || has_flag(args, "-h") || has_flag(args, "help") {
        print_help();
        return Ok(());
    }

    let config_path = parse_flag_value(args, "--config").map(PathBuf::from);
    let sub = args.first().map(|s| s.as_str()).unwrap_or("daemon");
    let sock = default_socket_path();

    match sub {
        "print-config" => {
            println!("{}", default_config_toml());
            Ok(())
        }
        "toggle" => {
            let page = parse_flag_value(args, "--page").and_then(|v| v.parse().ok());
            send_and_print(&sock, IpcCommand::Toggle { page }, false)
        }
        "open" => {
            let page = parse_flag_value(args, "--page").and_then(|v| v.parse().ok());
            send_and_print(&sock, IpcCommand::Open { page }, false)
        }
        "close" => send_and_print(&sock, IpcCommand::Close, false),
        "reload" => send_and_print(&sock, IpcCommand::Reload, false),
        "quit" => send_and_print(&sock, IpcCommand::Quit, false),
        "status" => send_and_print(&sock, IpcCommand::Status, has_flag(args, "--json")),
        "set-glass" => {
            let val: f32 = args
                .get(1)
                .ok_or_else(|| "Missing tint value (0.0..=1.0)".to_string())?
                .parse()
                .map_err(|_| "Invalid float value".to_string())?;
            send_and_print(&sock, IpcCommand::SetGlass { tint: val }, false)
        }
        "set-theme" => {
            let theme = args
                .get(1)
                .cloned()
                .ok_or_else(|| "Missing theme (dark|light|auto)".to_string())?;
            send_and_print(&sock, IpcCommand::SetTheme { theme }, false)
        }
        "expand" => {
            let target = args.get(1).cloned();
            send_and_print(&sock, IpcCommand::Expand { target }, false)
        }
        "demo" => {
            let (cfg, _, warn) = Config::load_or_create(config_path.as_deref());
            if let Some(w) = warn {
                eprintln!("Warning: {w}");
            }
            demo::run_demo_window(cfg, has_flag(args, "--phone"))
        }
        "render-preview" => {
            let out = args
                .get(1)
                .map(PathBuf::from)
                .ok_or_else(|| "Missing output PNG path".to_string())?;
            let (cfg, _, warn) = Config::load_or_create(config_path.as_deref());
            if let Some(w) = warn {
                eprintln!("Warning: {w}");
            }
            let phone = has_flag(args, "--phone");
            let width = parse_flag_value(args, "--width")
                .and_then(|s| s.parse().ok())
                .unwrap_or(if phone { 430 } else { 1280 });
            let height = parse_flag_value(args, "--height")
                .and_then(|s| s.parse().ok())
                .unwrap_or(if phone { 900 } else { 800 });
            let scale = parse_flag_value(args, "--scale")
                .and_then(|s| s.parse().ok())
                .unwrap_or(1.0);
            let page = parse_flag_value(args, "--page")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let glass = parse_flag_value(args, "--glass").and_then(|s| s.parse().ok());
            let theme = parse_flag_value(args, "--theme").and_then(|s| match s.as_str() {
                "dark" => Some(ThemeMode::Dark),
                "light" => Some(ThemeMode::Light),
                "auto" => Some(ThemeMode::Auto),
                _ => None,
            });
            let expand = parse_flag_value(args, "--expand").and_then(|s| match s.as_str() {
                "connectivity" => Some(ExpandedCard::Connectivity),
                "media" => Some(ExpandedCard::Media),
                "focus" => Some(ExpandedCard::Focus),
                "power" => Some(ExpandedCard::Power),
                _ => None,
            });
            let wallpaper = parse_flag_value(args, "--wallpaper");
            let battery = parse_flag_value(args, "--battery").and_then(|s| s.parse().ok());
            let charging = has_flag(args, "--charging");
            let low_power = has_flag(args, "--low-power");
            let island = has_flag(args, "--island");

            demo::render_preview_png(
                &out,
                cfg,
                PreviewOptions {
                    width,
                    height,
                    scale,
                    page,
                    expand,
                    phone,
                    glass,
                    theme,
                    wallpaper,
                    battery,
                    charging,
                    low_power,
                    island,
                },
            )
            .map(|_| println!("Saved preview to {}", out.display()))
        }
        "daemon" | _ if sub.starts_with('-') || sub == "daemon" => {
            let (cfg, path, warn) = Config::load_or_create(config_path.as_deref());
            if let Some(w) = warn {
                eprintln!("Warning: {w}");
            } else {
                eprintln!("Loaded config from {}", path.display());
            }
            let demo_mode = has_flag(args, "--demo") || cfg.backends.demo_mode;
            wayland::run_daemon(cfg, config_path, demo_mode)
        }
        other => Err(format!("Unknown command '{other}'. Run `control-center --help`.")),
    }
}

fn send_and_print(sock: &Path, cmd: IpcCommand, json_out: bool) -> Result<(), String> {
    let resp = send_command(sock, &cmd)?;
    if json_out {
        println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    } else if let Some(st) = resp.status {
        println!(
            "open: {}\npage: {}\ntheme: {}\nliquid_glass_tint: {:.2}\nreduce_transparency: {}\nbrightness: {:.0}%\nvolume: {:.0}%{}\nwifi: {}\nbluetooth: {}\nairplane: {}\nhotspot: {}",
            st.open,
            st.page,
            st.theme,
            st.liquid_glass_tint,
            st.reduce_transparency,
            st.brightness * 100.0,
            st.volume * 100.0,
            if st.muted { " (muted)" } else { "" },
            st.wifi,
            st.bluetooth,
            st.airplane,
            st.hotspot
        );
    } else {
        println!("{}", resp.message);
    }
    if resp.ok {
        Ok(())
    } else {
        Err(resp.message)
    }
}
