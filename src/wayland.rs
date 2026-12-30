use crate::backends::{BackendAction, BackendWorker};
use crate::config::{default_socket_path, Config, ThemeMode, TriggerEdge};
use crate::input::InputController;
use crate::ipc::{spawn_server, IpcCommand, IpcEvent, IpcResponse};
use crate::layout::compute_layout;
use crate::render::Renderer;
use crate::state::{AppState, ExpandedCard};
use crate::status_bar::TopBarPainter;
use calloop::EventLoop;
use calloop_wayland_source::WaylandSource;
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer,
    delegate_registry, delegate_seat, delegate_shm, delegate_touch,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler, BTN_LEFT},
        touch::TouchHandler,
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface, wl_touch},
    Connection, Proxy, QueueHandle,
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1, zwlr_screencopy_manager_v1,
};

struct TriggerSurface {
    edge: TriggerEdge,
    layer: LayerSurface,
    width: u32,
    height: u32,
    configured: bool,
    dragging: bool,
    drag_start_y: f32,
    drag_y: f32,
}

struct TopBarSurface {
    layer: LayerSurface,
    width: u32,
    height: u32,
    configured: bool,
    dirty: bool,
    painter: TopBarPainter,
    pool: Option<SlotPool>,
    dragging: bool,
    drag_start_x: f32,
    drag_start_y: f32,
}

struct ScreencopyCapture {
    frame: zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1,
    width: u32,
    height: u32,
    stride: u32,
    format: Option<wl_shm::Format>,
    pool: Option<SlotPool>,
    buf: Option<smithay_client_toolkit::shm::slot::Buffer>,
    pending_page: Option<usize>,
}

struct WaylandApp {
    registry_state: RegistryState,
    compositor_state: CompositorState,
    output_state: OutputState,
    seat_state: SeatState,
    shm: Shm,
    layer_shell: LayerShell,
    screencopy_mgr: Option<zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1>,
    screencopy: Option<ScreencopyCapture>,

    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    touch: Option<wl_touch::WlTouch>,
    pointer_surface: Option<wl_surface::WlSurface>,
    touch_surface: Option<wl_surface::WlSurface>,
    pointer_pos: (f32, f32),

    config: Config,
    config_path: Option<PathBuf>,
    state: AppState,
    input: InputController,
    backend: BackendWorker,
    ipc_rx: mpsc::Receiver<IpcEvent>,

    overlay: Option<LayerSurface>,
    overlay_configured: bool,
    overlay_w: u32,
    overlay_h: u32,
    scale: f32,
    wgpu_surface: Option<wgpu::Surface<'static>>,
    renderer: Option<Renderer>,
    top_bar: Option<TopBarSurface>,
    triggers: Vec<TriggerSurface>,
    trigger_pool: Option<SlotPool>,
    exit: bool,
    last_frame: Instant,
    clock_tick: Instant,
    demo_mode: bool,
}

