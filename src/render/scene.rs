use crate::config::{parse_color, Config, ControlConfig, ControlKind, SliderOrientation};
use crate::icons::IconAtlas;
use crate::layout::{
    connectivity_sub_rects, expanded_connectivity_rows, expanded_focus_rows, expanded_power_rows,
    media_transport_rects, ConnItem, Layout, PowerAction, Rect,
};
use crate::state::{AppState, ExpandedCard};
use crate::text::{FontWeight, TextEngine};
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GlassInstance {
    pub rect: [f32; 4],       // x, y, w, h
    pub params: [f32; 4],     // radius, mode (0=glass,1=slider,2=lens,3=solid), fill, alpha
    pub fill_color: [f32; 4], // rgb + blend strength
    pub extra: [f32; 4],      // press, horiz(0/1), shadow, bevel_scale
    pub clip: [f32; 4],       // x, y, w, h (w <= 0 = disabled)
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct AtlasInstance {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub extra: [f32; 4], // corner_radius, 0, 0, 0
    pub clip: [f32; 4],
}

#[derive(Default)]
pub struct SceneBatch {
    pub glass: Vec<GlassInstance>,
    pub icons: Vec<AtlasInstance>,
    pub text: Vec<AtlasInstance>,
}

const NO_CLIP: [f32; 4] = [0.0, 0.0, -1.0, 0.0];

fn hex(s: &str, fallback: [f32; 3]) -> [f32; 3] {
    parse_color(s)
        .map(|c| [c[0], c[1], c[2]])
        .unwrap_or(fallback)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

fn ink_color(is_dark: bool, alpha: f32) -> [f32; 4] {
    if is_dark {
        [1.0, 1.0, 1.0, alpha]
    } else {
        [0.07, 0.09, 0.14, alpha]
    }
}

pub fn build_scene(
    layout: &Layout,
    config: &Config,
    state: &AppState,
    icons: &IconAtlas,
    text: &mut TextEngine,
) -> SceneBatch {
    let mut out = SceneBatch::default();
    let s = layout.scale;
    let is_dark = config.effective_is_dark();
    let open = state.open_spring.value.clamp(0.0, 1.15);
    let open_alpha = open.clamp(0.0, 1.0);
    if open_alpha <= 0.005 {
        return out;
    }

    let expand = state.expand_spring.value.clamp(0.0, 1.12);
    let expand_fade = (1.0 - expand.clamp(0.0, 1.0) * 0.96).max(0.02);
    let slide_offset_y = (1.0 - open) * -42.0 * s;

    // 0. Authentic iOS 27 Top Status Bar (time + focus icon, optional Dynamic Island, signal + Wi-Fi + battery with % inside)
    if config.status_bar.enabled {
        render_ios_status_bar(
            &mut out,
            layout,
            config,
            state,
            icons,
            text,
            is_dark,
            open_alpha,
        );
    }

    // 1. Minimal iOS 27 Top Control Row (+ edit button, live clock/battery pill, Power button)
    if config.layout.show_status_bar {
        let header_alpha = open_alpha * (1.0 - expand.clamp(0.0, 1.0) * 0.65);
        if let Some(mut r) = layout.add_btn {
            r.y += slide_offset_y;
            let rad = r.h * 0.5;
            out.glass.push(GlassInstance {
                rect: [r.x, r.y, r.w, r.h],
                params: [rad, 0.0, 0.0, header_alpha],
                fill_color: [0.0, 0.0, 0.0, 0.0],
                extra: [0.0, 0.0, 0.75, s],
                clip: NO_CLIP,
            });
            push_icon(&mut out.icons, icons, "plus", r.inset(8.5 * s), ink_color(is_dark, 0.92 * header_alpha), NO_CLIP);
        }
        if let Some(mut r) = layout.power_btn {
            r.y += slide_offset_y;
            let rad = r.h * 0.5;
            out.glass.push(GlassInstance {
                rect: [r.x, r.y, r.w, r.h],
                params: [rad, 0.0, 0.0, header_alpha],
                fill_color: [0.0, 0.0, 0.0, 0.0],
                extra: [0.0, 0.0, 0.75, s],
                clip: NO_CLIP,
            });
            push_icon(&mut out.icons, icons, "power", r.inset(8.5 * s), ink_color(is_dark, 0.92 * header_alpha), NO_CLIP);
        }

        // Center status capsule with clock + mini iOS 27 colour-changing battery icon
        let fs = 12.8 * s;
        let clock_w = text.measure(&state.system.clock_text, fs, FontWeight::SemiBold);
        let bat_w = if state.system.battery_pct.is_some() { 34.0 * s } else { 0.0 };
        let gap_w = if bat_w > 0.0 { 10.0 * s } else { 0.0 };
        let pill_w = clock_w + gap_w + bat_w + 26.0 * s;
        let pill_h = 28.0 * s;
        let pill = Rect::new(
            layout.status_rect.x + (layout.status_rect.w - pill_w) * 0.5,
            layout.status_rect.y + (layout.status_rect.h - pill_h) * 0.5 + slide_offset_y,
            pill_w,
            pill_h,
        );
        out.glass.push(GlassInstance {
            rect: [pill.x, pill.y, pill.w, pill.h],
            params: [pill_h * 0.5, 0.0, 0.0, header_alpha * 0.95],
            fill_color: [0.0, 0.0, 0.0, 0.0],
            extra: [0.0, 0.0, 0.5, s * 0.85],
            clip: NO_CLIP,
        });
        let asc = text.ascent(fs, FontWeight::SemiBold);
        let tx = pill.x + 13.0 * s;
        let baseline = pill.y + (pill.h + asc * 0.72) * 0.5;
        push_text_left(
            &mut out.text,
            text,
            &state.system.clock_text,
            tx,
            baseline,
            fs,
            FontWeight::SemiBold,
            ink_color(is_dark, 0.94 * header_alpha),
            NO_CLIP,
        );
        if let Some(pct) = state.system.battery_pct {
            let bx = tx + clock_w + gap_w;
            let bh = 14.0 * s;
            let bw = 29.0 * s;
            let by = pill.y + (pill.h - bh) * 0.5;
            push_ios_battery_icon(
                &mut out,
                icons,
                text,
                Rect::new(bx, by, bw, bh),
                pct,
                state.system.battery_charging,
                state.system.low_power_mode,
                config.status_bar.battery_low_threshold,
                config.status_bar.show_battery_percentage,
                is_dark,
                header_alpha,
                s,
            );
        }
    }

    // 2. Right-edge iOS 27 Page Rail
    if !layout.rail.is_empty() {
        let rail_alpha = open_alpha * (1.0 - expand.clamp(0.0, 1.0) * 0.75);
        let first = layout.rail.first().unwrap().rect;
        let last = layout.rail.last().unwrap().rect;
        let capsule = Rect::new(
            first.x - 1.0 * s,
            first.y - 6.0 * s + slide_offset_y,
            first.w + 2.0 * s,
            (last.y + last.h - first.y) + 12.0 * s,
        );
        out.glass.push(GlassInstance {
            rect: [capsule.x, capsule.y, capsule.w, capsule.h],
            params: [capsule.w * 0.5, 0.0, 0.0, rail_alpha * 0.92],
            fill_color: [0.0, 0.0, 0.0, 0.0],
            extra: [0.0, 0.0, 0.7, s * 0.85],
            clip: NO_CLIP,
        });

        for item in &layout.rail {
            let mut r = item.rect;
            r.y += slide_offset_y;
            let dist = (state.page_spring.value - item.page as f32).abs();
            let active = (1.0 - dist).clamp(0.0, 1.0);
            if active > 0.05 {
                let ind = r.inset(3.0 * s);
                let ind_rgb = if is_dark { [1.0, 1.0, 1.0] } else { [0.08, 0.10, 0.16] };
                out.glass.push(GlassInstance {
                    rect: [ind.x, ind.y, ind.w, ind.h],
                    params: [ind.w * 0.5, 3.0, 0.0, active * 0.18 * rail_alpha],
                    fill_color: [ind_rgb[0], ind_rgb[1], ind_rgb[2], active * 0.18 * rail_alpha],
                    extra: [0.0, 0.0, 0.0, s],
                    clip: NO_CLIP,
                });
            }
            let ic_col = ink_color(is_dark, lerp(0.45, 0.98, active) * rail_alpha);
            push_icon(&mut out.icons, icons, &item.icon, r.inset(8.5 * s), ic_col, NO_CLIP);
        }
    }

    // 3. Page Tiles (with cascade spring entrance + vertical page scroll)
    let scroll_y = state.page_spring.value * layout.page_height;
    let clip = [
        layout.content_clip.x,
        layout.content_clip.y,
        layout.content_clip.w,
        layout.content_clip.h,
    ];

    for (idx, tile) in layout.tiles.iter().enumerate() {
        let mut r = tile.rect;
        r.y -= scroll_y;
        // Skip tiles far offscreen
        if r.y + r.h < layout.content_clip.y - 40.0 * s
            || r.y > layout.content_clip.y + layout.content_clip.h + 40.0 * s
        {
            continue;
        }

        // Subtle iOS Control Center cascade stagger on open
        let stagger = ((idx % 12) as f32) * 0.018;
        let local_open = ((open - stagger) / (1.0 - stagger).max(0.2)).clamp(0.0, 1.12);
        let tile_scale = lerp(0.88, 1.0, local_open);
        let press = state
            .tile_press_springs
            .get(&tile.control.id)
            .map(|p| p.value)
            .unwrap_or(0.0);
        let press_scale = 1.0 - press * 0.055;
        r.y += slide_offset_y + (1.0 - local_open) * 18.0 * s;
        r = r.scaled_around_center(tile_scale * press_scale, tile_scale * press_scale);

        let tile_alpha = open_alpha * expand_fade * local_open.clamp(0.0, 1.0);
        render_tile(
            &mut out,
            &tile.control,
            r,
            s,
            is_dark,
            tile_alpha,
            press,
            clip,
            config,
            state,
            icons,
            text,
        );
    }

    // 4. Expanded Morph Card (Connectivity / Media / Focus / Power)
    if expand > 0.01 {
        if let Some(exp) = state.expanded {
            render_expanded_card(
                &mut out,
                exp,
                layout,
                expand,
                open_alpha,
                is_dark,
                config,
                state,
                icons,
                text,
            );
        }
    }

    // 5. Subtle toast pill when changing settings / reloading config / errors
    if let Some((msg, ts)) = &state.status_toast {
        let age = ts.elapsed().as_secs_f32();
        let fade = if age < 0.15 {
            age / 0.15
        } else if age > 1.8 {
            (1.0 - (age - 1.8) / 0.4).max(0.0)
        } else {
            1.0
        };
        if fade > 0.01 {
            let fs = 12.5 * s;
            let tw = text.measure(msg, fs, FontWeight::Medium);
            let pill_w = (tw + 30.0 * s).min(layout.viewport_w - 40.0 * s);
            let pill_h = 34.0 * s;
            let pill = Rect::new(
                (layout.viewport_w - pill_w) * 0.5,
                layout.viewport_h - pill_h - 28.0 * s,
                pill_w,
                pill_h,
            );
            out.glass.push(GlassInstance {
                rect: [pill.x, pill.y, pill.w, pill.h],
                params: [pill_h * 0.5, 0.0, 0.0, fade],
                fill_color: [0.0, 0.0, 0.0, 0.0],
                extra: [0.0, 0.0, 1.0, s],
                clip: NO_CLIP,
            });
            push_text_centered(
                &mut out.text,
                text,
                msg,
                pill,
                fs,
                FontWeight::Medium,
                ink_color(is_dark, 0.94 * fade),
                NO_CLIP,
            );
        }
    }

    // 6. Signature iOS Home Indicator pill at bottom on portrait phone layout
    if layout.is_phone {
        let hw = (layout.viewport_w * 0.33).clamp(110.0 * s, 160.0 * s);
        let hh = 5.0 * s;
        let hx = (layout.viewport_w - hw) * 0.5;
        let hy = layout.viewport_h - 14.0 * s;
        let rgb = if is_dark { [1.0, 1.0, 1.0] } else { [0.08, 0.10, 0.14] };
        out.glass.push(GlassInstance {
            rect: [hx, hy, hw, hh],
            params: [hh * 0.5, 3.0, 0.0, 1.0],
            fill_color: [rgb[0], rgb[1], rgb[2], 0.58 * open_alpha],
            extra: [0.0, 0.0, 0.0, s],
            clip: NO_CLIP,
        });
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn render_tile(
    out: &mut SceneBatch,
    ctrl: &ControlConfig,
    mut r: Rect,
    s: f32,
    is_dark: bool,
    alpha: f32,
    press: f32,
    clip: [f32; 4],
    config: &Config,
    state: &AppState,
    icons: &IconAtlas,
    text: &mut TextEngine,
) {
    let active_t = state
        .tile_active_springs
        .get(&ctrl.id)
        .map(|sp| sp.value.clamp(0.0, 1.0))
        .unwrap_or(0.0);

    let radius = if ctrl.width == 1 && ctrl.height == 1 {
        r.w.min(r.h) * 0.5 // True iOS 27 circular buttons!
    } else if ctrl.width == 2 && ctrl.height == 1 || ctrl.width == 4 && ctrl.height == 1 {
        r.h * 0.5 // True capsule pill!
    } else {
        (30.0 * s).min(r.w.min(r.h) * 0.34) // Continuous squircle!
    };

    match ctrl.kind {
        ControlKind::Connectivity => {
            out.glass.push(GlassInstance {
                rect: [r.x, r.y, r.w, r.h],
                params: [radius, 0.0, 0.0, alpha],
                fill_color: [0.0, 0.0, 0.0, 0.0],
                extra: [press, 0.0, 1.0, s],
                clip,
            });
            for (item, sr) in connectivity_sub_rects(r, s) {
                let (icon_name, is_on, accent) = conn_visual(item, state);
                let sz = sr.w.min(sr.h) * 0.5;
                out.glass.push(GlassInstance {
                    rect: [sr.x, sr.y, sr.w, sr.h],
                    params: [sz, 0.0, 0.0, alpha],
                    fill_color: [accent[0], accent[1], accent[2], if is_on { 0.96 } else { 0.0 }],
                    extra: [0.0, 0.0, 0.28, s * 0.72],
                    clip,
                });
                let ic_col = if is_on {
                    [1.0, 1.0, 1.0, 0.98 * alpha]
                } else {
                    ink_color(is_dark, 0.72 * alpha)
                };
                push_icon(&mut out.icons, icons, icon_name, sr.inset(sr.w * 0.25), ic_col, clip);
            }
        }
        ControlKind::Media => {
            render_media_card(out, r, s, is_dark, alpha, press, clip, state, icons, text, false);
        }
        ControlKind::Brightness | ControlKind::Volume | ControlKind::LiquidGlass | ControlKind::Slider => {
            let horiz = ctrl.orientation == SliderOrientation::Horizontal
                || (ctrl.width >= 3 && ctrl.height == 1);
            let value = match ctrl.kind {
                ControlKind::Brightness => state.brightness_spring.value.clamp(0.0, 1.0),
                ControlKind::Volume => state.volume_spring.value.clamp(0.0, 1.0),
                ControlKind::LiquidGlass => state.glass_tint_spring.value.clamp(0.0, 1.0),
                _ => state
                    .custom_slider_springs
                    .get(&ctrl.id)
                    .map(|sp| sp.value.clamp(0.0, 1.0))
                    .unwrap_or(((ctrl.default_value - ctrl.min) / (ctrl.max - ctrl.min)).clamp(0.0, 1.0)),
            };
            let drag = state
                .slider_drag_springs
                .get(&ctrl.id)
                .map(|sp| sp.value.clamp(0.0, 1.0))
                .unwrap_or(0.0);
            let stretch = if config.animation.slider_rubber_band {
                state
                    .slider_stretch
                    .get(&ctrl.id)
                    .map(|sp| sp.value)
                    .unwrap_or(0.0)
            } else {
                0.0
            };

            if stretch.abs() > 0.001 {
                let amt = stretch.abs();
                if horiz {
                    r = r.scaled_around_center(1.0 + amt * 0.08, 1.0 - amt * 0.06);
                    r.x += stretch * 10.0 * s;
                } else {
                    r = r.scaled_around_center(1.0 - amt * 0.06, 1.0 + amt * 0.07);
                    r.y -= stretch * 12.0 * s;
                }
            }

            if horiz {
                render_horizontal_slider(
                    out, ctrl, r, s, is_dark, alpha, value, drag, clip, icons, text,
                );
            } else {
                render_vertical_slider(out, ctrl, r, s, is_dark, alpha, value, drag, clip, icons);
            }
        }
        ControlKind::Focus => {
            let active_mode = state
                .system
                .active_focus
                .as_ref()
                .and_then(|id| config.focus_modes.iter().find(|m| &m.id == id));
            let active_bg = active_mode
                .map(|m| hex(&m.color, [0.37, 0.36, 0.90]))
                .unwrap_or([0.37, 0.36, 0.90]);
            let tint = if is_dark { [1.0, 1.0, 1.0] } else { [0.06, 0.08, 0.14] };
            let card_bg = lerp_rgb(tint, active_bg, active_t);
            let card_a = if active_t > 0.01 { active_t * 0.88 } else { 0.0 };

            out.glass.push(GlassInstance {
                rect: [r.x, r.y, r.w, r.h],
                params: [radius, 0.0, 0.0, alpha],
                fill_color: [card_bg[0], card_bg[1], card_bg[2], card_a],
                extra: [press, 0.0, 1.0, s],
                clip,
            });

            // Circular icon badge on left
            let badge_sz = r.h - 22.0 * s;
            let badge = Rect::new(r.x + 10.0 * s, r.y + (r.h - badge_sz) * 0.5, badge_sz, badge_sz);
            let badge_bg = if active_t > 0.2 {
                [1.0, 1.0, 1.0, 0.22 * alpha]
            } else {
                [0.37, 0.36, 0.90, 0.22 * alpha]
            };
            out.glass.push(GlassInstance {
                rect: [badge.x, badge.y, badge.w, badge.h],
                params: [badge_sz * 0.5, 3.0, 0.0, 1.0],
                fill_color: badge_bg,
                extra: [0.0, 0.0, 0.0, s],
                clip,
            });
            let icon_name = active_mode.map(|m| m.icon.as_str()).unwrap_or("moon");
            let ic_col = if active_t > 0.3 {
                [1.0, 1.0, 1.0, alpha]
            } else {
                ink_color(is_dark, 0.92 * alpha)
            };
            push_icon(&mut out.icons, icons, icon_name, badge.inset(badge_sz * 0.23), ic_col, clip);

            let label = active_mode.map(|m| m.label.as_str()).unwrap_or(&ctrl.label);
            let txt_x = badge.x + badge.w + 9.0 * s;
            let max_w = (r.x + r.w - txt_x - 12.0 * s).max(10.0);
            let title_col = if active_t > 0.35 {
                [1.0, 1.0, 1.0, 0.98 * alpha]
            } else {
                ink_color(is_dark, 0.94 * alpha)
            };
            let sub_col = if active_t > 0.35 {
                [1.0, 1.0, 1.0, 0.78 * alpha]
            } else {
                ink_color(is_dark, 0.58 * alpha)
            };
            let title_fs = 12.0 * s;
            if text.measure(label, title_fs, FontWeight::SemiBold) > max_w && label.contains(' ') {
                let words: Vec<&str> = label.split_whitespace().collect();
                let split = (words.len() + 1) / 2;
                let line1 = words[..split].join(" ");
                let line2 = words[split..].join(" ");
                push_text_left(&mut out.text, text, &line1, txt_x, r.y + r.h * 0.43, title_fs, FontWeight::SemiBold, title_col, clip);
                push_text_left(&mut out.text, text, &line2, txt_x, r.y + r.h * 0.69, title_fs, FontWeight::SemiBold, title_col, clip);
            } else {
                let sub = if active_mode.is_some() { "On" } else { "Focus" };
                push_text_left(
                    &mut out.text,
                    text,
                    &text.truncate(label, title_fs, FontWeight::SemiBold, max_w),
                    txt_x,
                    r.y + r.h * 0.44,
                    title_fs,
                    FontWeight::SemiBold,
                    title_col,
                    clip,
                );
                push_text_left(
                    &mut out.text,
                    text,
                    sub,
                    txt_x,
                    r.y + r.h * 0.72,
                    10.6 * s,
                    FontWeight::Regular,
                    sub_col,
                    clip,
                );
            }
        }
        ControlKind::Stat => {
            out.glass.push(GlassInstance {
                rect: [r.x, r.y, r.w, r.h],
                params: [radius, 0.0, 0.0, alpha],
                fill_color: [0.0, 0.0, 0.0, 0.0],
                extra: [press, 0.0, 0.95, s],
                clip,
            });
            let accent = ctrl
                .color
                .as_deref()
                .map(|c| hex(c, [0.19, 0.82, 0.35]))
                .unwrap_or([0.19, 0.82, 0.35]);
            let val_str = stat_value_text(ctrl, state);
            if r.w > r.h * 1.35 {
                let badge_sz = r.h - 22.0 * s;
                let badge = Rect::new(r.x + 12.0 * s, r.y + (r.h - badge_sz) * 0.5, badge_sz, badge_sz);
                let ic_rgb = if is_dark {
                    lerp_rgb(accent, [1.0, 1.0, 1.0], 0.28)
                } else {
                    accent
                };
                out.glass.push(GlassInstance {
                    rect: [badge.x, badge.y, badge.w, badge.h],
                    params: [badge_sz * 0.5, 3.0, 0.0, 1.0],
                    fill_color: [accent[0], accent[1], accent[2], if is_dark { 0.18 * alpha } else { 0.22 * alpha }],
                    extra: [0.0, 0.0, 0.0, s],
                    clip,
                });
                push_icon(
                    &mut out.icons,
                    icons,
                    ctrl.icon.as_deref().unwrap_or("battery"),
                    badge.inset(badge_sz * 0.22),
                    [ic_rgb[0], ic_rgb[1], ic_rgb[2], 0.98 * alpha],
                    clip,
                );
                let tx = badge.x + badge.w + 10.0 * s;
                push_text_left(
                    &mut out.text,
                    text,
                    &ctrl.label,
                    tx,
                    r.y + r.h * 0.42,
                    12.0 * s,
                    FontWeight::Medium,
                    ink_color(is_dark, 0.65 * alpha),
                    clip,
                );
                push_text_left(
                    &mut out.text,
                    text,
                    &val_str,
                    tx,
                    r.y + r.h * 0.74,
                    16.0 * s,
                    FontWeight::SemiBold,
                    ink_color(is_dark, 0.96 * alpha),
                    clip,
                );
            } else {
                let ic_r = Rect::new(r.x + (r.w - 22.0 * s) * 0.5, r.y + r.h * 0.20, 22.0 * s, 22.0 * s);
                push_icon(
                    &mut out.icons,
                    icons,
                    ctrl.icon.as_deref().unwrap_or("battery"),
                    ic_r,
                    [accent[0], accent[1], accent[2], 0.95 * alpha],
                    clip,
                );
                push_text_centered(
                    &mut out.text,
                    text,
                    &val_str,
                    Rect::new(r.x, r.y + r.h * 0.52, r.w, r.h * 0.34),
                    12.5 * s,
                    FontWeight::SemiBold,
                    ink_color(is_dark, 0.94 * alpha),
                    clip,
                );
            }
        }
        _ => {
            // Circular 1x1 button/toggle OR wide 2x1 pill button/toggle
            let accent = ctrl
                .active_color
                .as_deref()
                .or(ctrl.color.as_deref())
                .map(|c| hex(c, [0.04, 0.52, 1.0]))
                .unwrap_or([0.04, 0.52, 1.0]);
            let is_white_accent = accent[0] > 0.9 && accent[1] > 0.9 && accent[2] > 0.9;

            out.glass.push(GlassInstance {
                rect: [r.x, r.y, r.w, r.h],
                params: [radius, 0.0, 0.0, alpha],
                fill_color: [accent[0], accent[1], accent[2], active_t * 0.94],
                extra: [press, 0.0, 0.98, s],
                clip,
            });

            let ic_col = if active_t > 0.45 {
                if is_white_accent {
                    [0.08, 0.09, 0.14, alpha]
                } else {
                    [1.0, 1.0, 1.0, alpha]
                }
            } else {
                ink_color(is_dark, 0.92 * alpha)
            };

            let icon_name = ctrl.icon.as_deref().unwrap_or("sparkle");
            if r.w > r.h * 1.45 {
                let badge_sz = r.h - 20.0 * s;
                let badge = Rect::new(r.x + 11.0 * s, r.y + (r.h - badge_sz) * 0.5, badge_sz, badge_sz);
                out.glass.push(GlassInstance {
                    rect: [badge.x, badge.y, badge.w, badge.h],
                    params: [badge_sz * 0.5, 3.0, 0.0, 1.0],
                    fill_color: if active_t > 0.3 {
                        [1.0, 1.0, 1.0, 0.22 * alpha]
                    } else {
                        [accent[0], accent[1], accent[2], 0.20 * alpha]
                    },
                    extra: [0.0, 0.0, 0.0, s],
                    clip,
                });
                push_icon(&mut out.icons, icons, icon_name, badge.inset(badge_sz * 0.23), ic_col, clip);
                let tx = badge.x + badge.w + 10.0 * s;
                let max_w = (r.x + r.w - tx - 12.0 * s).max(10.0);
                let sub_txt = pill_sublabel(ctrl, config, state);
                let title_y = if sub_txt.is_some() {
                    r.y + r.h * 0.44
                } else {
                    r.y + r.h * 0.58
                };
                push_text_left(
                    &mut out.text,
                    text,
                    &text.truncate(&ctrl.label, 13.0 * s, FontWeight::SemiBold, max_w),
                    tx,
                    title_y,
                    13.0 * s,
                    FontWeight::SemiBold,
                    ic_col,
                    clip,
                );
                if let Some(sub) = sub_txt {
                    push_text_left(
                        &mut out.text,
                        text,
                        &text.truncate(&sub, 10.8 * s, FontWeight::Regular, max_w),
                        tx,
                        r.y + r.h * 0.72,
                        10.8 * s,
                        FontWeight::Regular,
                        if active_t > 0.45 {
                            [1.0, 1.0, 1.0, 0.80 * alpha]
                        } else {
                            ink_color(is_dark, 0.58 * alpha)
                        },
                        clip,
                    );
                }
            } else {
                let pad = r.w.min(r.h) * 0.27;
                push_icon(&mut out.icons, icons, icon_name, r.inset(pad), ic_col, clip);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_vertical_slider(
    out: &mut SceneBatch,
    ctrl: &ControlConfig,
    r: Rect,
    s: f32,
    is_dark: bool,
    alpha: f32,
    value: f32,
    drag: f32,
    clip: [f32; 4],
    icons: &IconAtlas,
) {
    let radius = r.w * 0.42; // Iconic tall iOS capsule slider!
    let accent = ctrl
        .color
        .as_deref()
        .map(|c| hex(c, [0.97, 0.98, 1.0]))
        .unwrap_or([0.97, 0.98, 1.0]);
    let has_custom_color = ctrl.color.is_some();
    out.glass.push(GlassInstance {
        rect: [r.x, r.y, r.w, r.h],
        params: [radius, 1.0, value, alpha],
        fill_color: [
            accent[0],
            accent[1],
            accent[2],
            if has_custom_color { 1.0 } else { 0.0 },
        ],
        extra: [drag * 0.5, 0.0, 1.0, s],
        clip,
    });

    // Dynamic bottom-anchored icon (dark ink when submerged in white liquid fill, light ink over empty dark track!)
    let icon_name = match ctrl.kind {
        ControlKind::Volume => {
            if value < 0.02 {
                "speaker-0"
            } else if value < 0.36 {
                "speaker-1"
            } else if value < 0.72 {
                "speaker-2"
            } else {
                "speaker-3"
            }
        }
        ControlKind::Brightness => "sun",
        _ => ctrl.icon.as_deref().unwrap_or("sliders"),
    };
    let ic_sz = (r.w * 0.40).clamp(20.0 * s, 34.0 * s);
    let ic_pad_bottom = 18.0 * s;
    let ic_rect = Rect::new(
        r.x + (r.w - ic_sz) * 0.5,
        r.y + r.h - ic_sz - ic_pad_bottom,
        ic_sz,
        ic_sz,
    );
    let icon_submerged = value > 0.22;
    let ic_col = if icon_submerged {
        [0.14, 0.16, 0.22, 0.88 * alpha]
    } else {
        ink_color(is_dark, 0.82 * alpha)
    };
    push_icon(&mut out.icons, icons, icon_name, ic_rect, ic_col, clip);
}

#[allow(clippy::too_many_arguments)]
fn render_horizontal_slider(
    out: &mut SceneBatch,
    ctrl: &ControlConfig,
    r: Rect,
    s: f32,
    is_dark: bool,
    alpha: f32,
    value: f32,
    drag: f32,
    clip: [f32; 4],
    icons: &IconAtlas,
    text: &mut TextEngine,
) {
    let radius = r.h * 0.44;
    let accent = match ctrl.kind {
        ControlKind::LiquidGlass => [0.22, 0.62, 1.0],
        _ => ctrl
            .color
            .as_deref()
            .map(|c| hex(c, [0.97, 0.98, 1.0]))
            .unwrap_or([0.97, 0.98, 1.0]),
    };
    let colored = matches!(ctrl.kind, ControlKind::LiquidGlass) || ctrl.color.is_some();

    // Outer glass container for wide labeled slider
    out.glass.push(GlassInstance {
        rect: [r.x, r.y, r.w, r.h],
        params: [radius, 0.0, 0.0, alpha],
        fill_color: [0.0, 0.0, 0.0, 0.0],
        extra: [drag * 0.25, 1.0, 0.95, s],
        clip,
    });

    // Header label + value %
    let icon_name = ctrl.icon.as_deref().unwrap_or("sliders");
    push_icon(
        &mut out.icons,
        icons,
        icon_name,
        Rect::new(r.x + 15.0 * s, r.y + 11.0 * s, 17.0 * s, 17.0 * s),
        ink_color(is_dark, 0.90 * alpha),
        clip,
    );
    push_text_left(
        &mut out.text,
        text,
        &ctrl.label,
        r.x + 38.0 * s,
        r.y + 24.0 * s,
        12.5 * s,
        FontWeight::SemiBold,
        ink_color(is_dark, 0.92 * alpha),
        clip,
    );
    let val_label = if ctrl.kind == ControlKind::LiquidGlass {
        if value < 0.22 {
            "Clear".into()
        } else if value > 0.78 {
            "Tinted".into()
        } else {
            format!("{}%", (value * 100.0).round() as u32)
        }
    } else if ctrl.show_value {
        format!("{}%", (value * 100.0).round() as u32)
    } else {
        String::new()
    };
    if !val_label.is_empty() {
        let vw = text.measure(&val_label, 12.0 * s, FontWeight::Medium);
        push_text_left(
            &mut out.text,
            text,
            &val_label,
            r.x + r.w - vw - 16.0 * s,
            r.y + 24.0 * s,
            12.0 * s,
            FontWeight::Medium,
            ink_color(is_dark, 0.65 * alpha),
            clip,
        );
    }

    // Track bar
    let track_h = 10.0 * s;
    let is_glass_slider = ctrl.kind == ControlKind::LiquidGlass;
    let track = Rect::new(
        r.x + 16.0 * s,
        r.y + r.h - track_h - (if is_glass_slider { 22.0 } else { 19.0 }) * s,
        r.w - 32.0 * s,
        track_h,
    );
    out.glass.push(GlassInstance {
        rect: [track.x, track.y, track.w, track.h],
        params: [track_h * 0.5, 1.0, value, alpha],
        fill_color: [accent[0], accent[1], accent[2], if colored { 1.0 } else { 0.0 }],
        extra: [0.0, 1.0, 0.0, s * 0.65],
        clip,
    });

    if is_glass_slider {
        let cap_fs = 10.0 * s;
        let cap_col = ink_color(is_dark, 0.58 * alpha);
        push_text_left(&mut out.text, text, "Clear", track.x, r.y + r.h - 7.5 * s, cap_fs, FontWeight::Medium, cap_col, clip);
        let tw = text.measure("Tinted", cap_fs, FontWeight::Medium);
        push_text_left(&mut out.text, text, "Tinted", track.x + track.w - tw, r.y + r.h - 7.5 * s, cap_fs, FontWeight::Medium, cap_col, clip);
    }

    // Signature iOS 27 magnifying refractive Liquid Glass lens thumb!
    let lens_w = lerp(30.0 * s, 42.0 * s, drag);
    let lens_h = lerp(21.0 * s, 29.0 * s, drag);
    let cx = track.x + value * track.w;
    let cy = track.y + track.h * 0.5;
    let lens = Rect::new(cx - lens_w * 0.5, cy - lens_h * 0.5, lens_w, lens_h);
    out.glass.push(GlassInstance {
        rect: [lens.x, lens.y, lens.w, lens.h],
        params: [lens_h * 0.5, 2.0, 0.0, alpha],
        fill_color: [1.0, 1.0, 1.0, 0.0],
        extra: [drag * 0.45, 1.0, 0.85, s * 1.0],
        clip,
    });
}

#[allow(clippy::too_many_arguments)]
fn render_media_card(
    out: &mut SceneBatch,
    r: Rect,
    s: f32,
    is_dark: bool,
    alpha: f32,
    press: f32,
    clip: [f32; 4],
    state: &AppState,
    icons: &IconAtlas,
    text: &mut TextEngine,
    expanded: bool,
) {
    let radius = (30.0 * s).min(r.w.min(r.h) * 0.28);
    let wide = r.w > r.h * 1.45 || expanded;
    out.glass.push(GlassInstance {
        rect: [r.x, r.y, r.w, r.h],
        params: [radius, 0.0, 0.0, alpha],
        fill_color: [0.0, 0.0, 0.0, 0.0],
        extra: [press, 0.0, 1.05, s],
        clip,
    });

    // Rounded album artwork placeholder tile with vibrant aurora gradient
    let art_sz = if expanded {
        118.0 * s
    } else if wide {
        64.0 * s
    } else {
        44.0 * s
    };
    let art = if expanded {
        Rect::new(r.x + (r.w - art_sz) * 0.5, r.y + 44.0 * s, art_sz, art_sz)
    } else {
        Rect::new(r.x + 15.0 * s, r.y + 16.0 * s, art_sz, art_sz)
    };
    let art_r = art_sz * 0.22;
    out.glass.push(GlassInstance {
        rect: [art.x, art.y, art.w, art.h],
        params: [art_r, 3.0, 0.0, alpha],
        fill_color: [0.95, 0.30, 0.54, 0.92],
        extra: [0.0, 0.0, 0.45, s],
        clip,
    });
    // Overlay subtle accent orb inside album art placeholder
    let inner_orb = art.inset(art_sz * 0.16);
    out.glass.push(GlassInstance {
        rect: [inner_orb.x, inner_orb.y, inner_orb.w, inner_orb.h],
        params: [inner_orb.w * 0.5, 3.0, 0.0, 0.42 * alpha],
        fill_color: [0.22, 0.55, 1.0, 0.42],
        extra: [0.0, 0.0, 0.0, s],
        clip,
    });
    push_icon(&mut out.icons, icons, "music", art.inset(art_sz * 0.26), [1.0, 1.0, 1.0, 0.92 * alpha], clip);

    // Output badge (top-right subtle AirPlay/speakers glyph)
    if !expanded {
        let out_ic = Rect::new(r.x + r.w - 30.0 * s, r.y + 16.0 * s, 16.0 * s, 16.0 * s);
        push_icon(&mut out.icons, icons, "airdrop", out_ic, ink_color(is_dark, 0.62 * alpha), clip);
    }

    // Track Title & Artist
    let (title_y, artist_y, title_fs, artist_fs) = if expanded {
        (art.y + art.h + 28.0 * s, art.y + art.h + 50.0 * s, 18.0 * s, 14.0 * s)
    } else if wide {
        (art.y + 28.0 * s, art.y + 49.0 * s, 16.0 * s, 13.0 * s)
    } else {
        (art.y + art.h + 24.0 * s, art.y + art.h + 41.0 * s, 13.2 * s, 11.2 * s)
    };

    if expanded {
        push_text_centered(
            &mut out.text,
            text,
            &text.truncate(&state.system.media.title, title_fs, FontWeight::SemiBold, r.w - 36.0 * s),
            Rect::new(r.x + 18.0 * s, title_y - 16.0 * s, r.w - 36.0 * s, 26.0 * s),
            title_fs,
            FontWeight::SemiBold,
            ink_color(is_dark, 0.96 * alpha),
            clip,
        );
        push_text_centered(
            &mut out.text,
            text,
            &text.truncate(&state.system.media.artist, artist_fs, FontWeight::Regular, r.w - 36.0 * s),
            Rect::new(r.x + 18.0 * s, artist_y - 12.0 * s, r.w - 36.0 * s, 22.0 * s),
            artist_fs,
            FontWeight::Regular,
            ink_color(is_dark, 0.64 * alpha),
            clip,
        );
    } else {
        let tx = if wide { art.x + art.w + 14.0 * s } else { r.x + 16.0 * s };
        let max_w = (r.x + r.w - tx - 14.0 * s).max(16.0);
        push_text_left(
            &mut out.text,
            text,
            &text.truncate(&state.system.media.title, title_fs, FontWeight::SemiBold, max_w),
            tx,
            title_y,
            title_fs,
            FontWeight::SemiBold,
            ink_color(is_dark, 0.96 * alpha),
            clip,
        );
        push_text_left(
            &mut out.text,
            text,
            &text.truncate(&state.system.media.artist, artist_fs, FontWeight::Regular, max_w),
            tx,
            artist_y,
            artist_fs,
            FontWeight::Regular,
            ink_color(is_dark, 0.64 * alpha),
            clip,
        );
    }

    // Transport buttons & optional progress scrubber
    let (prev, play, next, scrub) = media_transport_rects(r, s);
    if wide || expanded {
        let progress = if state.system.media.duration_secs > 0.1 {
            (state.system.media.position_secs / state.system.media.duration_secs).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let bar = Rect::new(scrub.x, scrub.y + 2.0 * s, scrub.w, 6.0 * s);
        out.glass.push(GlassInstance {
            rect: [bar.x, bar.y, bar.w, bar.h],
            params: [bar.h * 0.5, 1.0, progress, alpha],
            fill_color: [0.96, 0.97, 1.0, 0.0],
            extra: [0.0, 1.0, 0.0, s * 0.5],
            clip,
        });
    }

    let t_col = ink_color(is_dark, 0.94 * alpha);
    let play_icon = if state.system.media.playing { "pause" } else { "play" };
    push_icon(&mut out.icons, icons, "prev", prev.inset(prev.w * 0.20), t_col, clip);
    push_icon(&mut out.icons, icons, play_icon, play.inset(play.w * 0.14), t_col, clip);
    push_icon(&mut out.icons, icons, "next", next.inset(next.w * 0.20), t_col, clip);
}

#[allow(clippy::too_many_arguments)]
fn render_expanded_card(
    out: &mut SceneBatch,
    exp: ExpandedCard,
    layout: &Layout,
    expand: f32,
    open_alpha: f32,
    is_dark: bool,
    config: &Config,
    state: &AppState,
    icons: &IconAtlas,
    text: &mut TextEngine,
) {
    let s = layout.scale;
    let ea = expand.clamp(0.0, 1.0) * open_alpha;
    let sheet = layout
        .expanded_sheet
        .scaled_around_center(lerp(0.84, 1.0, expand), lerp(0.84, 1.0, expand));

    let title = match exp {
        ExpandedCard::Connectivity => "Connectivity",
        ExpandedCard::Media => "Now Playing",
        ExpandedCard::Focus => "Focus",
        ExpandedCard::Power => "Power",
    };

    if matches!(exp, ExpandedCard::Media) {
        render_media_card(out, sheet, s, is_dark, ea, 0.0, NO_CLIP, state, icons, text, true);
    } else {
        out.glass.push(GlassInstance {
            rect: [sheet.x, sheet.y, sheet.w, sheet.h],
            params: [34.0 * s, 0.0, 0.0, ea],
            fill_color: [0.0, 0.0, 0.0, 0.0],
            extra: [0.0, 0.0, 1.4, s * 1.15],
            clip: NO_CLIP,
        });
        push_text_left(
            &mut out.text,
            text,
            title,
            sheet.x + 22.0 * s,
            sheet.y + 36.0 * s,
            17.0 * s,
            FontWeight::SemiBold,
            ink_color(is_dark, 0.96 * ea),
            NO_CLIP,
        );
    }

    // Close button
    let cr = layout.expanded_close_btn;
    out.glass.push(GlassInstance {
        rect: [cr.x, cr.y, cr.w, cr.h],
        params: [cr.w * 0.5, 0.0, 0.0, ea],
        fill_color: [0.0, 0.0, 0.0, 0.0],
        extra: [0.0, 0.0, 0.4, s * 0.8],
        clip: NO_CLIP,
    });
    push_icon(&mut out.icons, icons, "close", cr.inset(8.0 * s), ink_color(is_dark, 0.88 * ea), NO_CLIP);

    match exp {
        ExpandedCard::Connectivity => {
            for (item, row) in expanded_connectivity_rows(sheet, s) {
                let (icon_name, is_on, accent) = conn_visual(item, state);
                let (label, sub) = conn_labels(item, state);
                let badge_sz = (row.h - 10.0 * s).max(26.0 * s);
                let badge = Rect::new(row.x + 4.0 * s, row.y + (row.h - badge_sz) * 0.5, badge_sz, badge_sz);
                out.glass.push(GlassInstance {
                    rect: [badge.x, badge.y, badge.w, badge.h],
                    params: [badge_sz * 0.5, 0.0, 0.0, ea],
                    fill_color: [accent[0], accent[1], accent[2], if is_on { 0.96 } else { 0.0 }],
                    extra: [0.0, 0.0, 0.2, s * 0.7],
                    clip: NO_CLIP,
                });
                push_icon(
                    &mut out.icons,
                    icons,
                    icon_name,
                    badge.inset(badge_sz * 0.25),
                    if is_on { [1.0, 1.0, 1.0, ea] } else { ink_color(is_dark, 0.72 * ea) },
                    NO_CLIP,
                );
                let tx = badge.x + badge.w + 14.0 * s;
                push_text_left(
                    &mut out.text,
                    text,
                    label,
                    tx,
                    row.y + row.h * 0.44,
                    14.0 * s,
                    FontWeight::SemiBold,
                    ink_color(is_dark, 0.95 * ea),
                    NO_CLIP,
                );
                push_text_left(
                    &mut out.text,
                    text,
                    &sub,
                    tx,
                    row.y + row.h * 0.78,
                    12.0 * s,
                    FontWeight::Regular,
                    ink_color(is_dark, 0.60 * ea),
                    NO_CLIP,
                );
                if matches!(item, ConnItem::Wifi | ConnItem::Bluetooth | ConnItem::AirDrop | ConnItem::Vpn) {
                    let ch_sz = 14.0 * s;
                    push_icon(
                        &mut out.icons,
                        icons,
                        "chevron-right",
                        Rect::new(row.x + row.w - ch_sz - 6.0 * s, row.y + (row.h - ch_sz) * 0.5, ch_sz, ch_sz),
                        ink_color(is_dark, 0.42 * ea),
                        NO_CLIP,
                    );
                }
            }
        }
        ExpandedCard::Focus => {
            for (mode, row) in config
                .focus_modes
                .iter()
                .zip(expanded_focus_rows(sheet, config.focus_modes.len(), s).into_iter())
            {
                let active = state.system.active_focus.as_deref() == Some(mode.id.as_str());
                let accent = hex(&mode.color, [0.37, 0.36, 0.90]);
                out.glass.push(GlassInstance {
                    rect: [row.x, row.y, row.w, row.h],
                    params: [row.h * 0.45, 0.0, 0.0, ea],
                    fill_color: [accent[0], accent[1], accent[2], if active { 0.92 } else { 0.0 }],
                    extra: [0.0, 0.0, 0.3, s * 0.8],
                    clip: NO_CLIP,
                });
                let badge_sz = row.h - 18.0 * s;
                let badge = Rect::new(row.x + 12.0 * s, row.y + (row.h - badge_sz) * 0.5, badge_sz, badge_sz);
                push_icon(
                    &mut out.icons,
                    icons,
                    &mode.icon,
                    badge.inset(badge_sz * 0.14),
                    if active { [1.0, 1.0, 1.0, ea] } else { [accent[0], accent[1], accent[2], ea] },
                    NO_CLIP,
                );
                push_text_left(
                    &mut out.text,
                    text,
                    &mode.label,
                    badge.x + badge.w + 14.0 * s,
                    row.y + row.h * 0.58,
                    14.5 * s,
                    FontWeight::SemiBold,
                    if active { [1.0, 1.0, 1.0, ea] } else { ink_color(is_dark, 0.95 * ea) },
                    NO_CLIP,
                );
                if active {
                    let chk = Rect::new(row.x + row.w - 34.0 * s, row.y + (row.h - 18.0 * s) * 0.5, 18.0 * s, 18.0 * s);
                    push_icon(&mut out.icons, icons, "check", chk, [1.0, 1.0, 1.0, ea], NO_CLIP);
                }
            }
        }
        ExpandedCard::Power => {
            for (action, row) in expanded_power_rows(sheet, s) {
                let (label, icon_name, accent) = match action {
                    PowerAction::Lock => ("Lock Screen", "lock", [0.04, 0.52, 1.0]),
                    PowerAction::Suspend => ("Sleep", "sleep", [0.37, 0.36, 0.90]),
                    PowerAction::Reboot => ("Restart", "reboot", [1.0, 0.62, 0.04]),
                    PowerAction::PowerOff => ("Shut Down", "power", [1.0, 0.27, 0.23]),
                };
                out.glass.push(GlassInstance {
                    rect: [row.x, row.y, row.w, row.h],
                    params: [row.h * 0.45, 0.0, 0.0, ea],
                    fill_color: [accent[0], accent[1], accent[2], 0.22],
                    extra: [0.0, 0.0, 0.25, s * 0.8],
                    clip: NO_CLIP,
                });
                let ic = Rect::new(row.x + 18.0 * s, row.y + (row.h - 22.0 * s) * 0.5, 22.0 * s, 22.0 * s);
                push_icon(&mut out.icons, icons, icon_name, ic, [accent[0], accent[1], accent[2], ea], NO_CLIP);
                push_text_left(
                    &mut out.text,
                    text,
                    label,
                    ic.x + ic.w + 16.0 * s,
                    row.y + row.h * 0.58,
                    15.0 * s,
                    FontWeight::SemiBold,
                    ink_color(is_dark, 0.96 * ea),
                    NO_CLIP,
                );
            }
        }
        ExpandedCard::Media => {}
    }
}

fn conn_visual(item: ConnItem, state: &AppState) -> (&'static str, bool, [f32; 3]) {
    let air = state.system.airplane_on;
    match item {
        ConnItem::Airplane => ("airplane", air, [1.0, 0.62, 0.04]),
        ConnItem::Hotspot => ("hotspot", state.system.hotspot_on && !air, [0.19, 0.82, 0.35]),
        ConnItem::Wifi => ("wifi", state.system.wifi_on && !air, [0.04, 0.52, 1.0]),
        ConnItem::Bluetooth => ("bluetooth", state.system.bt_on && !air, [0.04, 0.52, 1.0]),
        ConnItem::AirDrop => ("airdrop", state.system.airdrop_on && !air, [0.04, 0.52, 1.0]),
        ConnItem::Vpn => ("shield", state.system.custom_active.get("p-vpn").copied().unwrap_or(false), [0.37, 0.36, 0.90]),
    }
}

fn conn_labels(item: ConnItem, state: &AppState) -> (&'static str, String) {
    let air = state.system.airplane_on;
    match item {
        ConnItem::Airplane => ("Airplane Mode", if air { "On".into() } else { "Off".into() }),
        ConnItem::Hotspot => ("Personal Hotspot", if state.system.hotspot_on && !air { "Discoverable".into() } else { "Off".into() }),
        ConnItem::Wifi => ("Wi-Fi", if air { "Off".into() } else { state.system.wifi_ssid.clone() }),
        ConnItem::Bluetooth => ("Bluetooth", if air { "Off".into() } else { state.system.bt_device.clone() }),
        ConnItem::AirDrop => ("AirDrop", if state.system.airdrop_on && !air { state.system.airdrop_mode.clone() } else { "Receiving Off".into() }),
        ConnItem::Vpn => ("VPN", if state.system.custom_active.get("p-vpn").copied().unwrap_or(false) { "Connected".into() } else { "Not Connected".into() }),
    }
}

fn stat_value_text(ctrl: &ControlConfig, state: &AppState) -> String {
    if let Some(custom) = state.system.custom_text.get(&ctrl.id) {
        return custom.clone();
    }
    match ctrl.stat_key.as_deref().unwrap_or("battery") {
        "cpu" => format!("{:.0}%", state.system.cpu_pct),
        "ram" => format!("{:.0}%", state.system.ram_pct),
        "temp" => state
            .system
            .temp_c
            .map(|t| format!("{:.0}°C", t))
            .unwrap_or_else(|| "--°C".into()),
        _ => state
            .system
            .battery_pct
            .map(|b| format!("{}%", (b * 100.0).round() as u32))
            .unwrap_or_else(|| "AC".into()),
    }
}

fn pill_sublabel(ctrl: &ControlConfig, config: &Config, state: &AppState) -> Option<String> {
    if let Some(s) = &ctrl.sublabel {
        return Some(s.clone());
    }
    match ctrl.kind {
        ControlKind::Wifi => Some(if state.system.airplane_on { "Off".into() } else { state.system.wifi_ssid.clone() }),
        ControlKind::Bluetooth => Some(if state.system.airplane_on { "Off".into() } else { state.system.bt_device.clone() }),
        ControlKind::AirDrop => Some(if state.system.airdrop_on { state.system.airdrop_mode.clone() } else { "Off".into() }),
        ControlKind::ThemeToggle | ControlKind::DarkMode => {
            Some(if config.effective_is_dark() { "Dark".into() } else { "Light".into() })
        }
        ControlKind::ReduceTransparency => {
            Some(if config.appearance.reduce_transparency { "High Frost".into() } else { "Dynamic".into() })
        }
        _ => None,
    }
}

fn push_icon(
    dst: &mut Vec<AtlasInstance>,
    icons: &IconAtlas,
    name: &str,
    rect: Rect,
    color: [f32; 4],
    clip: [f32; 4],
) {
    let uv = icons.get(name);
    dst.push(AtlasInstance {
        rect: [rect.x, rect.y, rect.w, rect.h],
        uv: [uv.u0, uv.v0, uv.u1, uv.v1],
        color,
        extra: [0.0; 4],
        clip,
    });
}

#[allow(clippy::too_many_arguments)]
fn push_text_left(
    dst: &mut Vec<AtlasInstance>,
    text: &mut TextEngine,
    s: &str,
    x: f32,
    baseline_y: f32,
    px: f32,
    weight: FontWeight,
    color: [f32; 4],
    clip: [f32; 4],
) {
    let mut pen_x = x.round();
    let by = baseline_y.round();
    for ch in s.chars() {
        let g = text.glyph(ch, px, weight);
        if g.width > 0.0 && g.height > 0.0 {
            let gx = pen_x + g.xmin;
            let gy = by - g.ymin - g.height;
            dst.push(AtlasInstance {
                rect: [gx, gy, g.width, g.height],
                uv: [g.uv.u0, g.uv.v0, g.uv.u1, g.uv.v1],
                color,
                extra: [0.0; 4],
                clip,
            });
        }
        pen_x += g.advance;
    }
}

#[allow(clippy::too_many_arguments)]
fn push_text_centered(
    dst: &mut Vec<AtlasInstance>,
    text: &mut TextEngine,
    s: &str,
    rect: Rect,
    px: f32,
    weight: FontWeight,
    color: [f32; 4],
    clip: [f32; 4],
) {
    let tw = text.measure(s, px, weight);
    let asc = text.ascent(px, weight);
    let x = rect.x + (rect.w - tw) * 0.5;
    let baseline = rect.y + (rect.h + asc * 0.72) * 0.5;
    push_text_left(dst, text, s, x, baseline, px, weight, color, clip);
}

/// Returns `(fill_rgb, text_rgb)` matching exact iOS 27 battery colour behaviour:
/// - Charging -> System Green (#30D158)
/// - Low Power Mode -> System Yellow (#FFD60A)
/// - Low (<= threshold) -> System Red (#FF453A)
/// - Normal -> White in Dark mode / Charcoal in Light mode
pub fn ios_battery_colors(
    pct: f32,
    charging: bool,
    low_power: bool,
    low_threshold: f32,
    is_dark: bool,
) -> ([f32; 3], [f32; 3]) {
    if charging {
        ([0.188, 0.820, 0.345], [0.07, 0.11, 0.08])
    } else if low_power {
        ([1.0, 0.839, 0.039], [0.12, 0.10, 0.04])
    } else if pct <= low_threshold {
        ([1.0, 0.271, 0.227], [1.0, 1.0, 1.0])
    } else if is_dark {
        let txt = if pct >= 0.45 {
            [0.08, 0.09, 0.12]
        } else {
            [1.0, 1.0, 1.0]
        };
        ([0.98, 0.98, 1.0], txt)
    } else {
        let txt = if pct >= 0.45 {
            [1.0, 1.0, 1.0]
        } else {
            [0.08, 0.09, 0.12]
        };
        ([0.11, 0.12, 0.16], txt)
    }
}

#[allow(clippy::too_many_arguments)]
fn push_ios_battery_icon(
    out: &mut SceneBatch,
    icons: &IconAtlas,
    text: &mut TextEngine,
    body: Rect,
    pct: f32,
    charging: bool,
    low_power: bool,
    low_threshold: f32,
    show_pct: bool,
    is_dark: bool,
    alpha: f32,
    s: f32,
) {
    let pct_c = pct.clamp(0.0, 1.0);
    let r = (body.h * 0.34).min(body.w * 0.28);
    let track_rgb = if is_dark {
        [1.0, 1.0, 1.0]
    } else {
        [0.08, 0.10, 0.14]
    };
    let track_a = if is_dark { 0.34 } else { 0.24 } * alpha;

    // Outer unfilled battery capsule
    out.glass.push(GlassInstance {
        rect: [body.x, body.y, body.w, body.h],
        params: [r, 3.0, 0.0, 1.0],
        fill_color: [track_rgb[0], track_rgb[1], track_rgb[2], track_a],
        extra: [0.0, 0.0, 0.0, s],
        clip: NO_CLIP,
    });

    // Right terminal nub/cap
    let nub_w = (body.h * 0.14).max(1.8 * s);
    let nub_h = body.h * 0.40;
    let nub = Rect::new(
        body.x + body.w + 1.4 * s,
        body.y + (body.h - nub_h) * 0.5,
        nub_w,
        nub_h,
    );
    out.glass.push(GlassInstance {
        rect: [nub.x, nub.y, nub.w, nub.h],
        params: [nub_w * 0.6, 3.0, 0.0, 1.0],
        fill_color: [track_rgb[0], track_rgb[1], track_rgb[2], (if is_dark { 0.52 } else { 0.42 }) * alpha],
        extra: [0.0, 0.0, 0.0, s],
        clip: NO_CLIP,
    });

    // Inner colour-changing proportional charge fill (clipped cleanly to capsule!)
    let (fill_rgb, mut txt_rgb) = ios_battery_colors(pct_c, charging, low_power, low_threshold, is_dark);
    let fill_w = (body.w * pct_c).max(r * 1.45).min(body.w);
    let fill_clip = [body.x, body.y, fill_w, body.h];
    out.glass.push(GlassInstance {
        rect: [body.x, body.y, body.w, body.h],
        params: [r, 3.0, 0.0, 1.0],
        fill_color: [fill_rgb[0], fill_rgb[1], fill_rgb[2], alpha],
        extra: [0.0, 0.0, 0.0, s],
        clip: fill_clip,
    });

    // Keep text high-contrast when low/charging/low-power fill covers less than half the capsule
    if pct_c < 0.45 && !matches!((charging, low_power), (false, false)) {
        txt_rgb = if is_dark {
            [1.0, 1.0, 1.0]
        } else {
            [0.08, 0.09, 0.12]
        };
    }

    if show_pct {
        let pct_int = (pct_c * 100.0).round() as u32;
        let label = format!("{pct_int}");
        let fs = if pct_int >= 100 {
            body.h * 0.60
        } else {
            body.h * 0.68
        };
        let shift_x = if charging { -3.0 * s } else { 0.0 };
        push_text_centered(
            &mut out.text,
            text,
            &label,
            Rect::new(body.x + shift_x, body.y + 0.3 * s, body.w, body.h),
            fs,
            FontWeight::SemiBold,
            [txt_rgb[0], txt_rgb[1], txt_rgb[2], 0.98 * alpha],
            NO_CLIP,
        );
    }

    if charging {
        let bs = body.h * 0.66;
        let bx = body.x + body.w - bs - 1.6 * s;
        let by = body.y + (body.h - bs) * 0.5;
        push_icon(
            &mut out.icons,
            icons,
            "bolt",
            Rect::new(bx, by, bs, bs),
            [txt_rgb[0], txt_rgb[1], txt_rgb[2], 0.98 * alpha],
            NO_CLIP,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_ios_status_bar(
    out: &mut SceneBatch,
    layout: &Layout,
    config: &Config,
    state: &AppState,
    icons: &IconAtlas,
    text: &mut TextEngine,
    is_dark: bool,
    alpha: f32,
) {
    let s = layout.scale;
    let bar_h = config.status_bar.height as f32 * s;
    let ink = ink_color(is_dark, 0.96 * alpha);

    // Optional frosted Liquid Glass bar background strip
    if config.status_bar.glass_background {
        out.glass.push(GlassInstance {
            rect: [0.0, 0.0, layout.viewport_w, bar_h],
            params: [0.0, 0.0, 0.0, alpha * 0.92],
            fill_color: [0.0, 0.0, 0.0, 0.0],
            extra: [0.0, 0.0, 0.0, s * 0.8],
            clip: NO_CLIP,
        });
    }

    let pad_x = (if layout.is_phone { 24.0 } else { 20.0 }) * s;
    let cy = bar_h * 0.5;
    let logical_w = layout.viewport_w / s;
    let show_mac_menu = config.status_bar.show_macos_menu
        && !layout.is_phone
        && logical_w >= config.status_bar.macos_menu_min_width as f32;

    // Left: Either macOS-style menu bar (wide displays) OR iOS 27 clock + focus icon
    if show_mac_menu {
        let fs = 13.2 * s;
        let asc = text.ascent(fs, FontWeight::SemiBold);
        let mut lx = pad_x;
        let logo_sz = 14.0 * s;
        push_icon(
            &mut out.icons,
            icons,
            "sparkle",
            Rect::new(lx, cy - logo_sz * 0.5, logo_sz, logo_sz),
            ink,
            NO_CLIP,
        );
        lx += logo_sz + 14.0 * s;
        if !config.status_bar.macos_menu_app_name.is_empty() {
            let aw = text.measure(&config.status_bar.macos_menu_app_name, fs, FontWeight::SemiBold);
            push_text_left(
                &mut out.text,
                text,
                &config.status_bar.macos_menu_app_name,
                lx,
                cy + asc * 0.36,
                fs,
                FontWeight::SemiBold,
                ink,
                NO_CLIP,
            );
            lx += aw + 18.0 * s;
        }
        let item_ink = ink_color(is_dark, 0.86 * alpha);
        for item in &config.status_bar.macos_menu_items {
            let iw = text.measure(&item.label, fs, FontWeight::Medium);
            push_text_left(
                &mut out.text,
                text,
                &item.label,
                lx,
                cy + asc * 0.36,
                fs,
                FontWeight::Medium,
                item_ink,
                NO_CLIP,
            );
            lx += iw + 16.0 * s;
        }
    } else if config.status_bar.show_clock {
        let fs = (if layout.is_phone { 15.0 } else { 13.5 }) * s;
        let asc = text.ascent(fs, FontWeight::SemiBold);
        let cw = text.measure(&state.system.clock_text, fs, FontWeight::SemiBold);
        push_text_left(
            &mut out.text,
            text,
            &state.system.clock_text,
            pad_x,
            cy + asc * 0.36,
            fs,
            FontWeight::SemiBold,
            ink,
            NO_CLIP,
        );
        if config.status_bar.show_focus_icon {
            if let Some(fid) = &state.system.active_focus {
                let ic = config
                    .focus_modes
                    .iter()
                    .find(|m| &m.id == fid)
                    .map(|m| m.icon.as_str())
                    .unwrap_or("moon");
                let sz = 12.5 * s;
                push_icon(
                    &mut out.icons,
                    icons,
                    ic,
                    Rect::new(pad_x + cw + 5.5 * s, cy - sz * 0.5, sz, sz),
                    ink,
                    NO_CLIP,
                );
            }
        }
    }

    // Center: Optional Dynamic Island capsule
    if config.status_bar.show_dynamic_island {
        let iw = (if layout.is_phone { 112.0 } else { 128.0 }) * s;
        let ih = (bar_h * 0.68).clamp(20.0 * s, 30.0 * s);
        let ir = Rect::new((layout.viewport_w - iw) * 0.5, cy - ih * 0.5, iw, ih);
        out.glass.push(GlassInstance {
            rect: [ir.x, ir.y, ir.w, ir.h],
            params: [ih * 0.5, 3.0, 0.0, 1.0],
            fill_color: [0.02, 0.02, 0.03, 0.96 * alpha],
            extra: [0.0, 0.0, 0.4, s],
            clip: NO_CLIP,
        });
        if state.system.media.playing {
            let dot = 6.5 * s;
            out.glass.push(GlassInstance {
                rect: [ir.x + 12.0 * s, cy - dot * 0.5, dot, dot],
                params: [dot * 0.5, 3.0, 0.0, 1.0],
                fill_color: [0.95, 0.30, 0.54, 0.95 * alpha],
                extra: [0.0, 0.0, 0.0, s],
                clip: NO_CLIP,
            });
            // Mini audio waveform bars on right side of island
            for i in 0..3 {
                let bh = (5.0 + ((i + 1) % 3) as f32 * 3.5) * s;
                let bx = ir.x + ir.w - (19.0 - i as f32 * 4.2) * s;
                out.glass.push(GlassInstance {
                    rect: [bx, cy - bh * 0.5, 2.3 * s, bh],
                    params: [1.1 * s, 3.0, 0.0, 1.0],
                    fill_color: [0.98, 0.45, 0.66, 0.95 * alpha],
                    extra: [0.0, 0.0, 0.0, s],
                    clip: NO_CLIP,
                });
            }
        }
    }

    // Right: (macOS date/time on wide displays) + Control Center icon + Battery (% inside, colour changing) + Wi-Fi + Signal
    let mut rx = layout.viewport_w - pad_x;
    if show_mac_menu && config.status_bar.show_clock {
        let fs = 12.8 * s;
        let stamp = format!("{}  {}", state.system.date_text, state.system.clock_text);
        let tw = text.measure(&stamp, fs, FontWeight::Medium);
        let asc = text.ascent(fs, FontWeight::Medium);
        rx -= tw;
        push_text_left(
            &mut out.text,
            text,
            &stamp,
            rx,
            cy + asc * 0.36,
            fs,
            FontWeight::Medium,
            ink,
            NO_CLIP,
        );
        rx -= 13.0 * s;

        let cc_sz = 14.0 * s;
        rx -= cc_sz;
        push_icon(
            &mut out.icons,
            icons,
            "sliders",
            Rect::new(rx, cy - cc_sz * 0.5, cc_sz, cc_sz),
            ink,
            NO_CLIP,
        );
        rx -= 12.0 * s;
    }

    if config.status_bar.show_battery {
        if let Some(pct) = state.system.battery_pct {
            let bh = (if layout.is_phone { 13.5 } else { 13.0 }) * s;
            let bw = bh * 2.12;
            let nub_pad = 3.6 * s;
            rx -= bw + nub_pad;
            push_ios_battery_icon(
                out,
                icons,
                text,
                Rect::new(rx, cy - bh * 0.5, bw, bh),
                pct,
                state.system.battery_charging,
                state.system.low_power_mode,
                config.status_bar.battery_low_threshold,
                config.status_bar.show_battery_percentage,
                is_dark,
                alpha,
                s,
            );
            rx -= 9.0 * s;
        }
    }

    if state.system.airplane_on {
        let sz = 14.5 * s;
        rx -= sz;
        push_icon(&mut out.icons, icons, "airplane", Rect::new(rx, cy - sz * 0.5, sz, sz), ink, NO_CLIP);
    } else {
        if config.status_bar.show_wifi {
            let sz = 15.0 * s;
            rx -= sz;
            let w_col = if state.system.wifi_on {
                ink
            } else {
                ink_color(is_dark, 0.34 * alpha)
            };
            push_icon(&mut out.icons, icons, "wifi", Rect::new(rx, cy - sz * 0.5, sz, sz), w_col, NO_CLIP);
            rx -= 8.0 * s;
        }
        if config.status_bar.show_signal {
            let bar_w = 2.8 * s;
            let gap = 1.9 * s;
            let total_w = 4.0 * bar_w + 3.0 * gap;
            rx -= total_w;
            let max_h = 11.5 * s;
            let base_y = cy + max_h * 0.5;
            let active_bars = state.system.signal_bars.min(4);
            let rgb = if is_dark { [1.0, 1.0, 1.0] } else { [0.07, 0.09, 0.14] };
            for i in 0..4u8 {
                let bh = max_h * (0.36 + i as f32 * 0.21);
                let ba = if i < active_bars { 0.96 } else { 0.30 } * alpha;
                out.glass.push(GlassInstance {
                    rect: [rx + i as f32 * (bar_w + gap), base_y - bh, bar_w, bh],
                    params: [1.1 * s, 3.0, 0.0, 1.0],
                    fill_color: [rgb[0], rgb[1], rgb[2], ba],
                    extra: [0.0, 0.0, 0.0, s],
                    clip: NO_CLIP,
                });
            }
            rx -= 9.0 * s;
        }
    }

    if show_mac_menu && config.status_bar.show_focus_icon {
        if let Some(fid) = &state.system.active_focus {
            let ic = config
                .focus_modes
                .iter()
                .find(|m| &m.id == fid)
                .map(|m| m.icon.as_str())
                .unwrap_or("moon");
            let sz = 12.8 * s;
            rx -= sz;
            push_icon(&mut out.icons, icons, ic, Rect::new(rx, cy - sz * 0.5, sz, sz), ink, NO_CLIP);
        }
    }
}
