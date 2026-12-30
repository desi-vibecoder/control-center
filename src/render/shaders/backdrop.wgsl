struct BackdropUniforms {
    resolution: vec2<f32>,
    time: f32,
    open_progress: f32,
    dim_amount: f32,
    is_dark: f32,
    has_texture: f32,
    transparent_mode: f32,
};

@group(0) @binding(0) var<uniform> u: BackdropUniforms;
@group(0) @binding(1) var bg_tex: texture_2d<f32>;
@group(0) @binding(2) var bg_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 1.0 - (p.y * 0.5 + 0.5));
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
}

fn blob(uv: vec2<f32>, center: vec2<f32>, radius: vec2<f32>, angle: f32) -> f32 {
    let d = uv - center;
    let c = cos(angle);
    let s = sin(angle);
    let r = vec2<f32>(d.x * c - d.y * s, d.x * s + d.y * c) / radius;
    return exp(-dot(r, r) * 1.45);
}

// Rich iOS 27 aurora mesh wallpaper used in Demo mode and when no wallpaper/screencopy texture is attached.
fn aurora_wallpaper(uv: vec2<f32>, is_dark: f32, t: f32) -> vec3<f32> {
    let drift = vec2<f32>(sin(t * 0.14) * 0.03, cos(t * 0.11) * 0.025);
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let p = vec2<f32>((uv.x - 0.5) * aspect + 0.5, uv.y);

    if (is_dark > 0.5) {
        var col = mix(
            vec3<f32>(0.032, 0.042, 0.118),
            vec3<f32>(0.072, 0.028, 0.132),
            uv.y * 0.85 + uv.x * 0.22
        );
        let b1 = blob(p, vec2<f32>(0.22, 0.24) + drift, vec2<f32>(0.48, 0.30), -0.45);
        let b2 = blob(p, vec2<f32>(0.82, 0.16) - drift * 0.8, vec2<f32>(0.42, 0.34), 0.35);
        let b3 = blob(p, vec2<f32>(0.68, 0.62) + drift * 0.6, vec2<f32>(0.50, 0.30), -0.6);
        let b4 = blob(p, vec2<f32>(0.22, 0.78) - drift, vec2<f32>(0.50, 0.32), 0.28);
        let b5 = blob(p, vec2<f32>(0.50, 0.38) + drift * 0.5, vec2<f32>(0.30, 0.18), 0.8);

        col = mix(col, vec3<f32>(0.08, 0.44, 0.98), b1 * 0.82);
        col = mix(col, vec3<f32>(0.98, 0.26, 0.54), b2 * 0.74);
        col = mix(col, vec3<f32>(0.05, 0.80, 0.86), b3 * 0.76);
        col = mix(col, vec3<f32>(0.52, 0.22, 0.96), b4 * 0.76);
        col += vec3<f32>(1.0, 0.66, 0.22) * b5 * 0.52;

        // Crisp sinuous glass silk ribbons behind the Control Center so optical refraction shines!
        let w1 = sin(p.x * 6.5 + p.y * 2.8 + t * 0.18) * 0.095;
        let r1 = exp(-pow((p.y - (0.34 + w1)) * 18.0, 2.0));
        let w2 = cos(p.x * 5.4 - p.y * 3.1 + t * 0.12) * 0.10;
        let r2 = exp(-pow((p.y - (0.60 + w2)) * 16.0, 2.0));
        let w3 = sin(p.x * 4.2 - p.y * 4.5) * 0.07;
        let r3 = exp(-pow((p.x - (0.95 + w3)) * 11.0, 2.0));

        col += vec3<f32>(0.38, 0.76, 1.0) * r1 * 0.36;
        col += vec3<f32>(1.0, 0.42, 0.68) * r2 * 0.32;
        col += vec3<f32>(0.98, 0.78, 0.34) * r3 * 0.22;

        // Defined luminous bokeh accents behind glass cards
        let orb1 = smoothstep(0.11, 0.02, length(p - vec2<f32>(0.98, 0.24)));
        let orb2 = smoothstep(0.10, 0.01, length(p - vec2<f32>(0.84, 0.44)));
        let orb3 = smoothstep(0.12, 0.02, length(p - vec2<f32>(0.96, 0.70)));
        col += vec3<f32>(1.0, 0.62, 0.26) * orb1 * 0.28;
        col += vec3<f32>(0.24, 0.94, 0.72) * orb2 * 0.22;
        col += vec3<f32>(0.98, 0.36, 0.78) * orb3 * 0.26;

        let dither = (hash21(uv * u.resolution) - 0.5) * (1.2 / 255.0);
        return clamp(col + dither, vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        var col = mix(
            vec3<f32>(0.82, 0.89, 0.99),
            vec3<f32>(0.98, 0.86, 0.92),
            uv.y * 0.9
        );
        let b1 = blob(p, vec2<f32>(0.22, 0.22) + drift, vec2<f32>(0.50, 0.34), -0.4);
        let b2 = blob(p, vec2<f32>(0.82, 0.20) - drift * 0.7, vec2<f32>(0.44, 0.38), 0.3);
        let b3 = blob(p, vec2<f32>(0.68, 0.70) + drift * 0.5, vec2<f32>(0.52, 0.34), -0.5);
        let b4 = blob(p, vec2<f32>(0.25, 0.78) - drift, vec2<f32>(0.48, 0.32), 0.2);

        col = mix(col, vec3<f32>(0.24, 0.62, 1.0), b1 * 0.68);
        col = mix(col, vec3<f32>(0.99, 0.46, 0.66), b2 * 0.60);
        col = mix(col, vec3<f32>(0.20, 0.84, 0.72), b3 * 0.60);
        col = mix(col, vec3<f32>(0.70, 0.50, 1.0), b4 * 0.58);

        let w1 = sin(p.x * 6.0 - p.y * 2.5) * 0.09;
        let r1 = exp(-pow((p.y - (0.38 + w1)) * 16.0, 2.0));
        col = mix(col, vec3<f32>(1.0, 0.72, 0.32), r1 * 0.42);
        let w2 = cos(p.x * 5.2 + p.y * 3.0) * 0.08;
        let r2 = exp(-pow((p.y - (0.64 + w2)) * 15.0, 2.0));
        col = mix(col, vec3<f32>(0.24, 0.62, 1.0), r2 * 0.30);

        let dither = (hash21(uv * u.resolution) - 0.5) * (1.0 / 255.0);
        return clamp(col + dither, vec3<f32>(0.0), vec3<f32>(1.0));
    }
}

@fragment
fn fs_scene(in: VsOut) -> @location(0) vec4<f32> {
    var col: vec3<f32>;
    if (u.has_texture > 0.5) {
        col = textureSample(bg_tex, bg_samp, in.uv).rgb;
    } else {
        col = aurora_wallpaper(in.uv, u.is_dark, u.time);
    }
    return vec4<f32>(col, 1.0);
}

@fragment
fn fs_present(in: VsOut) -> @location(0) vec4<f32> {
    if (u.transparent_mode > 0.5) {
        // Wayland compositor-transparent overlay mode (no screencopy snapshot):
        // paint only subtle dim scrim fading in with open_progress.
        let dim_rgb = select(vec3<f32>(0.92, 0.94, 0.98), vec3<f32>(0.02, 0.03, 0.06), u.is_dark > 0.5);
        let a = clamp(u.dim_amount * u.open_progress, 0.0, 0.75);
        return vec4<f32>(dim_rgb * a, a);
    }

    var col = textureSample(bg_tex, bg_samp, in.uv).rgb;
    // Slight background dimming & vignette when Control Center opens, matching iOS 27 focus depth.
    let vig = smoothstep(0.35, 1.3, length((in.uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(1.2, 1.0)));
    let dim = clamp((u.dim_amount + vig * 0.08) * u.open_progress, 0.0, 0.75);
    let dim_target = select(vec3<f32>(0.94, 0.96, 0.99), vec3<f32>(0.02, 0.025, 0.05), u.is_dark > 0.5);
    col = mix(col, dim_target, dim);
    return vec4<f32>(col, 1.0);
}
