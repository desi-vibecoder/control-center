struct AtlasUniforms {
    resolution: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> u: AtlasUniforms;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_samp: sampler;

struct VsIn {
    @builtin(vertex_index) v_idx: u32,
    @location(0) rect: vec4<f32>,   // x, y, w, h (px)
    @location(1) uv_rect: vec4<f32>,// u0, v0, u1, v1
    @location(2) color: vec4<f32>,  // rgba tint
    @location(3) extra: vec4<f32>,  // corner_radius, _pad, _pad, _pad
    @location(4) clip: vec4<f32>,   // x, y, w, h (w <= 0 = disabled)
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) px: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) rect: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) radius: f32,
    @location(5) clip: vec4<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let c = corners[in.v_idx];
    let px = in.rect.xy + c * in.rect.zw;
    let ndc = vec2<f32>(
        (px.x / u.resolution.x) * 2.0 - 1.0,
        1.0 - (px.y / u.resolution.y) * 2.0,
    );
    let uv = vec2<f32>(
        mix(in.uv_rect.x, in.uv_rect.z, c.x),
        mix(in.uv_rect.y, in.uv_rect.w, c.y),
    );
    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.px = px;
    out.uv = uv;
    out.rect = in.rect;
    out.color = in.color;
    out.radius = in.extra.x;
    out.clip = in.clip;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (in.clip.z > 0.0) {
        if (in.px.x < in.clip.x || in.px.y < in.clip.y ||
            in.px.x > in.clip.x + in.clip.z || in.px.y > in.clip.y + in.clip.w) {
            discard;
        }
    }

    var mask = 1.0;
    if (in.radius > 0.5) {
        let half_s = in.rect.zw * 0.5;
        let center = in.rect.xy + half_s;
        let r = min(in.radius, min(half_s.x, half_s.y));
        let q = abs(in.px - center) - (half_s - vec2<f32>(r));
        let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
        let aa = max(fwidth(d), 0.75);
        mask = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, d);
    }

    let texel = textureSample(atlas_tex, atlas_samp, in.uv);
    // Input atlas is premultiplied RGBA
    let out_rgb = texel.rgb * in.color.rgb * in.color.a * mask;
    let out_a = texel.a * in.color.a * mask;
    if (out_a < 0.002) {
        discard;
    }
    return vec4<f32>(out_rgb, out_a);
}
