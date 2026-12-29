use anyhow::Result;
use image::{ImageBuffer, Rgba};
use std::path::Path;
use std::time::Instant;

use crate::ibl::IblResources;
use crate::render_graph::RenderGraphTargets;
use crate::renderer_2d::{HudTelemetry, VelloOverlayRenderer};
use crate::renderer_3d::Renderer3d;
use crate::video::readback_rgba_texture;
use crate::world::WorldScene;
use crate::{CameraKeyframe, CameraPreset, InteractiveCamera};

#[allow(clippy::too_many_arguments)]
pub fn run_visual_audit(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer_3d: &Renderer3d,
    renderer_2d: &mut VelloOverlayRenderer,
    ibl: &IblResources,
    scene: &WorldScene,
    presets: &[CameraPreset],
    keyframes: &[CameraKeyframe],
    output_directory: &Path,
    width: u32,
    height: u32,
) -> Result<()> {
    std::fs::create_dir_all(output_directory)?;
    let targets = RenderGraphTargets::new(device, width, height);
    let output_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("audit.output_rgba"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let output_view = output_texture.create_view(&wgpu::TextureViewDescriptor::default());

    let mut shots: Vec<(String, InteractiveCamera, f32, bool)> = Vec::new();
    for (idx, preset) in presets.iter().enumerate() {
        shots.push((
            crate::slugify_audit_preset_name(&preset.name, (idx + 1) as i64),
            crate::make_camera_from_preset(preset.clone()),
            (idx as f32) * 1.4,
            true,
        ));
    }
    for spec in crate::build_audit_timeline_shots() {
        shots.push((
            spec.file_name,
            crate::evaluate_camera_keyframes(keyframes, spec.timeline_fraction),
            spec.elapsed_seconds as f32,
            spec.show_hud,
        ));
    }
    shots.push((
        "12-outer-forest-land-anywhere.png".to_string(),
        crate::make_camera_from_preset(CameraPreset {
            name: "Outer Forest Land-Anywhere".to_string(),
            position_x: 145.0, position_y: 44.0, position_z: -310.0,
            target_x: 35.0, target_y: 120.0, target_z: -1400.0,
            field_of_view_degrees: 54.0,
        }),
        4.0,
        false,
    ));
    shots.push((
        "13-creek-shore-water-close.png".to_string(),
        crate::make_camera_from_preset(CameraPreset {
            name: "Creek Shore & Refracted Bed".to_string(),
            position_x: 3.1, position_y: 0.95, position_z: 3.9,
            target_x: 5.4, target_y: -0.25, target_z: 1.0,
            field_of_view_degrees: 46.0,
        }),
        60.0,
        false,
    ));
    shots.push((
        "14-forest-floor-rock-macro.png".to_string(),
        crate::make_camera_from_preset(CameraPreset {
            name: "Forest Floor & Volcanic Rock Macro".to_string(),
            position_x: 5.5, position_y: 1.15, position_z: 1.6,
            target_x: 6.62, target_y: 0.15, target_z: 0.62,
            field_of_view_degrees: 44.0,
        }),
        5.0,
        false,
    ));
    shots.push((
        "15-rock-micron-15cm-macro.png".to_string(),
        crate::make_camera_from_preset(CameraPreset {
            name: "Volcanic Rock 15cm Micron Macro".to_string(),
            position_x: 6.18, position_y: 0.42, position_z: 1.02,
            target_x: 6.62, target_y: 0.24, target_z: 0.62,
            field_of_view_degrees: 42.0,
        }),
        5.5,
        false,
    ));

    let mut last_gpu_ms = 12.0f32;
    for _warm_idx in 0..2 {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("audit.warmup") });
        renderer_3d.encode_frame(device, queue, &mut encoder, &targets, &output_view, ibl, scene, &shots[0].1, 0.0, false);
        queue.submit(Some(encoder.finish()));
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
    }

    for (filename, camera, time_sec, show_hud) in &shots {
        // Warm 1 frame at this camera cell so Cascade 0 shadow cache is populated,
        // measuring true steady-state interactive GPU frame time!
        {
            let mut warm_enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("audit.cell_warm") });
            renderer_3d.encode_frame(device, queue, &mut warm_enc, &targets, &output_view, ibl, scene, camera, *time_sec, false);
            queue.submit(Some(warm_enc.finish()));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
        }
        if *show_hud {
            let telemetry = HudTelemetry {
                preset_name: &camera.active_preset_name,
                fps: 1000.0 / last_gpu_ms.max(0.5),
                frame_ms: last_gpu_ms,
                width,
                height,
                yaw_radians: camera.yaw as f32,
            };
            renderer_2d.render(device, queue, &targets.overlay_2d_view, &telemetry)?;
        }
        let frame_start = Instant::now();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("audit.frame_encoder") });
        renderer_3d.encode_frame(device, queue, &mut encoder, &targets, &output_view, ibl, scene, camera, *time_sec, *show_hud);
        queue.submit(Some(encoder.finish()));
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let gpu_ms = frame_start.elapsed().as_secs_f32() * 1000.0;
        last_gpu_ms = gpu_ms;

        let pixels = readback_rgba_texture(device, queue, &output_texture, width, height)?;
        let image_buf: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(width, height, pixels)
            .ok_or_else(|| anyhow::anyhow!("Invalid RGBA buffer dimensions"))?;
        let out_path = output_directory.join(filename);
        image_buf.save(&out_path)?;
        println!("audit shot {:32} {:6.2} ms ({:5.1} FPS) -> {}", filename, gpu_ms, 1000.0 / gpu_ms.max(0.1), out_path.display());
    }
    Ok(())
}
