# control-center — iOS 27 Liquid Glass Control Center for Wayland

**control-center** is an **iOS 27-style Liquid Glass Control Center, top status bar, and optional macOS-style menu bar** for **niri** and `wlr-layer-shell` Wayland compositors on **Arch Linux (`x86_64`)** and **Arch Linux ARM (`aarch64`)**, built in **Rust** with **`wgpu` custom WGSL refraction shaders**, **Dual-Kawase GPU blur**, and **critically-damped spring animations**.

<p align="center">
  <img src="images/dark-default.png" alt="iOS 27 Liquid Glass Control Center (Default Dark) with macOS-style top menu bar and 86% battery" width="48%" />
  &nbsp;
  <img src="images/light-default.png" alt="iOS 27 Liquid Glass Control Center (Light Mode) with Low Power Mode yellow 42% battery" width="48%" />
</p>

<p align="center">
  <img src="images/dark-clear.png" alt="Ultra-Clear Liquid Glass (0.05) with low battery 14% red icon" width="31%" />
  &nbsp;
  <img src="images/dark-tinted.png" alt="Fully Tinted Liquid Glass (0.95) with charging 68% green battery" width="31%" />
  &nbsp;
  <img src="images/page-appearance.png" alt="Glass & System page with live Clear-to-Tinted Liquid Glass lens slider" width="31%" />
</p>

<p align="center">
  <img src="images/expanded-connectivity.png" alt="Morph-expanded Connectivity sheet" width="48%" />
  &nbsp;
  <img src="images/phone-portrait.png" alt="Portrait touch-first iPhone 7 layout with Dynamic Island and Home Indicator" width="24%" />
</p>

## Features

- **Real WGSL Liquid Glass Shader (`wgpu`)**
  - Continuous-curvature **superellipse squircles**, circles, and capsules rendered via analytical signed-distance fields (SDF) with crisp anti-aliasing at any HiDPI scale.
  - Multi-pass **Dual-Kawase GPU blur** mip chain + bevel **optical lensing refraction** + subtle **chromatic edge dispersion**.
  - **Dynamic touch-reactive specular Fresnel rim** that shifts smoothly as your pointer or finger moves across the glass.
  - **iOS 27 Liquid Glass Material Slider** (`0.0` Ultra-Clear ↔ `0.46` Default ↔ `1.0` Fully Tinted) adjustable live inside the **Glass & System** page, in `config.toml`, or via `control-center set-glass <0..1>`.
  - **Accessibility options**: `reduce_transparency`, `increase_contrast`, and `reduced_motion`.
- **iOS 27 Spring Physics & Gesture Feel**
  - Critically-damped & underdamped spring engine with clamped sub-stepping and velocity preservation on interruption.
  - **Vertical & horizontal capsule sliders** with **rubber-band overscroll stretch** past `0%` / `100%` and iOS 27 **magnifying refractive lens thumbs** that swell when dragged.
  - **Multi-page swipeable layout** with the right-edge **page rail** (*Favorites*, *Now Playing*, *Glass & System*, *Connectivity*, or fully custom pages).
  - **Morph-expanding sheets** for *Connectivity* (6 rows with live sublabels & chevrons), *Now Playing* (album card + progress scrubber + transport), *Focus Modes* (Do Not Disturb, Personal, Work, Sleep), and *Power* (Lock, Sleep, Restart, Shut Down).
- **iOS 27 Top Status Bar + Colour-Changing Battery Icon**
  - Runs as a lightweight **`tiny-skia` + `fontdue`** Wayland `Top`-layer SHM surface (~200 KB overhead, ideal for Arch Linux ARM / iPhone 7).
  - **Authentic battery icon** with the **numeric percentage rendered inside the capsule** and exact iOS 27 colour states:
    | State | Fill Colour | Extra |
    | --- | --- | --- |
    | Charging | System Green (`#30D158`) | Inline lightning bolt |
    | Low Power Mode | System Yellow (`#FFD60A`) | Adaptive dark ink |
    | Low (`<= battery_low_threshold`, default `20%`) | System Red (`#FF453A`) | Crisp white percentage |
    | Normal | White (Dark) / Charcoal (Light) | Contrast-flipped inside ink |
  - Optional **Dynamic Island** pill on portrait phone layouts (shows live media indicator dot and equalizer bars when playing).
- **Optional macOS-Style Menu Bar on Wider Displays**
  - Automatically switches on when `show_macos_menu = true` and the display width reaches `macos_menu_min_width` (default `900` logical px).
  - Displays your app/workspace title (`macos_menu_app_name`), configurable menu items (`macos_menu_items`), Focus glyph, signal bars, Wi-Fi, colour-changing battery, Control Center toggle icon, and right-aligned date/clock.
