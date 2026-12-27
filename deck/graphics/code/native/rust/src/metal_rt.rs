use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use image::{ImageBuffer, Rgba};
use std::path::Path;
use std::time::Instant;

use crate::bvh::GpuTriangle;
use crate::path_tracer::{build_preset_scene, PhysicalSceneData};

const HARDWARE_RT_QUERY_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/hardware_rt_query.wgsl"));
const HARDWARE_RT_PATHTRACE_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/hardware_rt_pathtrace.wgsl"));

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct HardwareRtUniform {
    cam_origin_fov: [f32; 4],
    cam_forward_aspect: [f32; 4],
    cam_right_pad: [f32; 4],
    cam_up_pad: [f32; 4],
    viewport_flags: [u32; 4],
}
const _: () = assert!(std::mem::size_of::<HardwareRtUniform>() == 80);

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct HardwareRtPathtraceUniform {
    cam_origin_fov: [f32; 4],
    cam_forward_aspect: [f32; 4],
    cam_right_pad: [f32; 4],
    cam_up_pad: [f32; 4],
    viewport_flags: [u32; 4],
    sun_direction_intensity: [f32; 4],
    sky_color_exposure: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<HardwareRtPathtraceUniform>() == 112);

pub fn supports_hardware_ray_query(device: &wgpu::Device) -> bool {
    device.features().contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
}

fn cpu_oracle_hit_distance(triangles: &[GpuTriangle], ro: Vec3, rd: Vec3) -> f32 {
    let (mut best, mut found) = (10000.0_f64, false);
    for t in triangles {
        let h = crate::oracle_ray_triangle(
            ro.x as f64, ro.y as f64, ro.z as f64, rd.x as f64, rd.y as f64, rd.z as f64,
            t.v0[0] as f64, t.v0[1] as f64, t.v0[2] as f64, t.v1[0] as f64, t.v1[1] as f64, t.v1[2] as f64,
            t.v2[0] as f64, t.v2[1] as f64, t.v2[2] as f64, 0.001, best,
        );
        if h.hit && h.distance < best { best = h.distance; found = true; }
    }
    if found { best as f32 } else { -1.0 }
}

fn readback_raw_hits(device: &wgpu::Device, queue: &wgpu::Queue, src: &wgpu::Buffer, count: usize) -> Result<Vec<[f32; 4]>> {
    let bytes = (count * 16) as u64;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("metalrt.readback"), size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("metalrt.copy") });
    enc.copy_buffer_to_buffer(src, 0, &staging, 0, bytes);
    queue.submit(Some(enc.finish()));
    let (tx, rx) = std::sync::mpsc::channel();
    staging.slice(..).map_async(wgpu::MapMode::Read, move |res| { let _ = tx.send(res); });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().context("Waiting for MetalRT hit readback")?.context("Mapping MetalRT hit buffer")?;
    let data = staging.slice(..).get_mapped_range().map_err(|e| anyhow::anyhow!("Map MetalRT range failed: {e:?}"))?;
    let out = bytemuck::cast_slice::<u8, [f32; 4]>(&data).to_vec();
    drop(data);
    staging.unmap();
    Ok(out)
}

