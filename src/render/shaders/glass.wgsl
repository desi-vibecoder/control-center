// iOS 27 Liquid Glass SDF shader:
// - Continuous-curvature superellipse squircle geometry
// - Multi-mip frosted blur sampling + optical bevel refraction + micro chromatic dispersion
// - Continuous Clear <-> Tinted material slider (iOS 27 Appearance > Liquid Glass)
// - Dynamic specular Fresnel rim reacting to pointer/touch light position
// - Recessed vertical/horizontal liquid sliders + magnifying glass lens thumb

struct GlassUniforms {
    resolution: vec2<f32>,
    light_pos: vec2<f32>,       // normalized [0..1] dynamic specular highlight origin
    glass_tint: f32,            // 0.0 = Ultra-Clear, 0.46 = iOS 27 Default, 1.0 = Fully Tinted
    refraction: f32,            // 0.0..=2.0
    dispersion: f32,            // 0.0..=1.5
    curvature: f32,             // superellipse exponent (4.0..=5.0)
    is_dark: f32,
    reduce_transparency: f32,
    increase_contrast: f32,
    has_backdrop: f32,
    open_progress: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};

@group(0) @binding(0) var<uniform> u: GlassUniforms;
@group(0) @binding(1) var crisp_tex: texture_2d<f32>;
@group(0) @binding(2) var blur_tex: texture_2d<f32>;
@group(0) @binding(3) var tex_samp: sampler;

struct VsIn {
    @builtin(vertex_index) v_idx: u32,
    @location(0) rect: vec4<f32>,        // x, y, w, h (physical px)
    @location(1) params: vec4<f32>,      // radius, mode (0=glass,1=slider,2=lens,3=solid), fill_amount, alpha
    @location(2) fill_color: vec4<f32>,  // tint/active/solid RGB + blend_strength
    @location(3) extra: vec4<f32>,       // press_amount, orientation (0=vert,1=horiz), shadow_strength, bevel_scale
    @location(4) clip: vec4<f32>,        // clip x, y, w, h (w <= 0 means no clip)
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) px: vec2<f32>,
    @location(1) rect: vec4<f32>,
    @location(2) params: vec4<f32>,
    @location(3) fill_color: vec4<f32>,
    @location(4) extra: vec4<f32>,
    @location(5) clip: vec4<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let pad = 34.0 * max(in.extra.z, 0.35);
    let local = corners[in.v_idx];
    let px = vec2<f32>(
        in.rect.x - pad + local.x * (in.rect.z + pad * 2.0),
        in.rect.y - pad + local.y * (in.rect.w + pad * 2.0),
    );
    let ndc = vec2<f32>(
        (px.x / u.resolution.x) * 2.0 - 1.0,
        1.0 - (px.y / u.resolution.y) * 2.0,
    );
    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.px = px;
    out.rect = in.rect;
    out.params = in.params;
    out.fill_color = in.fill_color;
    out.extra = in.extra;
    out.clip = in.clip;
    return out;
}

// Smooth squircle / pill / circle SDF with exact corner radius clamping.
fn squircle_sdf(p: vec2<f32>, half_size: vec2<f32>, radius: f32, n: f32) -> f32 {
    let r = min(radius, min(half_size.x, half_size.y));
    let is_pill_or_circle = r >= min(half_size.x, half_size.y) - 0.5;
    if (is_pill_or_circle) {
        let q = abs(p) - (half_size - vec2<f32>(r));
        return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
    }
    let inner = half_size - vec2<f32>(r);
    let q = abs(p) - inner;
    let m = max(q, vec2<f32>(0.0));
    let super_d = pow(pow(m.x, n) + pow(m.y, n), 1.0 / n);
    let inside = min(max(q.x, q.y), 0.0);
    return super_d + inside - r;
}