- **Top-Left, Top-Center & Top-Right Invocation**
  - Configure any combination of `"top-left"`, `"top-center"`, and `"top-right"` swipe-down edge grabbers (and optionally map each edge to a specific opening page), tap/swipe directly on the top status bar thirds, or trigger via IPC/keybind (`control-center toggle`).
- **Live System Backends + Custom TOML Controls**
  - Built-in non-blocking worker thread for **PipeWire (`wpctl` / `pactl`)**, **`brightnessctl` (with `/sys/class/backlight` fallback)**, **NetworkManager (`nmcli`)**, **BlueZ (`bluetoothctl`)**, **MPRIS (`playerctl`)**, and **`/proc` + `/sys/class/power_supply` (with ARM `charge_*` / `capacity` fallbacks)**.
  - Define arbitrary `button`, `toggle`, `slider`, and `stat` tiles backed by shell commands (`command`, `toggle_cmd`, `state_cmd`, `get_cmd`, `set_cmd` with `{value}` / `$CC_VALUE`).
- **Optional Live Refraction via `wlr-screencopy`**
  - Captures a fast one-shot frame of the output before opening so the WGSL shader literally refracts the real windows and wallpaper behind every glass card; gracefully falls back to transparent compositor blur when unavailable.
- **Built-in Demo Window & Headless PNG Renderer**
  - Preview and theme without Wayland hardware backends using `control-center demo` or `control-center render-preview out.png`.

## Dependencies

### Arch Linux / Arch Linux ARM

```bash
sudo pacman -S --needed wayland libxkbcommon vulkan-icd-loader cargo rust pkgconf inter-font
```

Optional runtime backends:

```bash
sudo pacman -S --needed niri wireplumber brightnessctl networkmanager bluez-utils playerctl
```

### Debian / Ubuntu

```bash
sudo apt-get install -y libwayland-dev libxkbcommon-dev libvulkan-dev mesa-vulkan-drivers \
  libegl-dev libgl-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev pkg-config fonts-inter
```

## Build & Install

```bash
git clone https://github.com/desi-vibecoder/control-center.git
cd control-center
cargo build --release
sudo install -Dm755 target/release/control-center /usr/local/bin/control-center
```

Or build an Arch package (`x86_64` & `aarch64`):

```bash
cd packaging/arch
makepkg -si
```

## Running with niri

See [packaging/niri/control-center.kdl](packaging/niri/control-center.kdl):

```kdl
spawn-at-startup "control-center"

layer-rule {
    match namespace="^control-center$"
    background-effect {
        blur true
        xray false
    }
}

binds {
    Mod+C { spawn "control-center" "toggle"; }
    Mod+Shift+C { spawn "control-center" "toggle" "--page" "2"; }
}
```

Or enable the systemd user service:

```bash
systemctl --user enable --now control-center.service
```

## Configuration

On first run, `control-center` generates `~/.config/control-center/config.toml` (or `$XDG_CONFIG_HOME/control-center/config.toml`).

- Desktop + macOS menu bar example: [examples/config.toml](examples/config.toml)
- Portrait touch-first iPhone 7 (Orchard Linux ARM + niri + idock) example: [examples/config-iphone-7.toml](examples/config-iphone-7.toml)

### Custom Slider & Toggle Examples

```toml
[[pages.controls]]
id = "warmth"
kind = "slider"
label = "Night Warmth"
icon = "sun"
color = "#FF9F0A"
orientation = "horizontal"
min = 2500.0
max = 6500.0
default_value = 4500.0
show_value = true
get_cmd = "cat /tmp/cc-warmth 2>/dev/null || echo 4500"
set_cmd = "echo {value} > /tmp/cc-warmth"
width = 4
height = 1

[[pages.controls]]
id = "caffeine"
kind = "toggle"
label = "Caffeine"
icon = "cup"
active_color = "#FF9F0A"
toggle_cmd = "pkill -x hypridle || (hypridle &)"
state_cmd = "! pgrep -x hypridle >/dev/null"
width = 1
height = 1
```

## CLI & IPC Reference

```bash
control-center daemon [--config path] [--demo]
control-center toggle [--page N]
control-center open [--page N]
control-center close
control-center status [--json]
control-center set-glass <0.0..=1.0>
control-center set-theme <dark|light|auto>
control-center expand <connectivity|media|focus|power|none>
control-center reload
control-center quit
control-center demo [--phone]
control-center render-preview <out.png> [--phone] [--island] [--glass 0..1] [--theme dark|light] [--page N] [--expand card] [--battery 0..100] [--charging] [--low-power]
control-center print-config
```

## License

MIT — see [LICENSE](LICENSE).