fn readback_u32_slice(device: &wgpu::Device, queue: &wgpu::Queue, src: &wgpu::Buffer, count: usize) -> Result<Vec<u32>> {
    let bytes = (count * 4) as u64;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("metalrt.stats_readback"), size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("metalrt.stats_copy") });
    enc.copy_buffer_to_buffer(src, 0, &staging, 0, bytes);
    queue.submit(Some(enc.finish()));
    let (tx, rx) = std::sync::mpsc::channel();
    staging.slice(..).map_async(wgpu::MapMode::Read, move |res| { let _ = tx.send(res); });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().context("Waiting for MetalRT stats readback")?.context("Mapping MetalRT stats buffer")?;
    let data = staging.slice(..).get_mapped_range().map_err(|e| anyhow::anyhow!("Map MetalRT stats range failed: {e:?}"))?;
    let out = bytemuck::cast_slice::<u8, u32>(&data).to_vec();
    drop(data);
    staging.unmap();
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn run_metalrt_pathtrace_pass(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tlas: &wgpu::Tlas,
    scene: &PhysicalSceneData,
    output_dir: &Path,
    width: u32,
    height: u32,
    samples_per_pixel: u32,
) -> Result<(f64, i64, i64)> {
    let ray_count = (width as usize) * (height as usize);
    let (origin, forward, right, up) = scene.camera.basis();
    let (tan_half_fov, aspect) = ((scene.camera.fov_degrees.to_radians() * 0.5).tan(), (width as f32) / (height as f32));
    let sun_dir = Vec3::from_array(scene.environment.sun_direction).normalize_or_zero();
    let sun_intensity = (scene.environment.sun_color[0] + scene.environment.sun_color[1] + scene.environment.sun_color[2]) / 3.0;
    let uniform = HardwareRtPathtraceUniform {
        cam_origin_fov: [origin.x, origin.y, origin.z, tan_half_fov],
        cam_forward_aspect: [forward.x, forward.y, forward.z, aspect],
        cam_right_pad: [right.x, right.y, right.z, 0.0],
        cam_up_pad: [up.x, up.y, up.z, 0.0],
        viewport_flags: [width, height, samples_per_pixel.max(1), 1],
        sun_direction_intensity: [sun_dir.x, sun_dir.y, sun_dir.z, sun_intensity.max(1.2)],
        sky_color_exposure: [
            scene.environment.sky_color[0],
            scene.environment.sky_color[1],
            scene.environment.sky_color[2],
            scene.environment.exposure.max(0.5),
        ],
    };
    let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("metalrt.pt_uniform"), size: std::mem::size_of::<HardwareRtPathtraceUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    queue.write_buffer(&uniform_buf, 0, bytemuck::bytes_of(&uniform));

    let tri_bytes: &[u8] = bytemuck::cast_slice(&scene.triangles);
    let tri_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("metalrt.pt_triangles"), size: tri_bytes.len().max(96) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    if !tri_bytes.is_empty() { queue.write_buffer(&tri_buf, 0, tri_bytes); }

    let mat_bytes: &[u8] = bytemuck::cast_slice(&scene.materials);
    let mat_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("metalrt.pt_materials"), size: mat_bytes.len().max(80) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    if !mat_bytes.is_empty() { queue.write_buffer(&mat_buf, 0, mat_bytes); }

    let out_radiance_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("metalrt.pt_out_radiance"), size: (ray_count * 16) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let out_stats_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("metalrt.pt_out_stats"), size: 16,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    queue.write_buffer(&out_stats_buf, 0, bytemuck::cast_slice(&[0u32; 4]));

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("metalrt.pathtrace"), source: wgpu::ShaderSource::Wgsl(HARDWARE_RT_PATHTRACE_WGSL.into()),
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("metalrt.pt_bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } },
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::AccelerationStructure { vertex_return: false } },
            wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None } },
            wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None } },
            wgpu::BindGroupLayoutEntry { binding: 4, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None } },
            wgpu::BindGroupLayoutEntry { binding: 5, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None } },
        ],
    });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("metalrt.pt_pl"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("metalrt.pt_pipeline"), layout: Some(&pl), module: &shader, entry_point: Some("cs_hardware_rt_pathtrace"), compilation_options: Default::default(), cache: None,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("metalrt.pt_bg"), layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: tlas.as_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: tri_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: mat_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: out_radiance_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: out_stats_buf.as_entire_binding() },
        ],
    });

    let t_pt = Instant::now();
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("metalrt.pt_trace") });
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("metalrt.pt_pass"), timestamp_writes: None });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
    }
    queue.submit(Some(enc.finish()));
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let pt_ms = t_pt.elapsed().as_secs_f64() * 1000.0;

    let radiance = readback_raw_hits(device, queue, &out_radiance_buf, ray_count)?;
    let stats = readback_u32_slice(device, queue, &out_stats_buf, 4)?;
    let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(width, height);
    for (i, px) in radiance.iter().enumerate() {
        let rgba = Rgba([
            (px[0].clamp(0.0, 1.0) * 255.0) as u8,
            (px[1].clamp(0.0, 1.0) * 255.0) as u8,
            (px[2].clamp(0.0, 1.0) * 255.0) as u8,
            255,
        ]);
        img.put_pixel((i as u32) % width, (i as u32) / width, rgba);
    }
    img.save(output_dir.join("metalrt-pathtrace.png"))?;
    let shadow_rays = stats.get(1).copied().unwrap_or(0) as i64;
    let bounce_rays = stats.get(2).copied().unwrap_or(0) as i64;
    Ok((pt_ms, shadow_rays, bounce_rays))
}

