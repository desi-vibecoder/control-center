struct BlurUniforms {
    texel_size: vec2<f32>,
    offset: f32,
    _pad: f32,
};

@group(0) @binding(0) var<uniform> u: BlurUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var src_samp: sampler;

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

// Dual-Kawase downsample (5 taps)
@fragment
fn fs_down(in: VsOut) -> @location(0) vec4<f32> {
    let hp = u.texel_size * u.offset;
    var sum = textureSample(src_tex, src_samp, in.uv) * 4.0;
    sum += textureSample(src_tex, src_samp, in.uv - hp);
    sum += textureSample(src_tex, src_samp, in.uv + hp);
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(hp.x, -hp.y));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(-hp.x, hp.y));
    return sum * 0.125;
}

// Dual-Kawase upsample (8-tap tent filter for ultra-smooth, halo-free frosted glass)
@fragment
fn fs_up(in: VsOut) -> @location(0) vec4<f32> {
    let hp = u.texel_size * u.offset;
    var sum = textureSample(src_tex, src_samp, in.uv + vec2<f32>(-hp.x * 2.0, 0.0));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(-hp.x, hp.y)) * 2.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(0.0, hp.y * 2.0));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(hp.x, hp.y)) * 2.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(hp.x * 2.0, 0.0));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(hp.x, -hp.y)) * 2.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(0.0, -hp.y * 2.0));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(-hp.x, -hp.y)) * 2.0;
    return sum * (1.0 / 12.0);
}
