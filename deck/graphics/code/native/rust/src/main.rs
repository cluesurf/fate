#![allow(dead_code, unused_variables, unused_mut, unused_parens, non_snake_case, unused_assignments)]
include!(concat!(env!("OUT_DIR"), "/fate_world_engine.rs"));
include!(concat!(env!("OUT_DIR"), "/embedded_wgsl.rs"));

mod leaf;
#[cfg(test)]
mod tests;

pub use leaf::{asset_leaf, gpu_leaf, host_leaf, oidn_leaf, vello_leaf};

use anyhow::{bail, Context, Result};
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{Fullscreen, Window, WindowId};

struct InteractiveApp {
    manifest_path: String,
    hud_enabled: bool,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    device: Option<wgpu::Device>,
    queue: Option<wgpu::Queue>,
    session: Option<InteractiveSessionState>,
}

impl InteractiveApp {
    fn new(manifest_path: String, hud_enabled: bool) -> Self {
        Self { manifest_path, hud_enabled, window: None, surface: None, surface_config: None, device: None, queue: None, session: None }
    }

    fn init_gpu(&mut self, window: Arc<Window>) -> Result<()> {
        let size = window.inner_size();
        let inst = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = inst.create_surface(window.clone())?;
        let adapter = pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance, compatible_surface: Some(&surface), force_fallback_adapter: false, apply_limit_buckets: false,
        })).context("Requesting window-compatible GPU adapter")?;
        let (device, queue) = gpu_leaf::request_device_for_adapter(&adapter, "cluesurf.engine.window_device")?;
        let caps = surface.get_capabilities(&adapter);
        let fallback_fmt = caps.formats.first().copied().context("Surface reported no supported texture formats")?;
        let format = caps.formats.iter().copied().find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm)).unwrap_or(fallback_fmt);
        let alpha_mode = caps.alpha_modes.first().copied().unwrap_or(wgpu::CompositeAlphaMode::Auto);
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format, color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1), height: size.height.max(1), present_mode: wgpu::PresentMode::Fifo,
            alpha_mode, view_formats: vec![], desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);
        let dev_id = gpu_leaf::register_device_queue(device.clone(), queue.clone());
        let session = init_interactive_session_host(dev_id, gpu_leaf::format_code(format), surface_config.width as i64, surface_config.height as i64, self.manifest_path.clone(), self.hud_enabled)
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
        if !session.error_message.is_empty() {
            gpu_leaf::destroy_handle(10, dev_id);
            bail!("{}", session.error_message);
        }
        println!("Native Metal window ready: {}x{} ({:?})", size.width, size.height, format);
        self.window = Some(window.clone()); self.surface = Some(surface); self.surface_config = Some(surface_config);
        self.device = Some(device); self.queue = Some(queue); self.session = Some(session);
        window.request_redraw();
        Ok(())
    }

    fn shutdown_session(&mut self) {
        if let Some(session) = self.session.take() {
            let _ = destroy_interactive_session_host(&session);
        }
    }
}

impl Drop for InteractiveApp {
    fn drop(&mut self) { self.shutdown_session(); }
}

impl ApplicationHandler for InteractiveApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes().with_title("ClueSurf Unified Graphics Engine (Fate -> Slang -> wgpu + Vello)").with_inner_size(LogicalSize::new(1280.0, 720.0));
            let window = Arc::new(event_loop.create_window(attrs).expect("Create native Metal window"));
            self.init_gpu(window).expect("Initialize GPU engine");
        } else if let Some(ref w) = self.window { w.request_redraw(); }
    }
    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) { if let Some(ref w) = self.window { w.request_redraw(); } }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => { self.shutdown_session(); event_loop.exit(); }
            WindowEvent::Resized(ns) => if ns.width > 0 && ns.height > 0 {
                if let (Some(surface), Some(cfg), Some(device)) = (self.surface.as_ref(), self.surface_config.as_mut(), self.device.as_ref()) {
                    cfg.width = ns.width; cfg.height = ns.height; surface.configure(device, cfg);
                    if let Some(s) = self.session.take() { self.session = resize_interactive_session_host(s, ns.width as i64, ns.height as i64).ok(); }
                }
            },
            WindowEvent::MouseInput { state, button, .. } if button == MouseButton::Left => {
                if let Some(s) = self.session.take() { self.session = Some(pointer_button_interactive_session_host(s, state == ElementState::Pressed)); }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(s) = self.session.take() { self.session = Some(pointer_move_interactive_session_host(s, position.x, position.y)); }
            }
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
                }
            },
            WindowEvent::RedrawRequested => {
                if let (Some(surface), Some(device), Some(queue), Some(s)) = (self.surface.as_ref(), self.device.as_ref(), self.queue.as_ref(), self.session.take()) {
                    let frame = match surface.get_current_texture() {
                        wgpu::CurrentSurfaceTexture::Success(tex) | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => tex,
                        wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => { if let Some(cfg) = self.surface_config.as_ref() { surface.configure(device, cfg); } self.session = Some(s); return; }
                        _ => { self.session = Some(s); return; }
                    };
                    let view_id = gpu_leaf::register_texture_view(frame.texture.create_view(&wgpu::TextureViewDescriptor::default()));
                    self.session = step_and_render_interactive_session_host(s, view_id).ok();
                    gpu_leaf::destroy_handle(2, view_id);
                    queue.present(frame);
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
