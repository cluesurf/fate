#![allow(dead_code, unused_variables, unused_mut, unused_parens, non_snake_case, unused_assignments)]
include!(concat!(env!("OUT_DIR"), "/fate_world_engine.rs"));
include!(concat!(env!("OUT_DIR"), "/embedded_wgsl.rs"));

mod leaf;
#[cfg(test)]
mod tests;

pub use leaf::{asset_leaf, gpu_leaf, host_leaf, oidn_leaf, vello_leaf};

use anyhow::{bail, Context, Result};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

struct SendSession(InteractiveSessionState);
// SAFETY: Uniquely built on the loader thread with zero escaping `Rc` clones, moved once to the UI thread before exit.
unsafe impl Send for SendSession {}

struct InteractiveApp {
    manifest_path: String, hud_enabled: bool, occluded: bool, load_size: (u32, u32), boot_start: Instant,
    window: Option<Arc<Window>>, surface: Option<wgpu::Surface<'static>>, surface_config: Option<wgpu::SurfaceConfiguration>,
    device: Option<wgpu::Device>, queue: Option<wgpu::Queue>, session: Option<InteractiveSessionState>,
    loader_rx: Option<mpsc::Receiver<std::result::Result<SendSession, String>>>,
}

impl InteractiveApp {
    fn new(manifest_path: String, hud_enabled: bool) -> Self {
        Self { manifest_path, hud_enabled, occluded: false, window: None, surface: None, surface_config: None, device: None, queue: None, session: None, loader_rx: None, load_size: (0, 0), boot_start: Instant::now() }
    }

    fn acquire_frame(&self) -> Option<wgpu::SurfaceTexture> {
        let (surface, device) = (self.surface.as_ref()?, self.device.as_ref()?);
        match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => Some(t),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => { if let Some(c) = self.surface_config.as_ref() { surface.configure(device, c); } None }
            _ => None,
        }
    }

    fn render_loading_frame(&self) {
        let (Some(device), Some(queue), Some(frame)) = (self.device.as_ref(), self.queue.as_ref(), self.acquire_frame()) else { return; };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("cluesurf.loading_clear") });
        drop(enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cluesurf.loading_clear_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.045, g: 0.055, b: 0.072, a: 1.0 }), store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
        }));
        queue.submit(std::iter::once(enc.finish()));
        queue.present(frame);
    }

    fn init_gpu(&mut self, window: Arc<Window>) -> Result<()> {
        let size = window.inner_size();
        let inst = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = inst.create_surface(window.clone())?;
        let adapter = pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, compatible_surface: Some(&surface), force_fallback_adapter: false, apply_limit_buckets: false })).context("Requesting window-compatible GPU adapter")?;
        let (device, queue) = gpu_leaf::request_device_for_adapter(&adapter, "cluesurf.engine.window_device")?;
        let caps = surface.get_capabilities(&adapter);
        let fallback_fmt = caps.formats.first().copied().context("Surface reported no supported texture formats")?;
        let format = caps.formats.iter().copied().find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm)).unwrap_or(fallback_fmt);
        let alpha_mode = caps.alpha_modes.first().copied().unwrap_or(wgpu::CompositeAlphaMode::Auto);
        let (w, h) = (size.width.max(1), size.height.max(1));
        let surface_config = wgpu::SurfaceConfiguration { usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format, color_space: wgpu::SurfaceColorSpace::Auto, width: w, height: h, present_mode: wgpu::PresentMode::Fifo, alpha_mode, view_formats: vec![], desired_maximum_frame_latency: 1 };
        surface.configure(&device, &surface_config);
        let dev_id = gpu_leaf::register_device_queue(device.clone(), queue.clone());
        self.window = Some(window.clone()); self.surface = Some(surface); self.surface_config = Some(surface_config);
        self.device = Some(device); self.queue = Some(queue); self.load_size = (w, h);
        self.render_loading_frame();
        println!("Native Metal shell ready in {:.1} ms: {}x{} ({:?})", self.boot_start.elapsed().as_secs_f64() * 1000.0, w, h, format);
        let (tx, rx) = mpsc::channel();
        let (fmt_code, manifest_path, hud_enabled) = (gpu_leaf::format_code(format), self.manifest_path.clone(), self.hud_enabled);
        std::thread::spawn(move || {
            let outcome = match init_interactive_session_host(dev_id, fmt_code, w as i64, h as i64, manifest_path, hud_enabled) {
                Ok(s) if !s.error_message.is_empty() => { gpu_leaf::destroy_handle(10, dev_id); Err(s.error_message) }
                Ok(s) => Ok(SendSession(s)),
                Err(e) => { gpu_leaf::destroy_handle(10, dev_id); Err(format!("{e:?}")) }
            };
            if let Err(mpsc::SendError(Ok(SendSession(s)))) = tx.send(outcome) { let _ = destroy_interactive_session_host(&s); }
        });
        self.loader_rx = Some(rx);
        window.request_redraw();
        Ok(())
    }

    fn shutdown_session(&mut self) {
        self.loader_rx = None;
        if let Some(s) = self.session.take() { let _ = destroy_interactive_session_host(&s); }
    }
}

impl Drop for InteractiveApp { fn drop(&mut self) { self.shutdown_session(); } }