pub fn run_daemon(config: Config, config_path: Option<PathBuf>, demo_mode: bool) -> Result<(), String> {
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("Failed connecting to Wayland display (is WAYLAND_DISPLAY set?): {e}"))?;
    let (globals, event_queue) = registry_queue_init::<WaylandApp>(&conn)
        .map_err(|e| format!("Wayland registry init failed: {e}"))?;
    let qh = event_queue.handle();

    let compositor_state = CompositorState::bind(&globals, &qh)
        .map_err(|_| "wl_compositor not available".to_string())?;
    let layer_shell = LayerShell::bind(&globals, &qh)
        .map_err(|_| "zwlr_layer_shell_v1 not available on this compositor".to_string())?;
    let shm = Shm::bind(&globals, &qh).map_err(|_| "wl_shm not available".to_string())?;
    let output_state = OutputState::new(&globals, &qh);
    let seat_state = SeatState::new(&globals, &qh);
    let screencopy_mgr = if config.appearance.screencopy_refraction {
        globals.bind::<zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1, _, _>(&qh, 1..=3, ()).ok()
    } else {
        None
    };

    let (ipc_tx, ipc_rx) = mpsc::channel();
    let sock_path = default_socket_path();
    spawn_server(&sock_path, ipc_tx)
        .map_err(|e| format!("Failed binding IPC socket {}: {e}", sock_path.display()))?;

    let backend = BackendWorker::spawn(&config, demo_mode);
    let state = AppState::new(&config, demo_mode, false);

    let trigger_pool = SlotPool::new(256 * 1024, &shm).ok();

    let mut app = WaylandApp {
        registry_state: RegistryState::new(&globals),
        compositor_state,
        output_state,
        seat_state,
        shm,
        layer_shell,
        screencopy_mgr,
        screencopy: None,
        keyboard: None,
        pointer: None,
        touch: None,
        pointer_surface: None,
        touch_surface: None,
        pointer_pos: (0.0, 0.0),
        config,
        config_path,
        state,
        input: InputController::new(),
        backend,
        ipc_rx,
        overlay: None,
        overlay_configured: false,
        overlay_w: 1280,
        overlay_h: 720,
        scale: 1.0,
        wgpu_surface: None,
        renderer: None,
        top_bar: None,
        triggers: Vec::new(),
        trigger_pool,
        exit: false,
        last_frame: Instant::now(),
        clock_tick: Instant::now(),
        demo_mode,
    };

    app.rebuild_top_bar(&qh);
    app.rebuild_triggers(&qh);

    let mut event_loop: EventLoop<WaylandApp> =
        EventLoop::try_new().map_err(|e| format!("calloop init failed: {e}"))?;
    let wayland_source = WaylandSource::new(conn.clone(), event_queue);
    event_loop
        .handle()
        .insert_source(wayland_source, |_, queue, app| {
            queue.dispatch_pending(app)
        })
        .map_err(|e| format!("insert wayland source failed: {e}"))?;

    eprintln!(
        "control-center daemon running (ipc: {}, screencopy: {}, status_bar: {}, triggers: {:?})",
        sock_path.display(),
        app.screencopy_mgr.is_some(),
        app.config.status_bar.enabled,
        app.config.triggers.edges
    );

    while !app.exit {
        app.process_ipc(&conn, &qh);
        app.process_backend();

        let now = Instant::now();
        let dt = (now - app.last_frame).as_secs_f32().clamp(0.001, 0.05);
        app.last_frame = now;

        if app.clock_tick.elapsed() >= Duration::from_secs(10) {
            app.clock_tick = now;
            app.state.system.update_clock();
            app.mark_top_bar_dirty();
        }

        if app.top_bar.as_ref().map(|b| b.configured && b.dirty).unwrap_or(false) {
            app.paint_top_bar();
        }

        let moving = if app.overlay.is_some() {
            app.state.tick(dt, &app.config)
        } else {
            false
        };

        if app.overlay.is_some() && app.overlay_configured {
            if !app.state.open && app.state.open_spring.value <= 0.005 {
                app.destroy_overlay();
            } else {
                app.render_frame(&conn);
            }
        }

        let wait = if moving || app.overlay.is_some() {
            Duration::from_millis(8)
        } else {
            Duration::from_millis(60)
        };
        let _ = event_loop.dispatch(Some(wait), &mut app);
    }

    app.backend.send(BackendAction::Shutdown);
    let _ = std::fs::remove_file(&sock_path);
    Ok(())
}

impl WaylandApp {
    fn select_output(&self) -> Option<wl_output::WlOutput> {
        let target = self.config.layout.monitor.as_str();
        let mut first = None;
        for out in self.output_state.outputs() {
            if first.is_none() {
                first = Some(out.clone());
            }
            if target != "primary" && target != "all" {
                if let Some(info) = self.output_state.info(&out) {
                    if info.name.as_deref() == Some(target) {
                        return Some(out);
                    }
                }
            }
        }
        first
    }

    fn mark_top_bar_dirty(&mut self) {
        if let Some(bar) = self.top_bar.as_mut() {
            bar.dirty = true;
        }
    }

    fn is_top_bar_surface(&self, surf: &wl_surface::WlSurface) -> bool {
        self.top_bar
            .as_ref()
            .map(|b| b.layer.wl_surface() == surf)
            .unwrap_or(false)
    }

