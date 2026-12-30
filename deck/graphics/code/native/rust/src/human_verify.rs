//! Live Metal-3 WebGPU shader verification for the unified Human and
//! 2 Mya Hominin subsystem.
//!
//! Validates all four Khronos `slangc`-compiled compute shaders:
//!   - `human_skin_spectral.wgsl` (`cs_shade_human_skin`)
//!   - `human_eye_cornea.wgsl`    (`cs_shade_human_eye`)
//!   - `human_hair_compute.wgsl`  (`cs_raster_human_hair`)
//!   - `human_vbd_solve.wgsl`     (`cs_solve_human_vbd`)
//!
//! Each shader is validated both as a `wgpu::ShaderModule` and as a compiled
//! `wgpu::ComputePipeline` with an explicit bind-group layout matching its
//! WGSL `@group(0) @binding(0..3)` declarations, inside a `wgpu::ErrorFilter::Validation`
//! scope so any validation or Metal compilation error is surfaced cleanly.
//!
//! All four biophysical models (Kubelka-Munk 31-band skin optics, Gullstrand-LeGrand
//! conic aspheric cornea sag, Chiang hair melanin absorption, and Stable Neo-Hookean
//! VBD tissue elasticity) live and are unit-tested in pure `.fate` under
//! `deck/graphics/code/life/*.fate` and `deck/graphics/test/hominin-anatomy.fate`.

use anyhow::{bail, Result};

pub const HUMAN_SKIN_SPECTRAL_WGSL: &str =
    include_str!(concat!(env!("OUT_DIR"), "/human_skin_spectral.wgsl"));
pub const HUMAN_EYE_CORNEA_WGSL: &str =
    include_str!(concat!(env!("OUT_DIR"), "/human_eye_cornea.wgsl"));
pub const HUMAN_HAIR_COMPUTE_WGSL: &str =
    include_str!(concat!(env!("OUT_DIR"), "/human_hair_compute.wgsl"));
pub const HUMAN_VBD_SOLVE_WGSL: &str =
    include_str!(concat!(env!("OUT_DIR"), "/human_vbd_solve.wgsl"));

pub const ENTRY_HUMAN_SKIN_SPECTRAL: &str = "cs_shade_human_skin";
pub const ENTRY_HUMAN_EYE_CORNEA: &str = "cs_shade_human_eye";
pub const ENTRY_HUMAN_HAIR_COMPUTE: &str = "cs_raster_human_hair";
pub const ENTRY_HUMAN_VBD_SOLVE: &str = "cs_solve_human_vbd";

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_3d_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D3,
            multisampled: false,
        },
        count: None,
    }
}

fn compile_and_validate_compute_shader(
    device: &wgpu::Device,
    label: &str,
    wgsl_source: &str,
    entry_point: &str,
    entries: &[wgpu::BindGroupLayoutEntry],
) -> Result<()> {
    if wgsl_source.trim().is_empty() {
        bail!("Human compute shader '{label}' WGSL source is empty");
    }
    if !wgsl_source.contains(entry_point) {
        bail!("Human compute shader '{label}' does not declare expected entry point '{entry_point}'");
    }

    let scope_guard = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(wgsl_source.into()),
    });
    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries,
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });
    let _pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(&pipeline_layout),
        module: &module,
        entry_point: Some(entry_point),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    if let Some(err) = pollster::block_on(scope_guard.pop()) {
        bail!("wgpu validation failed for human shader '{label}' ({entry_point}): {err}");
    }
    Ok(())
}

/// Validates all four Khronos `slangc`-compiled human WGSL compute shaders on
/// the given `wgpu::Device` by compiling every `ShaderModule` and constructing
/// its `wgpu::ComputePipeline` with an explicit bind-group layout.
///
/// Returns the number of validated compute pipelines (4 on success).
pub fn verify_human_shaders_on_device(device: &wgpu::Device) -> Result<usize> {
    let specs: [(&str, &str, &str, [wgpu::BindGroupLayoutEntry; 4]); 4] = [
        (
            "human.skin_spectral",
            HUMAN_SKIN_SPECTRAL_WGSL,
            ENTRY_HUMAN_SKIN_SPECTRAL,
            [
                uniform_entry(0),
                texture_3d_entry(1),
                storage_entry(2, true),
                storage_entry(3, false),
            ],
        ),
        (
            "human.eye_cornea",
            HUMAN_EYE_CORNEA_WGSL,
            ENTRY_HUMAN_EYE_CORNEA,
            [
                uniform_entry(0),
                texture_3d_entry(1),
                storage_entry(2, true),
                storage_entry(3, false),
            ],
        ),
        (
            "human.hair_compute",
            HUMAN_HAIR_COMPUTE_WGSL,
            ENTRY_HUMAN_HAIR_COMPUTE,
            [
                uniform_entry(0),
                storage_entry(1, true),
                storage_entry(2, false),
                storage_entry(3, false),
            ],
        ),
        (
            "human.vbd_solve",
            HUMAN_VBD_SOLVE_WGSL,
            ENTRY_HUMAN_VBD_SOLVE,
            [
                uniform_entry(0),
                storage_entry(1, false),
                storage_entry(2, true),
                storage_entry(3, false),
            ],
        ),
    ];

    for (label, wgsl_source, entry_point, entries) in &specs {
        compile_and_validate_compute_shader(device, label, wgsl_source, entry_point, entries)?;
    }

    Ok(specs.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metal3_wgpu_compiles_all_four_human_compute_pipelines() {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .expect("Request real Metal-3/WebGPU GPU adapter for human shader verification");

        let (device, _queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("cluesurf.human_verify.test_device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .expect("Create wgpu::Device on real GPU adapter");

        let validated_count = verify_human_shaders_on_device(&device)
            .expect("All 4 Khronos slangc-compiled human WGSL compute pipelines must compile cleanly");
        assert_eq!(validated_count, 4);
    }
}
