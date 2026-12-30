use crate::config::{Config, LayoutMode, ThemeMode};
use crate::input::InputController;
use crate::layout::compute_layout;
use crate::render::Renderer;
use crate::state::{AppState, ExpandedCard};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

pub struct PreviewOptions {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub page: usize,
    pub expand: Option<ExpandedCard>,
    pub phone: bool,
    pub glass: Option<f32>,
    pub theme: Option<ThemeMode>,
    pub wallpaper: Option<String>,
    pub battery: Option<f32>,
    pub charging: bool,
    pub low_power: bool,
    pub island: bool,
}

pub fn render_preview_png(out_path: &Path, mut config: Config, opts: PreviewOptions) -> Result<(), String> {
    if opts.phone {
        config.layout.mode = LayoutMode::Phone;
    }
    if let Some(g) = opts.glass {
        config.appearance.liquid_glass_tint = g.clamp(0.0, 1.0);
    }
    if let Some(t) = opts.theme {
        config.appearance.theme = t;
    }
    if let Some(wp) = opts.wallpaper {
        config.appearance.wallpaper_path = Some(wp);
    }
    if opts.island {
        config.status_bar.show_dynamic_island = true;
    }

    let mut state = AppState::new(&config, true, true);
    if let Some(b) = opts.battery {
        state.system.battery_pct = Some((b / 100.0).clamp(0.0, 1.0));
    }
    state.system.battery_charging = opts.charging;
    state.system.low_power_mode = opts.low_power;
    state.set_page(opts.page, config.pages.len());
    state.page_spring.snap_to(opts.page as f32);
    state.open_spring.snap_to(1.0);
    state.glass_tint_spring.snap_to(config.appearance.liquid_glass_tint);
    if let Some(exp) = opts.expand {
        state.set_expanded(Some(exp));
        state.expand_spring.snap_to(1.0);
    }

    let mut renderer = Renderer::new_headless(opts.width, opts.height, &config)?;
    let layout = compute_layout(&config, opts.width as f32, opts.height as f32, opts.scale);
    renderer.render_to_png(out_path, opts.width, opts.height, &layout, &config, &state)
}

pub fn run_demo_window(mut config: Config, phone: bool) -> Result<(), String> {
    if phone {
        config.layout.mode = LayoutMode::Phone;
    }
    let event_loop = EventLoop::new().map_err(|e| format!("winit event loop failed: {e}"))?;
    let mut app = DemoApp {
        config,
        state: None,
        input: InputController::new(),
        window: None,
        surface: None,
        renderer: None,
        width: if phone { 430 } else { 1120 },
        height: if phone { 860 } else { 760 },
        scale: 1.0,
        cursor: (0.0, 0.0),
        last_frame: Instant::now(),
        phone,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("demo window failed: {e}"))
}

struct DemoApp {
    config: Config,
    state: Option<AppState>,
    input: InputController,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    renderer: Option<Renderer>,
    width: u32,
    height: u32,
    scale: f32,
    cursor: (f32, f32),
    last_frame: Instant,
    phone: bool,
}