    fn rebuild_top_bar(&mut self, qh: &QueueHandle<Self>) {
        self.top_bar = None;
        if !self.config.status_bar.enabled {
            return;
        }
        let surf = self.compositor_state.create_surface(qh);
        let output = self.select_output();
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surf,
            Layer::Top,
            Some("control-center-status-bar"),
            output.as_ref(),
        );
        let h = self.config.status_bar.height;
        layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, h);
        layer.set_exclusive_zone(if self.config.status_bar.reserve_space {
            h as i32
        } else {
            0
        });
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.commit();

        let painter = TopBarPainter::new(self.config.appearance.font_path.as_deref());
        let pool = SlotPool::new(4096 * 64 * 4, &self.shm).ok();
        self.top_bar = Some(TopBarSurface {
            layer,
            width: 0,
            height: h,
            configured: false,
            dirty: true,
            painter,
            pool,
            dragging: false,
            drag_start_x: 0.0,
            drag_start_y: 0.0,
        });
    }

    fn paint_top_bar(&mut self) {
        let Some(bar) = self.top_bar.as_mut() else {
            return;
        };
        if bar.width == 0 || bar.height == 0 {
            return;
        }
        let Some(pool) = bar.pool.as_mut() else {
            return;
        };
        let w = bar.width;
        let h = bar.height;
        let stride = (w * 4) as i32;
        let Ok((buffer, canvas)) = pool.create_buffer(w as i32, h as i32, stride, wl_shm::Format::Argb8888) else {
            return;
        };
        bar.painter.paint_argb8888(
            canvas,
            w,
            h,
            self.scale,
            &self.config,
            &self.state.system,
        );
        let wl = bar.layer.wl_surface();
        let _ = buffer.attach_to(wl);
        wl.damage_buffer(0, 0, w as i32, h as i32);
        wl.commit();
        bar.dirty = false;
    }

    fn rebuild_triggers(&mut self, qh: &QueueHandle<Self>) {
        self.triggers.clear();
        if !self.config.triggers.enabled {
            return;
        }
        let output = self.select_output();
        for &edge in &self.config.triggers.edges {
            let surf = self.compositor_state.create_surface(qh);
            let layer = self.layer_shell.create_layer_surface(
                qh,
                surf,
                Layer::Overlay,
                Some("control-center-trigger"),
                output.as_ref(),
            );
            let anchor = match edge {
                TriggerEdge::TopLeft => Anchor::TOP | Anchor::LEFT,
                TriggerEdge::TopCenter => Anchor::TOP,
                TriggerEdge::TopRight => Anchor::TOP | Anchor::RIGHT,
            };
            layer.set_anchor(anchor);
            layer.set_size(self.config.triggers.width, self.config.triggers.height);
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.commit();

            self.triggers.push(TriggerSurface {
                edge,
                layer,
                width: self.config.triggers.width,
                height: self.config.triggers.height,
                configured: false,
                dragging: false,
                drag_start_y: 0.0,
                drag_y: 0.0,
            });
        }
    }

    fn paint_trigger(&mut self, idx: usize) {
        let Some(pool) = self.trigger_pool.as_mut() else {
            return;
        };
        let Some(tr) = self.triggers.get(idx) else {
            return;
        };
        let w = tr.width.max(1) as i32;
        let h = tr.height.max(1) as i32;
        let stride = w * 4;
        let Ok((buffer, canvas)) = pool.create_buffer(w, h, stride, wl_shm::Format::Argb8888) else {
            return;
        };
        // Completely transparent hit strip (or subtle iOS grabber pill if enabled!)
        canvas.fill(0);
        if self.config.triggers.show_grabber_pill {
            let pill_w = (w / 3).clamp(32, 64);
            let pill_h = 4.min(h);
            let x0 = (w - pill_w) / 2;
            let y0 = (h - pill_h) / 2;
            for y in y0..(y0 + pill_h) {
                for x in x0..(x0 + pill_w) {
                    let off = ((y * w + x) * 4) as usize;
                    // Premultiplied white ~42% alpha
                    canvas[off] = 107;
                    canvas[off + 1] = 107;
                    canvas[off + 2] = 107;
                    canvas[off + 3] = 110;
                }
            }
        }
        let wl = tr.layer.wl_surface();
        let _ = buffer.attach_to(wl);
        wl.damage_buffer(0, 0, w, h);
        wl.commit();
    }

    fn open_overlay(&mut self, conn: &Connection, qh: &QueueHandle<Self>, page: Option<usize>) {
        if let Some(p) = page {
            self.state.set_page(p, self.config.pages.len());
        }
        if self.overlay.is_some() {
            self.state.set_open(true, 0.0);
            return;
        }
        // Try capturing a one-shot screencopy snapshot for real optical refraction first!
        if self.config.appearance.screencopy_refraction && self.screencopy.is_none() {
            if let (Some(mgr), Some(output)) = (&self.screencopy_mgr, self.select_output()) {
                let frame = mgr.capture_output(0, &output, qh, ());
                self.screencopy = Some(ScreencopyCapture {
                    frame,
                    width: 0,
                    height: 0,
                    stride: 0,
                    format: None,
                    pool: None,
                    buf: None,
                    pending_page: page,
                });
                return;
            }
        }
        self.map_overlay_now(conn, qh);
    }

    fn map_overlay_now(&mut self, _conn: &Connection, qh: &QueueHandle<Self>) {
        let surf = self.compositor_state.create_surface(qh);
        let output = self.select_output();
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surf,
            Layer::Overlay,
            Some("control-center"),
            output.as_ref(),
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
        layer.commit();

        self.overlay = Some(layer);
        self.overlay_configured = false;
        self.state.set_open(true, 0.0);
    }

    fn destroy_overlay(&mut self) {
        self.wgpu_surface = None;
        self.overlay = None;
        self.overlay_configured = false;
    }

    fn ensure_wgpu_surface(&mut self, conn: &Connection) {
        if self.wgpu_surface.is_some() {
            return;
        }
        let Some(overlay) = &self.overlay else {
            return;
        };
        let display_ptr = conn.backend().display_ptr() as *mut std::ffi::c_void;
        let surface_ptr = overlay.wl_surface().id().as_ptr() as *mut std::ffi::c_void;
        let (Some(d), Some(s)) = (NonNull::new(display_ptr), NonNull::new(surface_ptr)) else {
            return;
        };

        let instance = if let Some(r) = &self.renderer {
            r.instance.clone()
        } else {
            wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
                ..Default::default()
            })
        };

        let target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: RawDisplayHandle::Wayland(WaylandDisplayHandle::new(d)),
            raw_window_handle: RawWindowHandle::Wayland(WaylandWindowHandle::new(s)),
        };
        let Ok(surface) = (unsafe { instance.create_surface_unsafe(target) }) else {
            eprintln!("control-center: failed creating wgpu Wayland surface");
            return;
        };

        if self.renderer.is_none() {
            let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            }));
            let Some(adapter) = adapter else {
                eprintln!("control-center: no compatible wgpu adapter for Wayland surface");
                return;
            };
            let caps = surface.get_capabilities(&adapter);
            let format = caps
                .formats
                .iter()
                .copied()
                .find(|f| !f.is_srgb())
                .unwrap_or(caps.formats[0]);
            match Renderer::new_with_adapter(
                instance,
                &adapter,
                format,
                self.overlay_w,
                self.overlay_h,
                &self.config,
            ) {
                Ok(r) => self.renderer = Some(r),
                Err(e) => {
                    eprintln!("control-center: renderer init failed: {e}");
                    return;
                }
            }
        }

        if let Some(r) = &self.renderer {
            let sc = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: r.format,
                width: self.overlay_w.max(16),
                height: self.overlay_h.max(16),
                present_mode: wgpu::PresentMode::Fifo,
                alpha_mode: wgpu::CompositeAlphaMode::PreMultiplied,
                view_formats: vec![],
                desired_maximum_frame_latency: 2,
            };
            surface.configure(&r.device, &sc);
        }
        self.wgpu_surface = Some(surface);
    }

    fn render_frame(&mut self, conn: &Connection) {
        self.ensure_wgpu_surface(conn);
        let (Some(surface), Some(renderer)) = (self.wgpu_surface.as_ref(), self.renderer.as_mut()) else {
            return;
        };
        let Ok(frame) = surface.get_current_texture() else {
            return;
        };
        let view = frame.texture.create_view(&Default::default());
        let layout = compute_layout(
            &self.config,
            self.overlay_w as f32,
            self.overlay_h as f32,
            self.scale,
        );
        let transparent_overlay = !self.demo_mode && self.config.appearance.screencopy_refraction;
        renderer.render_to_view(
            &view,
            self.overlay_w,
            self.overlay_h,
            &layout,
            &self.config,
            &self.state,
            transparent_overlay,
        );
        frame.present();
    }

    fn process_ipc(&mut self, conn: &Connection, qh: &QueueHandle<Self>) {
        while let Ok(IpcEvent::Command { cmd, reply }) = self.ipc_rx.try_recv() {
            let mut msg = "ok".to_string();
            let mut status = None;
            let mut ok = true;

            match cmd {
                IpcCommand::Toggle { page } => {
                    if self.state.open && self.overlay.is_some() {
                        self.state.set_open(false, 0.0);
                    } else {
                        self.open_overlay(conn, qh, page);
                    }
                }
                IpcCommand::Open { page } => self.open_overlay(conn, qh, page),
                IpcCommand::Close => self.state.set_open(false, 0.0),
                IpcCommand::Status => {
                    status = Some(self.state.snapshot(&self.config));
                }
                IpcCommand::SetGlass { tint } => {
                    self.config.appearance.liquid_glass_tint = tint.clamp(0.0, 1.0);
                    self.state.glass_tint_spring.target = self.config.appearance.liquid_glass_tint;
                    msg = format!("liquid_glass_tint={:.2}", self.config.appearance.liquid_glass_tint);
                }
                IpcCommand::SetTheme { theme } => match theme.to_lowercase().as_str() {
                    "dark" => {
                        self.config.appearance.theme = ThemeMode::Dark;
                        self.mark_top_bar_dirty();
                    }
                    "light" => {
                        self.config.appearance.theme = ThemeMode::Light;
                        self.mark_top_bar_dirty();
                    }
                    "auto" => {
                        self.config.appearance.theme = ThemeMode::Auto;
                        self.mark_top_bar_dirty();
                    }
                    _ => {
                        ok = false;
                        msg = "theme must be dark, light, or auto".into();
                    }
                },
                IpcCommand::SetPage { page } => self.state.set_page(page, self.config.pages.len()),
                IpcCommand::Expand { target } => {
                    let card = match target.as_deref() {
                        Some("connectivity") => Some(ExpandedCard::Connectivity),
                        Some("media") => Some(ExpandedCard::Media),
                        Some("focus") => Some(ExpandedCard::Focus),
                        Some("power") => Some(ExpandedCard::Power),
                        _ => None,
                    };
                    self.state.set_expanded(card);
                }
                IpcCommand::Reload => {
                    let (cfg, _, err) = Config::load_or_create(self.config_path.as_deref());
                    if let Some(e) = err {
                        ok = false;
                        msg = e;
                    } else {
                        self.config = cfg;
                        self.state.sync_springs_from_config(&self.config);
                        self.backend.update_config(&self.config, self.demo_mode);
                        self.rebuild_top_bar(qh);
                        self.rebuild_triggers(qh);
                        self.state.toast("Config reloaded");
                        msg = "reloaded".into();
                    }
                }
                IpcCommand::Quit => {
                    self.exit = true;
                    msg = "bye".into();
                }
            }
            let _ = reply.send(IpcResponse { ok, message: msg, status });
        }
    }

    fn process_backend(&mut self) {
        let mut bar_changed = false;
        while let Ok(snap) = self.backend.rx.try_recv() {
            if let Some(b) = snap.brightness {
                if self.state.dragging_control.as_deref() != Some("brightness") {
                    self.state.system.brightness = b;
                }
            }
            if let Some((v, m)) = snap.volume {
                if self.state.dragging_control.as_deref() != Some("volume") {
                    self.state.system.volume = v;
                    self.state.system.muted = m;
                }
            }
            if let Some((on, ssid)) = snap.wifi {
                if self.state.system.wifi_on != on {
                    bar_changed = true;
                }
                self.state.system.wifi_on = on;
                self.state.system.wifi_ssid = ssid;
            }
            if let Some((on, dev)) = snap.bluetooth {
                self.state.system.bt_on = on;
                self.state.system.bt_device = dev;
            }
            if let Some(air) = snap.airplane {
                if self.state.system.airplane_on != air {
                    bar_changed = true;
                }
                self.state.system.airplane_on = air;
            }
            if let Some(hs) = snap.hotspot {
                self.state.system.hotspot_on = hs;
            }
            if let Some(media) = snap.media {
                if self.state.system.media.playing != media.playing {
                    bar_changed = true;
                }
                self.state.system.media = media;
            }
            if let Some((bat, chg)) = snap.battery {
                if self.state.system.battery_pct != Some(bat) || self.state.system.battery_charging != chg {
                    bar_changed = true;
                }
                self.state.system.battery_pct = Some(bat);
                self.state.system.battery_charging = chg;
            }
            if let Some(cpu) = snap.cpu_pct {
                self.state.system.cpu_pct = cpu;
            }
            if let Some(ram) = snap.ram_pct {
                self.state.system.ram_pct = ram;
            }
            if let Some(t) = snap.temp_c {
                self.state.system.temp_c = Some(t);
            }
            for (k, v) in snap.custom_values {
                self.state.system.custom_values.insert(k, v);
            }
            for (k, v) in snap.custom_active {
                self.state.system.custom_active.insert(k, v);
            }
            for (k, v) in snap.custom_text {
                self.state.system.custom_text.insert(k, v);
            }
        }
        if bar_changed {
            self.mark_top_bar_dirty();
        }
    }

    fn dispatch_actions(&self, actions: Vec<BackendAction>) {
        for a in actions {
            self.backend.send(a);
        }
    }

    fn trigger_idx_for_surface(&self, surf: &wl_surface::WlSurface) -> Option<usize> {
        self.triggers.iter().position(|t| t.layer.wl_surface() == surf)
    }

    fn current_layout(&self) -> crate::layout::Layout {
        compute_layout(
            &self.config,
            self.overlay_w as f32,
            self.overlay_h as f32,
            self.scale,
        )
    }
}

