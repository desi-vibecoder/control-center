pub mod scene;

use crate::config::Config;
use crate::icons::IconAtlas;
use crate::layout::Layout;
use crate::render::scene::{build_scene, AtlasInstance, GlassInstance};
use crate::state::AppState;
use crate::text::TextEngine;
use bytemuck::{Pod, Zeroable};
use std::path::Path;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct BackdropUniforms {
    resolution: [f32; 2],
    time: f32,
    open_progress: f32,
    dim_amount: f32,
    is_dark: f32,
    has_texture: f32,
    transparent_mode: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct BlurUniforms {
    texel_size: [f32; 2],
    offset: f32,
    _pad: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct GlassUniforms {
    resolution: [f32; 2],
    light_pos: [f32; 2],
    glass_tint: f32,
    refraction: f32,
    dispersion: f32,
    curvature: f32,
    is_dark: f32,
    reduce_transparency: f32,
    increase_contrast: f32,
    has_backdrop: f32,
    open_progress: f32,
    _pad: [f32; 3],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct AtlasUniforms {
    resolution: [f32; 2],
    _pad: [f32; 2],
}

struct BlurTargets {
    width: u32,
    height: u32,
    scene_view: wgpu::TextureView,
    mip_views: Vec<(u32, u32, wgpu::TextureView)>, // [half, quarter, eighth]
    up_half_view: wgpu::TextureView,
    up_quarter_view: wgpu::TextureView,
}

pub struct Renderer {
    pub instance: wgpu::Instance,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub format: wgpu::TextureFormat,
    sampler: wgpu::Sampler,

    backdrop_scene_pipe: wgpu::RenderPipeline,
    backdrop_present_pipe: wgpu::RenderPipeline,
    backdrop_bgl: wgpu::BindGroupLayout,
    backdrop_ub: wgpu::Buffer,
    wallpaper_tex: Option<wgpu::Texture>,
    wallpaper_view: wgpu::TextureView,
    has_custom_backdrop: bool,

    blur_down_pipe: wgpu::RenderPipeline,
    blur_up_pipe: wgpu::RenderPipeline,
    blur_bgl: wgpu::BindGroupLayout,
    blur_targets: BlurTargets,

    glass_pipe: wgpu::RenderPipeline,
    glass_bgl: wgpu::BindGroupLayout,
    glass_ub: wgpu::Buffer,
    glass_vbuf: wgpu::Buffer,
    glass_cap: usize,

    atlas_pipe: wgpu::RenderPipeline,
    atlas_bgl: wgpu::BindGroupLayout,
    atlas_ub: wgpu::Buffer,
    icon_tex: wgpu::Texture,
    icon_bg: wgpu::BindGroup,
    text_tex: wgpu::Texture,
    text_bg: wgpu::BindGroup,
    icon_vbuf: wgpu::Buffer,
    icon_cap: usize,
    text_vbuf: wgpu::Buffer,
    text_cap: usize,

    pub icons: IconAtlas,
    pub text: TextEngine,
}

impl Renderer {
    pub fn new_headless(width: u32, height: u32, config: &Config) -> Result<Self, String> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..Default::default()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                force_fallback_adapter: true,
                compatible_surface: None,
                ..Default::default()
            }))
        })
        .ok_or_else(|| "No compatible wgpu Vulkan/GLES adapter found".to_string())?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("control-center-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .map_err(|e| format!("request_device failed: {e}"))?;

        Self::init(
            instance,
            device,
            queue,
            wgpu::TextureFormat::Rgba8Unorm,
            width,
            height,
            config,
        )
    }

    pub fn new_with_adapter(
        instance: wgpu::Instance,
        adapter: &wgpu::Adapter,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        config: &Config,
    ) -> Result<Self, String> {
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("control-center-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .map_err(|e| format!("request_device failed: {e}"))?;

        Self::init(instance, device, queue, format, width, height, config)
    }

    fn init(
        instance: wgpu::Instance,
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        config: &Config,
    ) -> Result<Self, String> {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        // Icon + Text atlases
        let mut icons = IconAtlas::new();
        for p in &config.pages {
            for c in &p.controls {
                if let Some(path) = &c.icon_path {
                    icons.insert_image_file(path, path);
                }
            }
        }
        let icon_tex = create_rgba_texture(&device, &queue, icons.width, icons.height, &icons.rgba, "icon-atlas");
        let text = TextEngine::new(config.appearance.font_path.as_deref());
        let text_tex = create_rgba_texture(&device, &queue, text.width, text.height, &text.rgba, "text-atlas");

        let dummy_bg = create_rgba_texture(&device, &queue, 1, 1, &[0, 0, 0, 255], "dummy-bg");
        let wallpaper_view = dummy_bg.create_view(&wgpu::TextureViewDescriptor::default());

        // Shader modules
        let backdrop_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("backdrop-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/backdrop.wgsl").into()),
        });
        let blur_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blur-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/blur.wgsl").into()),
        });
        let glass_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/glass.wgsl").into()),
        });
        let atlas_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("atlas-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/atlas.wgsl").into()),
        });

        // Backdrop pipelines
        let backdrop_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("backdrop-bgl"),
            entries: &[
                uniform_entry(0),
                tex_entry(1),
                samp_entry(2),
            ],
        });
        let backdrop_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("backdrop-pl"),
            bind_group_layouts: &[&backdrop_bgl],
            push_constant_ranges: &[],
        });
        let backdrop_scene_pipe = fullscreen_pipeline(
            &device,
            &backdrop_pl,
            &backdrop_mod,
            "fs_scene",
            wgpu::TextureFormat::Rgba8Unorm,
            false,
            "backdrop-scene-pipe",
        );
        let backdrop_present_pipe = fullscreen_pipeline(
            &device,
            &backdrop_pl,
            &backdrop_mod,
            "fs_present",
            format,
            true,
            "backdrop-present-pipe",
        );
        let backdrop_ub = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("backdrop-ub"),
            size: std::mem::size_of::<BackdropUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Blur pipelines
        let blur_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blur-bgl"),
            entries: &[uniform_entry(0), tex_entry(1), samp_entry(2)],
        });
        let blur_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blur-pl"),
            bind_group_layouts: &[&blur_bgl],
            push_constant_ranges: &[],
        });
        let blur_down_pipe = fullscreen_pipeline(
            &device,
            &blur_pl,
            &blur_mod,
            "fs_down",
            wgpu::TextureFormat::Rgba8Unorm,
            false,
            "blur-down-pipe",
        );
        let blur_up_pipe = fullscreen_pipeline(
            &device,
            &blur_pl,
            &blur_mod,
            "fs_up",
            wgpu::TextureFormat::Rgba8Unorm,
            false,
            "blur-up-pipe",
        );

        // Glass pipeline
        let glass_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass-bgl"),
            entries: &[uniform_entry(0), tex_entry(1), tex_entry(2), samp_entry(3)],
        });
        let glass_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass-pl"),
            bind_group_layouts: &[&glass_bgl],
            push_constant_ranges: &[],
        });
        let glass_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glass-pipe"),
            layout: Some(&glass_pl),
            vertex: wgpu::VertexState {
                module: &glass_mod,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<GlassInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x4,
                        2 => Float32x4,
                        3 => Float32x4,
                        4 => Float32x4,
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &glass_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let glass_ub = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass-ub"),
            size: std::mem::size_of::<GlassUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let glass_cap = 128;
        let glass_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass-vbuf"),
            size: (glass_cap * std::mem::size_of::<GlassInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Atlas pipeline (icons + text)
        let atlas_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atlas-bgl"),
            entries: &[uniform_entry(0), tex_entry(1), samp_entry(2)],
        });
        let atlas_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("atlas-pl"),
            bind_group_layouts: &[&atlas_bgl],
            push_constant_ranges: &[],
        });
        let atlas_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("atlas-pipe"),
            layout: Some(&atlas_pl),
            vertex: wgpu::VertexState {
                module: &atlas_mod,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<AtlasInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x4,
                        2 => Float32x4,
                        3 => Float32x4,
                        4 => Float32x4,
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &atlas_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let atlas_ub = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("atlas-ub"),
            size: std::mem::size_of::<AtlasUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let icon_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("icon-bg"),
            layout: &atlas_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: atlas_ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&icon_tex.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let text_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("text-bg"),
            layout: &atlas_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: atlas_ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&text_tex.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let icon_cap = 256;
        let icon_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("icon-vbuf"),
            size: (icon_cap * std::mem::size_of::<AtlasInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let text_cap = 1024;
        let text_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("text-vbuf"),
            size: (text_cap * std::mem::size_of::<AtlasInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let blur_targets = create_blur_targets(&device, width.max(16), height.max(16));

        let mut renderer = Self {
            instance,
            device,
            queue,
            format,
            sampler,
            backdrop_scene_pipe,
            backdrop_present_pipe,
            backdrop_bgl,
            backdrop_ub,
            wallpaper_tex: Some(dummy_bg),
            wallpaper_view,
            has_custom_backdrop: false,
            blur_down_pipe,
            blur_up_pipe,
            blur_bgl,
            blur_targets,
            glass_pipe,
            glass_bgl,
            glass_ub,
            glass_vbuf,
            glass_cap,
            atlas_pipe,
            atlas_bgl,
            atlas_ub,
            icon_tex,
            icon_bg,
            text_tex,
            text_bg,
            icon_vbuf,
            icon_cap,
            text_vbuf,
            text_cap,
            icons,
            text,
        };

        if let Some(wp) = &config.appearance.wallpaper_path {
            let _ = renderer.load_backdrop_file(wp);
        }
        Ok(renderer)
    }

    pub fn load_backdrop_file(&mut self, path: &str) -> Result<(), String> {
        let img = image::open(path)
            .map_err(|e| format!("Failed to open backdrop {path}: {e}"))?
            .to_rgba8();
        self.set_backdrop_rgba(img.width(), img.height(), &img);
        Ok(())
    }

    pub fn set_backdrop_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) {
        if width == 0 || height == 0 {
            return;
        }
        let tex = create_rgba_texture(&self.device, &self.queue, width, height, rgba, "backdrop-tex");
        self.wallpaper_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.wallpaper_tex = Some(tex);
        self.has_custom_backdrop = true;
    }

    pub fn clear_backdrop(&mut self) {
        self.has_custom_backdrop = false;
    }

    pub fn ensure_size(&mut self, width: u32, height: u32) {
        let w = width.max(16);
        let h = height.max(16);
        if self.blur_targets.width != w || self.blur_targets.height != h {
            self.blur_targets = create_blur_targets(&self.device, w, h);
        }
    }

    pub fn render_to_view(
        &mut self,
        target_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        layout: &Layout,
        config: &Config,
        state: &AppState,
        transparent_overlay: bool,
    ) {
        let w = width.max(16);
        let h = height.max(16);
        self.ensure_size(w, h);

        let batch = build_scene(layout, config, state, &self.icons, &mut self.text);

        // Upload text atlas if new glyphs were rasterized
        if self.text.dirty {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.text_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &self.text.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * self.text.width),
                    rows_per_image: Some(self.text.height),
                },
                wgpu::Extent3d {
                    width: self.text.width,
                    height: self.text.height,
                    depth_or_array_layers: 1,
                },
            );
            self.text.dirty = false;
        }

        self.upload_instances(&batch.glass, &batch.icons, &batch.text);

        let has_backdrop = !transparent_overlay || self.has_custom_backdrop;
        let is_dark = if config.effective_is_dark() { 1.0 } else { 0.0 };
        let open_p = state.open_spring.value.clamp(0.0, 1.0);
        let time = state.start_time.elapsed().as_secs_f32();

        let backdrop_u = BackdropUniforms {
            resolution: [w as f32, h as f32],
            time,
            open_progress: open_p,
            dim_amount: config.appearance.backdrop_dim,
            is_dark,
            has_texture: if self.has_custom_backdrop { 1.0 } else { 0.0 },
            transparent_mode: if has_backdrop { 0.0 } else { 1.0 },
        };
        self.queue
            .write_buffer(&self.backdrop_ub, 0, bytemuck::bytes_of(&backdrop_u));

        let glass_u = GlassUniforms {
            resolution: [w as f32, h as f32],
            light_pos: [state.light_pos_x.value, state.light_pos_y.value],
            glass_tint: state.glass_tint_spring.value.clamp(0.0, 1.0),
            refraction: config.appearance.refraction,
            dispersion: config.appearance.dispersion,
            curvature: config.appearance.corner_curvature,
            is_dark,
            reduce_transparency: if config.appearance.reduce_transparency { 1.0 } else { 0.0 },
            increase_contrast: if config.appearance.increase_contrast { 1.0 } else { 0.0 },
            has_backdrop: if has_backdrop { 1.0 } else { 0.0 },
            open_progress: open_p,
            _pad: [0.0; 3],
        };
        self.queue
            .write_buffer(&self.glass_ub, 0, bytemuck::bytes_of(&glass_u));

        let atlas_u = AtlasUniforms {
            resolution: [w as f32, h as f32],
            _pad: [0.0; 2],
        };
        self.queue
            .write_buffer(&self.atlas_ub, 0, bytemuck::bytes_of(&atlas_u));

        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("cc-frame-enc"),
        });

        let scene_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene-bg"),
            layout: &self.backdrop_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.backdrop_ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.wallpaper_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });

        if has_backdrop {
            // 1) Draw backdrop (wallpaper or procedural iOS 27 aurora) into offscreen scene_view
            {
                let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("scene-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.blur_targets.scene_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                rp.set_pipeline(&self.backdrop_scene_pipe);
                rp.set_bind_group(0, &scene_bg, &[]);
                rp.draw(0..3, 0..1);
            }

            // 2) Dual-Kawase downsample: scene -> half -> quarter -> eighth
            let blur_scale = config.appearance.blur_radius * (0.9 + state.glass_tint_spring.value * 0.9);
            let mips = &self.blur_targets.mip_views;
            self.run_blur_pass(&mut enc, &self.blur_down_pipe, &self.blur_targets.scene_view, w, h, &mips[0].2, 1.35 * blur_scale);
            self.run_blur_pass(&mut enc, &self.blur_down_pipe, &mips[0].2, mips[0].0, mips[0].1, &mips[1].2, 1.8 * blur_scale);
            self.run_blur_pass(&mut enc, &self.blur_down_pipe, &mips[1].2, mips[1].0, mips[1].1, &mips[2].2, 2.2 * blur_scale);

            // 3) Dual-Kawase upsample: eighth -> quarter -> half
            self.run_blur_pass(&mut enc, &self.blur_up_pipe, &mips[2].2, mips[2].0, mips[2].1, &self.blur_targets.up_quarter_view, 1.5 * blur_scale);
            self.run_blur_pass(&mut enc, &self.blur_up_pipe, &self.blur_targets.up_quarter_view, mips[1].0, mips[1].1, &self.blur_targets.up_half_view, 1.4 * blur_scale);
        }

        let present_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("present-bg"),
            layout: &self.backdrop_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.backdrop_ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.blur_targets.scene_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });

        let glass_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass-bg"),
            layout: &self.glass_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.glass_ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.blur_targets.scene_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.blur_targets.up_half_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });

        // 4) Final composite pass onto target_view
        {
            let clear = if has_backdrop {
                wgpu::Color::BLACK
            } else {
                wgpu::Color::TRANSPARENT
            };
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("present-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            rp.set_pipeline(&self.backdrop_present_pipe);
            rp.set_bind_group(0, &present_bg, &[]);
            rp.draw(0..3, 0..1);

            if !batch.glass.is_empty() {
                rp.set_pipeline(&self.glass_pipe);
                rp.set_bind_group(0, &glass_bg, &[]);
                rp.set_vertex_buffer(0, self.glass_vbuf.slice(..));
                rp.draw(0..6, 0..batch.glass.len() as u32);
            }

            if !batch.icons.is_empty() {
                rp.set_pipeline(&self.atlas_pipe);
                rp.set_bind_group(0, &self.icon_bg, &[]);
                rp.set_vertex_buffer(0, self.icon_vbuf.slice(..));
                rp.draw(0..6, 0..batch.icons.len() as u32);
            }

            if !batch.text.is_empty() {
                rp.set_pipeline(&self.atlas_pipe);
                rp.set_bind_group(0, &self.text_bg, &[]);
                rp.set_vertex_buffer(0, self.text_vbuf.slice(..));
                rp.draw(0..6, 0..batch.text.len() as u32);
            }
        }

        self.queue.submit(Some(enc.finish()));
    }

    pub fn render_to_png(
        &mut self,
        path: &Path,
        width: u32,
        height: u32,
        layout: &Layout,
        config: &Config,
        state: &AppState,
    ) -> Result<(), String> {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture-tex"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        self.render_to_view(&view, width, height, layout, config, state, false);

        let bpp = 4u32;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bpr = ((width * bpp + align - 1) / align) * align;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture-readback"),
            size: (padded_bpr * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bpr),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));

        let slice = buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("map_async failed: {e}"))?;

        let data = slice.get_mapped_range();
        let mut img = image::RgbaImage::new(width, height);
        for y in 0..height {
            let row_start = (y * padded_bpr) as usize;
            let row_end = row_start + (width * 4) as usize;
            img.as_mut()[(y * width * 4) as usize..((y + 1) * width * 4) as usize]
                .copy_from_slice(&data[row_start..row_end]);
        }
        drop(data);
        buf.unmap();

        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        img.save(path).map_err(|e| format!("Failed saving {}: {e}", path.display()))
    }

    #[allow(clippy::too_many_arguments)]
    fn run_blur_pass(
        &self,
        enc: &mut wgpu::CommandEncoder,
        pipe: &wgpu::RenderPipeline,
        src: &wgpu::TextureView,
        src_w: u32,
        src_h: u32,
        dst: &wgpu::TextureView,
        offset: f32,
    ) {
        let ub = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("blur-ub"),
            contents: bytemuck::bytes_of(&BlurUniforms {
                texel_size: [1.0 / src_w.max(1) as f32, 1.0 / src_h.max(1) as f32],
                offset,
                _pad: 0.0,
            }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blur-bg"),
            layout: &self.blur_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("blur-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        rp.set_pipeline(pipe);
        rp.set_bind_group(0, &bg, &[]);
        rp.draw(0..3, 0..1);
    }

    fn upload_instances(
        &mut self,
        glass: &[GlassInstance],
        icons: &[AtlasInstance],
        text: &[AtlasInstance],
    ) {
        if glass.len() > self.glass_cap {
            self.glass_cap = glass.len().next_power_of_two();
            self.glass_vbuf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glass-vbuf"),
                size: (self.glass_cap * std::mem::size_of::<GlassInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !glass.is_empty() {
            self.queue.write_buffer(&self.glass_vbuf, 0, bytemuck::cast_slice(glass));
        }

        if icons.len() > self.icon_cap {
            self.icon_cap = icons.len().next_power_of_two();
            self.icon_vbuf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("icon-vbuf"),
                size: (self.icon_cap * std::mem::size_of::<AtlasInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !icons.is_empty() {
            self.queue.write_buffer(&self.icon_vbuf, 0, bytemuck::cast_slice(icons));
        }

        if text.len() > self.text_cap {
            self.text_cap = text.len().next_power_of_two();
            self.text_vbuf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("text-vbuf"),
                size: (self.text_cap * std::mem::size_of::<AtlasInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !text.is_empty() {
            self.queue.write_buffer(&self.text_vbuf, 0, bytemuck::cast_slice(text));
        }
    }
}

fn create_rgba_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    rgba: &[u8],
    label: &str,
) -> wgpu::Texture {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * width),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    tex
}

fn create_blur_targets(device: &wgpu::Device, width: u32, height: u32) -> BlurTargets {
    let mk = |w: u32, h: u32, label: &str| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w.max(4), height: h.max(4), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default())
    };
    let w2 = (width / 2).max(4);
    let h2 = (height / 2).max(4);
    let w4 = (width / 4).max(4);
    let h4 = (height / 4).max(4);
    let w8 = (width / 8).max(4);
    let h8 = (height / 8).max(4);
    BlurTargets {
        width,
        height,
        scene_view: mk(width, height, "scene-tex"),
        mip_views: vec![
            (w2, h2, mk(w2, h2, "blur-half")),
            (w4, h4, mk(w4, h4, "blur-quarter")),
            (w8, h8, mk(w8, h8, "blur-eighth")),
        ],
        up_quarter_view: mk(w4, h4, "blur-up-quarter"),
        up_half_view: mk(w2, h2, "blur-up-half"),
    }
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn tex_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            multisampled: false,
            view_dimension: wgpu::TextureViewDimension::D2,
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
        },
        count: None,
    }
}

fn samp_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn fullscreen_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    fs_entry: &str,
    format: wgpu::TextureFormat,
    blend: bool,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs_entry),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: if blend {
                    Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)
                } else {
                    None
                },
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}