impl ApplicationHandler for DemoApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("control-center — iOS 27 Liquid Glass Preview")
            .with_inner_size(LogicalSize::new(self.width as f64, self.height as f64));
        let Ok(win) = event_loop.create_window(attrs) else {
            event_loop.exit();
            return;
        };
        let win = Arc::new(win);
        self.scale = win.scale_factor() as f32;
        let sz = win.inner_size();
        self.width = sz.width.max(100);
        self.height = sz.height.max(100);

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..Default::default()
        });
        let Ok(surface) = instance.create_surface(win.clone()) else {
            event_loop.exit();
            return;
        };
        let Some(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })) else {
            event_loop.exit();
            return;
        };
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let Ok(renderer) = Renderer::new_with_adapter(
            instance,
            &adapter,
            format,
            self.width,
            self.height,
            &self.config,
        ) else {
            event_loop.exit();
            return;
        };
        surface.configure(
            &renderer.device,
            &wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                width: self.width,
                height: self.height,
                present_mode: wgpu::PresentMode::AutoVsync,
                alpha_mode: caps.alpha_modes[0],
                view_formats: vec![],
                desired_maximum_frame_latency: 2,
            },
        );

        let mut st = AppState::new(&self.config, true, true);
        if self.phone {
            self.config.layout.mode = LayoutMode::Phone;
        }
        st.toast("Demo · Keys: 1-4 Page · T Theme · [ / ] Glass · Esc Back");
        self.state = Some(st);
        self.renderer = Some(renderer);
        self.surface = Some(surface);
        self.window = Some(win);
        self.last_frame = Instant::now();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let (Some(win), Some(state)) = (self.window.clone(), self.state.as_mut()) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(sz) => {
                self.width = sz.width.max(100);
                self.height = sz.height.max(100);
                if let (Some(surface), Some(r)) = (self.surface.as_ref(), self.renderer.as_ref()) {
                    surface.configure(
                        &r.device,
                        &wgpu::SurfaceConfiguration {
                            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                            format: r.format,
                            width: self.width,
                            height: self.height,
                            present_mode: wgpu::PresentMode::AutoVsync,
                            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
                            view_formats: vec![],
                            desired_maximum_frame_latency: 2,
                        },
                    );
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                let layout = compute_layout(&self.config, self.width as f32, self.height as f32, self.scale);
                let _ = self.input.pointer_move(self.cursor.0, self.cursor.1, &layout, &mut self.config, state);
            }
            WindowEvent::MouseInput { state: btn_state, button: MouseButton::Left, .. } => {
                let layout = compute_layout(&self.config, self.width as f32, self.height as f32, self.scale);
                match btn_state {
                    ElementState::Pressed => {
                        let _ = self.input.pointer_down(self.cursor.0, self.cursor.1, &layout, &mut self.config, state);
                    }
                    ElementState::Released => {
                        let _ = self.input.pointer_up(self.cursor.0, self.cursor.1, &layout, &mut self.config, state);
                        // Keep demo window open when tapping outside; just re-bounce cleanly
                        if !state.open {
                            state.set_open(true, 0.0);
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y,
                    MouseScrollDelta::PixelDelta(p) => -p.y as f32,
                };
                if dy.abs() > 0.1 {
                    self.input.scroll(dy, &self.config, state);
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Named(NamedKey::Escape) => {
                        if state.expanded.is_some() {
                            state.set_expanded(None);
                        } else {
                            event_loop.exit();
                        }
                    }
                    Key::Character(ref s) if s == "1" => state.set_page(0, self.config.pages.len()),
                    Key::Character(ref s) if s == "2" => state.set_page(1, self.config.pages.len()),
                    Key::Character(ref s) if s == "3" => state.set_page(2, self.config.pages.len()),
                    Key::Character(ref s) if s == "4" => state.set_page(3, self.config.pages.len()),
                    Key::Character(ref s) if s.eq_ignore_ascii_case("t") => {
                        let dark = !self.config.effective_is_dark();
                        self.config.appearance.theme = if dark { ThemeMode::Dark } else { ThemeMode::Light };
                        state.toast(if dark { "Dark Mode" } else { "Light Mode" });
                    }
                    Key::Character(ref s) if s == "[" => {
                        self.config.appearance.liquid_glass_tint = (self.config.appearance.liquid_glass_tint - 0.1).max(0.0);
                        state.toast(format!("Liquid Glass: {}%", (self.config.appearance.liquid_glass_tint * 100.0).round()));
                    }
                    Key::Character(ref s) if s == "]" => {
                        self.config.appearance.liquid_glass_tint = (self.config.appearance.liquid_glass_tint + 0.1).min(1.0);
                        state.toast(format!("Liquid Glass: {}%", (self.config.appearance.liquid_glass_tint * 100.0).round()));
                    }
                    Key::Named(NamedKey::Space) => {
                        state.system.media.playing = !state.system.media.playing;
                    }
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.05);
                self.last_frame = now;
                state.tick(dt, &self.config);

                if let (Some(surface), Some(r)) = (self.surface.as_ref(), self.renderer.as_mut()) {
                    if let Ok(frame) = surface.get_current_texture() {
                        let view = frame.texture.create_view(&Default::default());
                        let layout = compute_layout(&self.config, self.width as f32, self.height as f32, self.scale);
                        r.render_to_view(&view, self.width, self.height, &layout, &self.config, state, false);
                        frame.present();
                    }
                }
                win.request_redraw();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(win) = &self.window {
            win.request_redraw();
        }
    }
}