// Note: We replace the unused dummy pool line in `run_daemon` cleanly — see patch check!
impl CompositorHandler for WaylandApp {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, new_factor: i32) {
        self.scale = new_factor.max(1) as f32;
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for WaylandApp {
    fn output_state(&mut self) -> &mut OutputState { &mut self.output_state }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for WaylandApp {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if self.overlay.as_ref().map(|l| l.wl_surface()) == Some(layer.wl_surface()) {
            self.destroy_overlay();
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if self.is_top_bar_surface(layer.wl_surface()) {
            if let Some(bar) = self.top_bar.as_mut() {
                if configure.new_size.0 > 0 {
                    bar.width = configure.new_size.0;
                }
                if configure.new_size.1 > 0 {
                    bar.height = configure.new_size.1;
                }
                bar.configured = true;
                bar.dirty = true;
            }
            self.paint_top_bar();
            return;
        }
        if let Some(idx) = self.trigger_idx_for_surface(layer.wl_surface()) {
            if configure.new_size.0 > 0 {
                self.triggers[idx].width = configure.new_size.0;
            }
            if configure.new_size.1 > 0 {
                self.triggers[idx].height = configure.new_size.1;
            }
            self.triggers[idx].configured = true;
            self.paint_trigger(idx);
            return;
        }
        if self.overlay.as_ref().map(|l| l.wl_surface()) == Some(layer.wl_surface()) {
            if configure.new_size.0 > 0 {
                self.overlay_w = configure.new_size.0;
            }
            if configure.new_size.1 > 0 {
                self.overlay_h = configure.new_size.1;
            }
            self.overlay_configured = true;
            if let (Some(surface), Some(renderer)) = (self.wgpu_surface.as_ref(), self.renderer.as_ref()) {
                let sc = wgpu::SurfaceConfiguration {
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    format: renderer.format,
                    width: self.overlay_w.max(16),
                    height: self.overlay_h.max(16),
                    present_mode: wgpu::PresentMode::Fifo,
                    alpha_mode: wgpu::CompositeAlphaMode::PreMultiplied,
                    view_formats: vec![],
                    desired_maximum_frame_latency: 2,
                };
                surface.configure(&renderer.device, &sc);
            }
        }
    }
}

impl SeatHandler for WaylandApp {
    fn seat_state(&mut self) -> &mut SeatState { &mut self.seat_state }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
        }
        if cap == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
        if cap == Capability::Touch && self.touch.is_none() {
            self.touch = self.seat_state.get_touch(qh, &seat).ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Keyboard { self.keyboard = None; }
        if cap == Capability::Pointer { self.pointer = None; }
        if cap == Capability::Touch { self.touch = None; }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for WaylandApp {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {}
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {}
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        match event.keysym {
            Keysym::Escape => {
                if self.state.expanded.is_some() {
                    self.state.set_expanded(None);
                } else {
                    self.state.set_open(false, 0.0);
                }
            }
            Keysym::_1 => self.state.set_page(0, self.config.pages.len()),
            Keysym::_2 => self.state.set_page(1, self.config.pages.len()),
            Keysym::_3 => self.state.set_page(2, self.config.pages.len()),
            Keysym::_4 => self.state.set_page(3, self.config.pages.len()),
            Keysym::Down => self.input.scroll(1.0, &self.config, &mut self.state),
            Keysym::Up => self.input.scroll(-1.0, &self.config, &mut self.state),
            _ => {}
        }
    }
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: Modifiers, _: u32) {}
}

impl PointerHandler for WaylandApp {
    fn pointer_frame(&mut self, conn: &Connection, qh: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for ev in events {
            let (px, py) = (ev.position.0 as f32 * self.scale, ev.position.1 as f32 * self.scale);
            match ev.kind {
                PointerEventKind::Enter { .. } => {
                    self.pointer_surface = Some(ev.surface.clone());
                    self.pointer_pos = (px, py);
                }
                PointerEventKind::Leave { .. } => {
                    self.pointer_surface = None;
                }
                PointerEventKind::Motion { .. } => {
                    self.pointer_pos = (px, py);
                    if self.is_top_bar_surface(&ev.surface) && self.config.status_bar.tap_to_open {
                        if let Some(bar) = self.top_bar.as_mut() {
                            if bar.dragging && (py - bar.drag_start_y) > self.config.triggers.swipe_threshold * self.scale {
                                let edge = TopBarPainter::edge_for_x(bar.drag_start_x, bar.width as f32);
                                bar.dragging = false;
                                let page = self.config.triggers.page_for_edge(edge);
                                self.open_overlay(conn, qh, Some(page));
                            }
                        }
                    } else if let Some(idx) = self.trigger_idx_for_surface(&ev.surface) {
                        if self.triggers[idx].dragging {
                            self.triggers[idx].drag_y = py;
                            let dy = py - self.triggers[idx].drag_start_y;
                            if dy > self.config.triggers.swipe_threshold * self.scale {
                                let edge = self.triggers[idx].edge;
                                self.triggers[idx].dragging = false;
                                let page = self.config.triggers.page_for_edge(edge);
                                self.open_overlay(conn, qh, Some(page));
                            }
                        }
                    } else if self.overlay.is_some() {
                        let layout = self.current_layout();
                        let actions = self.input.pointer_move(px, py, &layout, &mut self.config, &mut self.state);
                        self.dispatch_actions(actions);
                    }
                }
                PointerEventKind::Press { button: BTN_LEFT, .. } => {
                    if self.is_top_bar_surface(&ev.surface) && self.config.status_bar.tap_to_open {
                        if let Some(bar) = self.top_bar.as_mut() {
                            bar.dragging = true;
                            bar.drag_start_x = px;
                            bar.drag_start_y = py;
                        }
                    } else if let Some(idx) = self.trigger_idx_for_surface(&ev.surface) {
                        self.triggers[idx].dragging = true;
                        self.triggers[idx].drag_start_y = py;
                        self.triggers[idx].drag_y = py;
                    } else if self.overlay.is_some() {
                        let layout = self.current_layout();
                        let actions = self.input.pointer_down(px, py, &layout, &mut self.config, &mut self.state);
                        self.dispatch_actions(actions);
                    }
                }
                PointerEventKind::Release { button: BTN_LEFT, .. } => {
                    if self.is_top_bar_surface(&ev.surface) && self.config.status_bar.tap_to_open {
                        let edge_opt = self.top_bar.as_mut().and_then(|bar| {
                            if bar.dragging {
                                bar.dragging = false;
                                Some(TopBarPainter::edge_for_x(bar.drag_start_x, bar.width as f32))
                            } else {
                                None
                            }
                        });
                        if let Some(edge) = edge_opt {
                            let page = self.config.triggers.page_for_edge(edge);
                            self.open_overlay(conn, qh, Some(page));
                        }
                    } else if let Some(idx) = self.trigger_idx_for_surface(&ev.surface) {
                        let was = self.triggers[idx].dragging;
                        let dy = self.triggers[idx].drag_y - self.triggers[idx].drag_start_y;
                        let edge = self.triggers[idx].edge;
                        self.triggers[idx].dragging = false;
                        // Allow single click on grabber strip OR pull down!
                        if was && dy >= 0.0 {
                            let page = self.config.triggers.page_for_edge(edge);
                            self.open_overlay(conn, qh, Some(page));
                        }
                    } else if self.overlay.is_some() {
                        let layout = self.current_layout();
                        let (actions, _) = self.input.pointer_up(px, py, &layout, &mut self.config, &mut self.state);
                        self.dispatch_actions(actions);
                    }
                }
                PointerEventKind::Axis { vertical, .. } => {
                    if self.overlay.is_some() && vertical.absolute.abs() > 0.1 {
                        self.input.scroll(vertical.absolute as f32, &self.config, &mut self.state);
                    }
                }
                _ => {}
            }
        }
    }
}

impl TouchHandler for WaylandApp {
    fn down(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, _: u32, surface: wl_surface::WlSurface, _: i32, pos: (f64, f64)) {
        self.touch_surface = Some(surface.clone());
        let (px, py) = (pos.0 as f32 * self.scale, pos.1 as f32 * self.scale);
        if self.is_top_bar_surface(&surface) && self.config.status_bar.tap_to_open {
            if let Some(bar) = self.top_bar.as_mut() {
                bar.dragging = true;
                bar.drag_start_x = px;
                bar.drag_start_y = py;
            }
        } else if let Some(idx) = self.trigger_idx_for_surface(&surface) {
            self.triggers[idx].dragging = true;
            self.triggers[idx].drag_start_y = py;
            self.triggers[idx].drag_y = py;
        } else if self.overlay.is_some() {
            let layout = self.current_layout();
            let actions = self.input.pointer_down(px, py, &layout, &mut self.config, &mut self.state);
            self.dispatch_actions(actions);
        }
    }
    fn up(&mut self, conn: &Connection, qh: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, _: u32, _: i32) {
        if let Some(surf) = self.touch_surface.take() {
            if self.is_top_bar_surface(&surf) && self.config.status_bar.tap_to_open {
                let edge_opt = self.top_bar.as_mut().and_then(|bar| {
                    if bar.dragging {
                        bar.dragging = false;
                        Some(TopBarPainter::edge_for_x(bar.drag_start_x, bar.width as f32))
                    } else {
                        None
                    }
                });
                if let Some(edge) = edge_opt {
                    let page = self.config.triggers.page_for_edge(edge);
                    self.open_overlay(conn, qh, Some(page));
                }
            } else if let Some(idx) = self.trigger_idx_for_surface(&surf) {
                let edge = self.triggers[idx].edge;
                self.triggers[idx].dragging = false;
                let page = self.config.triggers.page_for_edge(edge);
                self.open_overlay(conn, qh, Some(page));
            } else if self.overlay.is_some() {
                let layout = self.current_layout();
                let (actions, _) = self.input.pointer_up(self.pointer_pos.0, self.pointer_pos.1, &layout, &mut self.config, &mut self.state);
                self.dispatch_actions(actions);
            }
        }
    }
    fn motion(&mut self, conn: &Connection, qh: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, _: i32, pos: (f64, f64)) {
        let (px, py) = (pos.0 as f32 * self.scale, pos.1 as f32 * self.scale);
        self.pointer_pos = (px, py);
        if let Some(surf) = self.touch_surface.clone() {
            if self.is_top_bar_surface(&surf) && self.config.status_bar.tap_to_open {
                if let Some(bar) = self.top_bar.as_mut() {
                    if bar.dragging && (py - bar.drag_start_y) > self.config.triggers.swipe_threshold * self.scale {
                        let edge = TopBarPainter::edge_for_x(bar.drag_start_x, bar.width as f32);
                        bar.dragging = false;
                        let page = self.config.triggers.page_for_edge(edge);
                        self.open_overlay(conn, qh, Some(page));
                    }
                }
            } else if let Some(idx) = self.trigger_idx_for_surface(&surf) {
                if self.triggers[idx].dragging {
                    self.triggers[idx].drag_y = py;
                    if py - self.triggers[idx].drag_start_y > self.config.triggers.swipe_threshold * self.scale {
                        let edge = self.triggers[idx].edge;
                        self.triggers[idx].dragging = false;
                        let page = self.config.triggers.page_for_edge(edge);
                        self.open_overlay(conn, qh, Some(page));
                    }
                }
            } else if self.overlay.is_some() {
                let layout = self.current_layout();
                let actions = self.input.pointer_move(px, py, &layout, &mut self.config, &mut self.state);
                self.dispatch_actions(actions);
            }
        }
    }
    fn shape(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64, _: f64) {}
    fn orientation(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64) {}
    fn cancel(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch) {}
}

impl ShmHandler for WaylandApp {
    fn shm_state(&mut self) -> &mut Shm { &mut self.shm }
}

impl ProvidesRegistryState for WaylandApp {
    fn registry(&mut self) -> &mut RegistryState { &mut self.registry_state }
    registry_handlers![OutputState, SeatState];
}

// Optional wlr-screencopy one-shot backdrop capture for live optical refraction!
impl wayland_client::Dispatch<zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1, ()> for WaylandApp {
    fn event(
        _: &mut Self,
        _: &zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
        _: zwlr_screencopy_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {}
}

impl wayland_client::Dispatch<zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1, ()> for WaylandApp {
    fn event(
        state: &mut Self,
        frame: &zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1,
        event: zwlr_screencopy_frame_v1::Event,
        _: &(),
        conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_screencopy_frame_v1::Event::Buffer { format, width, height, stride } => {
                if let Some(cap) = state.screencopy.as_mut() {
                    let wl_fmt = match format {
                        wayland_client::WEnum::Value(f) => f,
                        _ => {
                            cap.frame.destroy();
                            state.screencopy = None;
                            state.map_overlay_now(conn, qh);
                            return;
                        }
                    };
                    cap.width = width;
                    cap.height = height;
                    cap.stride = stride;
                    cap.format = Some(wl_fmt);
                    let len = (stride * height) as usize;
                    if let Ok(mut pool) = SlotPool::new(len, &state.shm) {
                        if let Ok((buf, _)) = pool.create_buffer(width as i32, height as i32, stride as i32, wl_fmt) {
                            frame.copy(buf.wl_buffer());
                            cap.buf = Some(buf);
                            cap.pool = Some(pool);
                        }
                    }
                }
            }
            zwlr_screencopy_frame_v1::Event::Ready { .. } => {
                if let Some(mut cap) = state.screencopy.take() {
                    if let (Some(pool), Some(buf), Some(fmt)) = (cap.pool.as_mut(), cap.buf.as_ref(), cap.format) {
                        if let Some(bytes) = pool.canvas(buf) {
                            let mut rgba = vec![255u8; (cap.width * cap.height * 4) as usize];
                            let is_bgra = matches!(fmt, wl_shm::Format::Argb8888 | wl_shm::Format::Xrgb8888);
                            for y in 0..cap.height as usize {
                                for x in 0..cap.width as usize {
                                    let s = y * cap.stride as usize + x * 4;
                                    let d = (y * cap.width as usize + x) * 4;
                                    if s + 3 < bytes.len() {
                                        if is_bgra {
                                            rgba[d] = bytes[s + 2];
                                            rgba[d + 1] = bytes[s + 1];
                                            rgba[d + 2] = bytes[s];
                                            rgba[d + 3] = 255;
                                        } else {
                                            rgba[d] = bytes[s];
                                            rgba[d + 1] = bytes[s + 1];
                                            rgba[d + 2] = bytes[s + 2];
                                            rgba[d + 3] = 255;
                                        }
                                    }
                                }
                            }
                            if let Some(r) = state.renderer.as_mut() {
                                r.set_backdrop_rgba(cap.width, cap.height, &rgba);
                            }
                        }
                    }
                    cap.frame.destroy();
                    if let Some(p) = cap.pending_page {
                        state.state.set_page(p, state.config.pages.len());
                    }
                    state.map_overlay_now(conn, qh);
                }
            }
            zwlr_screencopy_frame_v1::Event::Failed => {
                if let Some(cap) = state.screencopy.take() {
                    cap.frame.destroy();
                }
                state.map_overlay_now(conn, qh);
            }
            _ => {}
        }
    }
}

delegate_compositor!(WaylandApp);
delegate_output!(WaylandApp);
delegate_shm!(WaylandApp);
delegate_seat!(WaylandApp);
delegate_keyboard!(WaylandApp);
delegate_pointer!(WaylandApp);
delegate_touch!(WaylandApp);
delegate_layer!(WaylandApp);
delegate_registry!(WaylandApp);