fn sdf_normal(p: vec2<f32>, half_size: vec2<f32>, radius: f32, n: f32) -> vec2<f32> {
    let e = 1.0;
    let dx = squircle_sdf(p + vec2<f32>(e, 0.0), half_size, radius, n)
           - squircle_sdf(p - vec2<f32>(e, 0.0), half_size, radius, n);
    let dy = squircle_sdf(p + vec2<f32>(0.0, e), half_size, radius, n)
           - squircle_sdf(p - vec2<f32>(0.0, e), half_size, radius, n);
    let g = vec2<f32>(dx, dy);
    let len = length(g);
    if (len < 1e-4) {
        return vec2<f32>(0.0, -1.0);
    }
    return g / len;
}

fn boost_saturation(rgb: vec3<f32>, sat: f32) -> vec3<f32> {
    let lum = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    return clamp(mix(vec3<f32>(lum), rgb, sat), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn sample_backdrop(uv: vec2<f32>, blur_mix: f32) -> vec3<f32> {
    let c = clamp(uv, vec2<f32>(0.002), vec2<f32>(0.998));
    let crisp = textureSample(crisp_tex, tex_samp, c).rgb;
    let blurred = textureSample(blur_tex, tex_samp, c).rgb;
    return mix(crisp, blurred, blur_mix);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (in.clip.z > 0.0) {
        if (in.px.x < in.clip.x || in.px.y < in.clip.y ||
            in.px.x > in.clip.x + in.clip.z || in.px.y > in.clip.y + in.clip.w) {
            discard;
        }
    }

    let size = in.rect.zw;
    let half_size = size * 0.5;
    let center = in.rect.xy + half_size;
    let p = in.px - center;
    let radius = in.params.x;
    let mode = i32(round(in.params.y));
    let fill_amt = clamp(in.params.z, 0.0, 1.0);
    let alpha_mul = clamp(in.params.w, 0.0, 1.0);
    let press = clamp(in.extra.x, 0.0, 1.0);
    let horiz = in.extra.y > 0.5;
    let shadow_str = clamp(in.extra.z, 0.0, 2.0);
    let bevel_scale = max(in.extra.w, 0.5);

    let d = squircle_sdf(p, half_size, radius, u.curvature);
    let aa = max(fwidth(d), 0.75);
    let shape_alpha = (1.0 - smoothstep(-aa * 0.6, aa * 0.6, d)) * alpha_mul;

    // Soft ambient shadow fading smoothly to EXACTLY 0 before the quad edge (zero box seam!)
    var shadow_col = vec4<f32>(0.0);
    if (shadow_str > 0.01 && mode != 3) {
        let max_pad = 34.0 * max(shadow_str, 0.35);
        let sd = squircle_sdf(p - vec2<f32>(0.0, 6.0 * bevel_scale), half_size, radius, u.curvature);
        let edge_fade = 1.0 - smoothstep(max_pad * 0.25, max_pad * 0.72, max(sd, 0.0));
        let shadow_a = exp(-max(sd, 0.0) * 0.125) * edge_fade * 0.24 * shadow_str * alpha_mul;
        let shadow_tint = select(vec3<f32>(0.06, 0.09, 0.18), vec3<f32>(0.0, 0.0, 0.02), u.is_dark > 0.5);
        let final_sa = select(shadow_a * 0.45, shadow_a, u.is_dark > 0.5) * (1.0 - shape_alpha);
        shadow_col = vec4<f32>(shadow_tint * final_sa, final_sa);
    }

    if (shape_alpha < 0.002) {
        return shadow_col;
    }

    // Effective iOS 27 material slider (Clear 0.0 <-> Default 0.46 <-> Tinted 1.0)
    let eff_tint = clamp(select(u.glass_tint, max(u.glass_tint, 0.90), u.reduce_transparency > 0.5), 0.0, 1.0);
    let contrast_boost = select(0.0, 0.28, u.increase_contrast > 0.5);

    // Solid / gradient utility shape (mode == 3)
    if (mode == 3) {
        let out_a = shape_alpha * in.fill_color.a;
        return vec4<f32>(in.fill_color.rgb * out_a, out_a);
    }

    let normal = sdf_normal(p, half_size, radius, u.curvature);
    let edge_dist = max(-d, 0.0);
    let uv = in.px / u.resolution;

    // Bevel profile: steeper near the rim for authentic liquid-glass lensing!
    let bevel_w = min(min(half_size.x, half_size.y) * 0.58, 26.0 * bevel_scale);
    let edge_factor = pow(1.0 - clamp(edge_dist / max(bevel_w, 1.0), 0.0, 1.0), 2.0);

    // Optical refraction strength eases down gracefully as user slides toward Tinted
    let refr_strength = u.refraction * (1.0 - eff_tint * 0.58) * select(1.0, 1.85, mode == 2);
    let disp = u.dispersion * (1.0 - eff_tint * 0.72) * 0.0030 * bevel_scale;
    let refr_uv_offset = -normal * edge_factor * (0.022 * refr_strength) * bevel_scale;

    // Mode 2 (lens thumb) gets clear center magnification!
    var center_zoom = vec2<f32>(0.0);
    if (mode == 2) {
        center_zoom = -(p / max(u.resolution, vec2<f32>(1.0))) * 0.42 * u.refraction;
    }

    let blur_mix = select(
        mix(0.14, 1.0, pow(eff_tint, 0.65)),
        mix(0.04, 0.35, eff_tint),
        mode == 2
    );

    var refracted: vec3<f32>;
    if (u.has_backdrop > 0.5) {
        let base_uv = uv + refr_uv_offset + center_zoom;
        let ch_off = normal * edge_factor * disp;
        let r = sample_backdrop(base_uv + ch_off, blur_mix).r;
        let g = sample_backdrop(base_uv, blur_mix).g;
        let b = sample_backdrop(base_uv - ch_off, blur_mix).b;
        refracted = vec3<f32>(r, g, b);
    } else {
        refracted = select(vec3<f32>(0.88, 0.90, 0.95), vec3<f32>(0.11, 0.12, 0.16), u.is_dark > 0.5);
    }

    refracted = boost_saturation(refracted, mix(1.48, 1.08, eff_tint));

    // Distinct iOS 27 Clear (glassy & translucent) <-> Tinted (rich frosted opacity)
    var base_tint_rgb = select(vec3<f32>(0.97, 0.98, 1.0), vec3<f32>(0.07, 0.08, 0.12), u.is_dark > 0.5);
    var base_tint_a = select(
        mix(0.10, 0.84, eff_tint),   // Light mode
        mix(0.05, 0.80, eff_tint),   // Dark mode
        u.is_dark > 0.5
    );

    if (mode == 2) {
        // Magnifying clear glass lens knob on iOS 27 sliders
        base_tint_rgb = vec3<f32>(1.0);
        base_tint_a = mix(0.14, 0.28, eff_tint);
    } else if (mode == 1) {
        base_tint_rgb = select(vec3<f32>(0.08, 0.10, 0.16), vec3<f32>(0.05, 0.06, 0.09), u.is_dark > 0.5);
        base_tint_a = select(mix(0.22, 0.44, eff_tint), mix(0.26, 0.68, eff_tint), u.is_dark > 0.5);
    }

    if (u.has_backdrop < 0.5) {
        base_tint_a = max(base_tint_a, mix(0.42, 0.82, eff_tint));
    }

    var color = mix(refracted, base_tint_rgb, base_tint_a);

    // Optional active/accent glass tint (Wi-Fi blue, Airplane amber, Focus indigo, etc.)
    if (in.fill_color.a > 0.005 && mode != 1) {
        let active_mix = clamp(in.fill_color.a, 0.0, 1.0);
        let saturated = in.fill_color.rgb;
        // Blend vibrantly while preserving subtle glass depth & sheen
        let sheen = 0.06 * (1.0 - uv.y * 0.6);
        color = mix(color, saturated + sheen, active_mix * 0.90);
    }

    // Subtle internal vertical luminance gradient (gives convex physical glass thickness!)
    let top_glow = clamp((-p.y / max(half_size.y, 1.0)) * 0.5 + 0.5, 0.0, 1.0);
    let inner_gloss = select(0.08, 0.055, u.is_dark > 0.5) * (1.0 - eff_tint * 0.42);
    color += vec3<f32>(top_glow * inner_gloss);

    // Crisp recessed liquid slider fill (mode == 1)
    if (mode == 1) {
        let pos_norm = select(
            clamp((half_size.y - p.y) / max(size.y, 1.0), 0.0, 1.0),   // vertical: bottom -> top
            clamp((p.x + half_size.x) / max(size.x, 1.0), 0.0, 1.0),   // horizontal: left -> right
            horiz
        );
        let edge_px = select(
            (fill_amt - pos_norm) * size.y,
            (fill_amt - pos_norm) * size.x,
            horiz
        );
        let fill_mask = smoothstep(-0.9, 0.9, edge_px);
        let liquid_rgb = select(
            vec3<f32>(0.97, 0.98, 1.0),
            in.fill_color.rgb,
            in.fill_color.a > 0.05
        );
        let liquid_a = mix(0.88, 0.97, u.is_dark);
        let fill_shade = liquid_rgb * (0.94 + 0.06 * top_glow);
        color = mix(color, fill_shade, fill_mask * liquid_a);
        // Subtle glossy meniscus line right at the liquid surface
        let meniscus = exp(-pow(edge_px * 0.55, 2.0)) * select(0.0, 0.35, fill_amt > 0.03 && fill_amt < 0.97);
        color += vec3<f32>(meniscus);
    }

    // Touch-reactive dynamic specular light angle (iOS Liquid Glass signature!)
    let light_dir_2d = normalize(u.light_pos * u.resolution - in.px + vec2<f32>(0.001));
    let opp_dir = normalize(vec2<f32>(-0.62, -0.78));
    let rim_dot_primary = pow(clamp(dot(normal, light_dir_2d) * 0.5 + 0.5, 0.0, 1.0), 2.4);
    let rim_dot_opposing = pow(clamp(dot(normal, -opp_dir) * 0.5 + 0.5, 0.0, 1.0), 3.0);
    let rim_band = exp(-pow(edge_dist / (1.35 * bevel_scale), 1.75));
    let inner_rim = exp(-pow((edge_dist - 1.6 * bevel_scale) / (2.6 * bevel_scale), 2.0)) * 0.16;

    let rim_intensity = select(0.55, 0.44, u.is_dark > 0.5)
        * (1.0 - eff_tint * 0.25 + contrast_boost)
        * select(1.0, 1.45, mode == 2);

    let specular_col = mix(vec3<f32>(1.0), vec3<f32>(0.90, 0.96, 1.0), 0.30);
    color += specular_col * rim_band * (0.28 + 0.72 * (rim_dot_primary * 0.72 + rim_dot_opposing * 0.48)) * rim_intensity;
    color += vec3<f32>(1.0) * inner_rim * (1.0 - eff_tint * 0.45);

    // Subtle press brightness flash (matching iOS tactile feedback!)
    color += vec3<f32>(press * 0.13);

    // Micro anti-banding dither
    color += (hash21(in.px) - 0.5) * (1.0 / 255.0);
    color = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));

    let glass_a = select(
        shape_alpha,
        shape_alpha * clamp(mix(0.68, 0.92, eff_tint) + in.fill_color.a * 0.35, 0.0, 1.0),
        u.has_backdrop < 0.5
    );

    // Composite glass over shadow (premultiplied alpha)
    let out_rgb = color * glass_a + shadow_col.rgb * (1.0 - glass_a);
    let out_a = glass_a + shadow_col.a * (1.0 - glass_a);
    return vec4<f32>(out_rgb, out_a);
}