pub fn run_hardware_rt_benchmark(
    device: &wgpu::Device, queue: &wgpu::Queue, output_dir: &Path, width: u32, height: u32, samples: u32,
) -> Result<()> {
    std::fs::create_dir_all(output_dir)?;
    let (width, height) = (width.max(8), height.max(8));
    let safe_samples = samples.max(1);
    let ray_count = (width as usize) * (height as usize);
    let pt_plan = crate::host_build_metalrt_pathtrace_plan(width as i64, height as i64, safe_samples as i64, 2, true, false);
    let scene = build_preset_scene("cornell-box")?;
    let tri_count = scene.triangles.len();
    if !supports_hardware_ray_query(device) {
        let report = crate::host_summarize_hardware_rt_pathtrace_benchmark(
            "software-bvh".to_string(), false, ray_count as i64, tri_count as i64, 0,
            0.0, 0.0, 0.0, 0, 0, 64, 0.0, 0, 0, 0,
        );
        let path = output_dir.join("metalrt-report.json");
        std::fs::write(&path, crate::host_render_hardware_rt_pathtrace_report_json(&report))?;
        println!("benchmark-metalrt fallback: EXPERIMENTAL_RAY_QUERY unavailable -> {}", path.display());
        return Ok(());
    }

    let vertices: Vec<[f32; 3]> = scene.triangles.iter().flat_map(|t| [t.v0, t.v1, t.v2]).collect();
    let vertex_bytes: &[u8] = bytemuck::cast_slice(&vertices);
    let vertex_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("metalrt.vertices"), size: vertex_bytes.len().max(16) as u64,
        usage: wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    queue.write_buffer(&vertex_buf, 0, vertex_bytes);

    let size_desc = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3, vertex_count: vertices.len() as u32,
        index_format: None, index_count: None, flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
    };
    let blas = device.create_blas(
        &wgpu::CreateBlasDescriptor { label: Some("metalrt.blas"), flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE, update_mode: wgpu::AccelerationStructureUpdateMode::Build },
        wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![size_desc.clone()] },
    );
    let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("metalrt.tlas"), max_instances: 1, flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE, update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    });
    tlas[0] = Some(wgpu::TlasInstance::new(&blas, [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], 1, 0xFF));

    let t_blas = Instant::now();
    let blas_entry = wgpu::BlasBuildEntry {
        blas: &blas,
        geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
            size: &size_desc, vertex_buffer: &vertex_buf, first_vertex: 0, vertex_stride: 12,
            index_buffer: None, first_index: None, transform_buffer: None, transform_buffer_offset: None,
        }]),
    };
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("metalrt.blas_build") });
    enc.build_acceleration_structures(&[blas_entry], &[]);
    queue.submit(Some(enc.finish()));
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let blas_build_ms = t_blas.elapsed().as_secs_f64() * 1000.0;

    let t_tlas = Instant::now();
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("metalrt.tlas_build") });
    enc.build_acceleration_structures(&[], std::iter::once(&tlas));
    queue.submit(Some(enc.finish()));
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let tlas_build_ms = t_tlas.elapsed().as_secs_f64() * 1000.0;

    let (origin, forward, right, up) = scene.camera.basis();
    let (tan_half_fov, aspect) = ((scene.camera.fov_degrees.to_radians() * 0.5).tan(), (width as f32) / (height as f32));
    let uniform = HardwareRtUniform {
        cam_origin_fov: [origin.x, origin.y, origin.z, tan_half_fov], cam_forward_aspect: [forward.x, forward.y, forward.z, aspect],
        cam_right_pad: [right.x, right.y, right.z, 0.0], cam_up_pad: [up.x, up.y, up.z, 0.0], viewport_flags: [width, height, 0, 0],
    };
    let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("metalrt.uniform"), size: std::mem::size_of::<HardwareRtUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    queue.write_buffer(&uniform_buf, 0, bytemuck::bytes_of(&uniform));
    let out_hits_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("metalrt.out_hits"), size: (ray_count * 16) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("metalrt.query"), source: wgpu::ShaderSource::Wgsl(HARDWARE_RT_QUERY_WGSL.into()) });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("metalrt.bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } },
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::AccelerationStructure { vertex_return: false } },
            wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None } },
        ],
    });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("metalrt.pl"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("metalrt.pipeline"), layout: Some(&pl), module: &shader, entry_point: Some("cs_hardware_rt_query"), compilation_options: Default::default(), cache: None,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("metalrt.bg"), layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: tlas.as_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: out_hits_buf.as_entire_binding() },
        ],
    });

    let t_trace = Instant::now();
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("metalrt.trace") });
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("metalrt.pass"), timestamp_writes: None });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
    }
    queue.submit(Some(enc.finish()));
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let trace_ms = t_trace.elapsed().as_secs_f64() * 1000.0;

    let hits = readback_raw_hits(device, queue, &out_hits_buf, ray_count)?;
    let hit_count = hits.iter().filter(|h| h[0] > 0.0).count();
    let mut parity_matched = 0usize;
    for gy in 0..8u32 {
        for gx in 0..8u32 {
            let (px, py) = (((gx * 2 + 1) * width / 16).min(width - 1), ((gy * 2 + 1) * height / 16).min(height - 1));
            let gpu_t = hits[(py * width + px) as usize][0];
            let (ndc_x, ndc_y) = (((px as f32 + 0.5) / width as f32) * 2.0 - 1.0, 1.0 - ((py as f32 + 0.5) / height as f32) * 2.0);
            let rd = (forward + right * (ndc_x * aspect * tan_half_fov) + up * (ndc_y * tan_half_fov)).normalize();
            let cpu_t = cpu_oracle_hit_distance(&scene.triangles, origin, rd);
            if (gpu_t < 0.0 && cpu_t < 0.0) || (gpu_t > 0.0 && cpu_t > 0.0 && (gpu_t - cpu_t).abs() <= 0.02) { parity_matched += 1; }
        }
    }
    let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(width, height);
    for (i, h) in hits.iter().enumerate() {
        let px = if h[0] > 0.0 {
            Rgba([(h[1].clamp(0.0, 1.0) * 255.0) as u8, (h[2].clamp(0.0, 1.0) * 255.0) as u8, ((1.0 / (1.0 + h[0] * 0.25)).clamp(0.0, 1.0) * 255.0) as u8, 255])
        } else { Rgba([12, 16, 24, 255]) };
        img.put_pixel((i as u32) % width, (i as u32) / width, px);
    }
    img.save(output_dir.join("metalrt-hits.png"))?;

    let (pathtrace_ms, shadow_rays, bounce_rays) = run_metalrt_pathtrace_pass(
        device, queue, &tlas, &scene, output_dir, width, height, safe_samples,
    )?;

    let report = crate::host_summarize_hardware_rt_pathtrace_benchmark(
        "metal-rt".to_string(), true, ray_count as i64, tri_count as i64, 1,
        blas_build_ms, tlas_build_ms, trace_ms, hit_count as i64, parity_matched as i64, 64,
        pathtrace_ms, pt_plan.estimated_primary_rays, shadow_rays, bounce_rays,
    );
    let report_path = output_dir.join("metalrt-report.json");
    std::fs::write(&report_path, crate::host_render_hardware_rt_pathtrace_report_json(&report))?;
    println!(
        "benchmark-metalrt {}x{} ({}spp) | BLAS={:.2}ms TLAS={:.2}ms query={:.2}ms ({:.1} MRays/s) | pt={:.2}ms ({:.1} MRays/s, shadow={}, bounce={}) | hits={}/{} | parity={}/64 -> {}",
        width, height, safe_samples, blas_build_ms, tlas_build_ms, trace_ms, report.million_rays_per_second,
        pathtrace_ms, report.pathtrace_million_rays_per_second, shadow_rays, bounce_rays,
        hit_count, ray_count, parity_matched, report_path.display()
    );
    Ok(())
}