impl ApplicationHandler for InteractiveApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes().with_title("ClueSurf Unified Graphics Engine — Loading...").with_inner_size(LogicalSize::new(1280.0, 720.0));
            let window = Arc::new(event_loop.create_window(attrs).expect("Create native Metal window"));
            self.init_gpu(window).expect("Initialize GPU engine");
        } else if let Some(ref w) = self.window { w.request_redraw(); }
    }
    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) { if !self.occluded { if let Some(ref w) = self.window { w.request_redraw(); } } }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => { self.shutdown_session(); event_loop.exit(); }
            WindowEvent::Occluded(occ) => { self.occluded = occ; event_loop.set_control_flow(if occ { ControlFlow::Wait } else { ControlFlow::Poll }); if !occ { if let Some(ref w) = self.window { w.request_redraw(); } } }
            WindowEvent::Focused(true) => { self.occluded = false; event_loop.set_control_flow(ControlFlow::Poll); if let Some(ref w) = self.window { w.request_redraw(); } }
            WindowEvent::Resized(ns) => if ns.width > 0 && ns.height > 0 {
                if let (Some(surface), Some(cfg), Some(device)) = (self.surface.as_ref(), self.surface_config.as_mut(), self.device.as_ref()) {
                    cfg.width = ns.width; cfg.height = ns.height; surface.configure(device, cfg);
                    if let Some(s) = self.session.take() { self.session = resize_interactive_session_host(s, ns.width as i64, ns.height as i64).ok(); }
                }
            },
            WindowEvent::MouseInput { state, button, .. } if button == MouseButton::Left => { if let Some(s) = self.session.take() { self.session = Some(pointer_button_interactive_session_host(s, state == ElementState::Pressed)); } }
            WindowEvent::CursorMoved { position, .. } => { if let Some(s) = self.session.take() { self.session = Some(pointer_move_interactive_session_host(s, position.x, position.y)); } }
            WindowEvent::MouseWheel { delta, .. } => {
                let scroll = match delta { MouseScrollDelta::LineDelta(_, y) => y as f64, MouseScrollDelta::PixelDelta(p) => p.y * 0.04 };
                if let Some(s) = self.session.take() { self.session = Some(scroll_interactive_session_host(s, scroll)); }
            }
            WindowEvent::KeyboardInput { event, .. } => if let PhysicalKey::Code(code) = event.physical_key {
                if let Some(s) = self.session.take() {
                    let upd = key_interactive_session_host(s, format!("{code:?}"), event.state == ElementState::Pressed);
                    self.session = Some(upd.session);
                    if upd.should_exit { self.shutdown_session(); event_loop.exit(); }
                    if upd.toggle_fullscreen { if let Some(ref w) = self.window { w.set_fullscreen(if w.fullscreen().is_some() { None } else { Some(Fullscreen::Borderless(None)) }); } }
                } else if code == KeyCode::Escape && event.state == ElementState::Pressed { self.shutdown_session(); event_loop.exit(); }
            },
            WindowEvent::RedrawRequested => {
                if self.occluded { return; }
                if self.session.is_none() {
                    match self.loader_rx.as_ref().map(|rx| rx.try_recv()) {
                        Some(Ok(Ok(SendSession(mut s)))) => {
                            self.loader_rx = None;
                            if let Some(cfg) = self.surface_config.as_ref() {
                                if (cfg.width, cfg.height) != self.load_size {
                                    match resize_interactive_session_host(s, cfg.width as i64, cfg.height as i64) {
                                        Ok(r) => s = r,
                                        Err(e) => { eprintln!("Initial resize failed: {e:?}"); event_loop.exit(); return; }
                                    }
                                }
                            }
                            if let Some(ref w) = self.window { w.set_title("ClueSurf Unified Graphics Engine (Fate -> Slang -> wgpu + Vello)"); }
                            println!("Native Metal scene ready in {:.1} ms", self.boot_start.elapsed().as_secs_f64() * 1000.0);
                            self.session = Some(s);
                        }
                        Some(Ok(Err(msg))) => { eprintln!("Scene load failed: {msg}"); self.loader_rx = None; event_loop.exit(); return; }
                        Some(Err(mpsc::TryRecvError::Disconnected)) => { eprintln!("Scene loader thread exited unexpectedly"); self.loader_rx = None; event_loop.exit(); return; }
                        Some(Err(mpsc::TryRecvError::Empty)) => { std::thread::sleep(Duration::from_millis(25)); if let Some(ref w) = self.window { w.request_redraw(); } return; }
                        None => {}
                    }
                }
                if let Some(s) = self.session.take() {
                    if let Some(frame) = self.acquire_frame() {
                        let view_id = gpu_leaf::register_texture_view(frame.texture.create_view(&wgpu::TextureViewDescriptor::default()));
                        self.session = step_and_render_interactive_session_host(s, view_id).ok();
                        gpu_leaf::destroy_handle(2, view_id);
                        if let Some(queue) = self.queue.as_ref() { queue.present(frame); }
                    } else { self.session = Some(s); return; }
                }
                if let Some(ref w) = self.window { w.request_redraw(); }
            }
            _ => {}
        }
    }
}

fn main() -> Result<()> {
    let dispatch = run_engine_cli_headless_host().map_err(|e| anyhow::anyhow!("{e:?}"))?;
    if dispatch.handled {
        if !dispatch.error_message.is_empty() { bail!("{}", dispatch.error_message); }
        return Ok(());
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = InteractiveApp::new(dispatch.options.world_manifest_path, dispatch.options.hud_enabled);
    event_loop.run_app(&mut app)?;
    Ok(())
}
