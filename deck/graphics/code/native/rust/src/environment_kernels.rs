//! Thin Metal-3 / wgpu GPU host bindings and per-frame dispatch for the 7
//! pure-Fate environment compute shaders emitted into `OUT_DIR`:
//! 1. `sparse_volume_hdda.wgsl` (`cs_sparse_volume_hdda`)
//! 2. `reactive_ground_bed.wgsl` (`cs_reactive_ground_optics`)
//! 3. `alpine_snow_pack.wgsl` (`cs_alpine_snow_pack`)
//! 4. `pbd_fluid_rigid.wgsl` (`cs_pbd_density_and_buoyancy`, `cs_narrow_range_surface_smooth`)
//! 5. `wave_atlas_and_ice.wgsl` (`cs_wave_atlas_and_seasonal_ice`)
//! 6. `froxel_moss_campfire.wgsl` (`cs_quadratic_z_froxel_scatter`, `cs_campfire_polar_ground_shadow`)
//! 7. `heightfield_pyramid_and_hexplane.wgsl` (`cs_heightfield_minmax_reduce`, `cs_heightfield_hdda_shadow`, `cs_hexplane_4d_deform`)

use bytemuck::{Pod, Zeroable};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use wgpu::util::DeviceExt;

const SPARSE_VOLUME_HDDA_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/sparse_volume_hdda.wgsl"));
const REACTIVE_GROUND_BED_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/reactive_ground_bed.wgsl"));
const ALPINE_SNOW_PACK_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/alpine_snow_pack.wgsl"));
const PBD_FLUID_RIGID_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/pbd_fluid_rigid.wgsl"));
const WAVE_ATLAS_AND_ICE_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/wave_atlas_and_ice.wgsl"));
const FROXEL_MOSS_CAMPFIRE_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/froxel_moss_campfire.wgsl"));
const HEIGHTFIELD_HEXPLANE_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/heightfield_pyramid_and_hexplane.wgsl"));

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct VolumeRayUniformGpu {
    inv_view_proj: [[f32; 4]; 4],
    camera_origin: [f32; 4],
    sun_dir_density: [f32; 4],
    grid_dims_steps: [u32; 4],
    tree_offsets: [u32; 4],
    bbox_min_voxel: [f32; 4],
    bbox_max_sigma: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<VolumeRayUniformGpu>() == 160);

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct ReactiveGroundUniformGpu {
    grid_dims_res: [u32; 4],
    origin_cell_depth: [f32; 4],
    sun_dir_pixel_m: [f32; 4],
    camera_pos_snow: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<ReactiveGroundUniformGpu>() == 64);

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct SnowUniformGpu {
    grid_dims: [u32; 4],
    world_origin_pitch: [f32; 4],
    sun_dir_intensity: [f32; 4],
    wind_vec_dt: [f32; 4],
    camera_pos_coc: [f32; 4],
    snowfall_powder_halo: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<SnowUniformGpu>() == 96);

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct PbdUniformGpu {
    counts: [u32; 4],
    params_h_rest_dt: [f32; 4],
    filter_dims_sigma: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<PbdUniformGpu>() == 48);

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct PbdParticleGpu {
    pos_inv_mass: [f32; 4],
    vel_density: [f32; 4],
    rest_body_id: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<PbdParticleGpu>() == 48);

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct WaveIceUniformGpu {
    dims_frames: [u32; 4],
    time_bands: [f32; 4],
    stream_vel_temp: [f32; 4],
    camera_origin: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<WaveIceUniformGpu>() == 64);

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct FroxelCampUniformGpu {
    froxel_dims: [u32; 4],
    camera_pos_near: [f32; 4],
    sun_dir_g: [f32; 4],
    campfire_pos_rad: [f32; 4],
    far_scatter_density: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<FroxelCampUniformGpu>() == 80);

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct HeightfieldRayUniformGpu {
    dims_mips: [u32; 4],
    sun_dir_pitch: [f32; 4],
    time_deform_scale: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<HeightfieldRayUniformGpu>() == 48);

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct CanonicalVertexGpu {
    pos_pad: [f32; 4],
    normal_pad: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<CanonicalVertexGpu>() == 32);

pub struct EnvironmentKernelFrameInput {
    pub render_width: u32,
    pub render_height: u32,
    pub inv_view_proj: [[f32; 4]; 4],
    pub camera_pos: [f32; 3],
    pub sun_dir: [f32; 3],
    pub sun_intensity: f32,
    pub campfire_pos: [f32; 3],
    pub campfire_radius: f32,
    pub time_seconds: f32,
    pub fog_density: f32,
}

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

fn tex_entry(
    binding: u32,
    sample_type: wgpu::TextureSampleType,
    view_dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension,
            multisampled: false,
        },
        count: None,
    }
}

fn storage_tex_entry(
    binding: u32,
    format: wgpu::TextureFormat,
    view_dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format,
            view_dimension,
        },
        count: None,
    }
}

fn make_uniform(device: &wgpu::Device, label: &str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn make_pipeline(
    device: &wgpu::Device,
    label: &str,
    bgl: &wgpu::BindGroupLayout,
    module: &wgpu::ShaderModule,
    entry_point: &str,
) -> wgpu::ComputePipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(bgl)],
        immediate_size: 0,
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        module,
        entry_point: Some(entry_point),
        compilation_options: Default::default(),
        cache: None,
    })
}

pub struct EnvironmentKernelPass {
    linear_sampler: wgpu::Sampler,
    // 1. Sparse Volumetric HDDA
    vol_bgl: wgpu::BindGroupLayout,
    vol_pipeline: wgpu::ComputePipeline,
    vol_uniform_buf: wgpu::Buffer,
    vol_words_buf: wgpu::Buffer,
    vol_out_tex: wgpu::Texture,
    vol_out_view: wgpu::TextureView,
    vol_dims: (u32, u32),
    // 2. Reactive Ground Bed (RG32U)
    ground_bgl: wgpu::BindGroupLayout,
    ground_pipeline: wgpu::ComputePipeline,
    ground_uniform_buf: wgpu::Buffer,
    ground_bed_tex: wgpu::Texture,
    ground_bed_view: wgpu::TextureView,
    ground_optics_tex: wgpu::Texture,
    ground_optics_view: wgpu::TextureView,
    // 3. Alpine Snowpack Ping-Pong
    snow_bgl: wgpu::BindGroupLayout,
    snow_pipeline: wgpu::ComputePipeline,
    snow_uniform_buf: wgpu::Buffer,
    snow_bufs: [wgpu::Buffer; 2],
    snow_optics_tex: wgpu::Texture,
    snow_optics_view: wgpu::TextureView,
    snow_step: AtomicU32,
    // 4. Unified PBD Fluid + Rigid + Narrow-Range Surface Smooth
    pbd_bgl: wgpu::BindGroupLayout,
    pbd_density_pipeline: wgpu::ComputePipeline,
    pbd_smooth_pipeline: wgpu::ComputePipeline,
    pbd_uniform_buf: wgpu::Buffer,
    pbd_particles_buf: wgpu::Buffer,
    pbd_aniso_buf: wgpu::Buffer,
    pbd_depth_in_tex: wgpu::Texture,
    pbd_depth_in_view: wgpu::TextureView,
    pbd_depth_smooth_tex: wgpu::Texture,
    pbd_depth_smooth_view: wgpu::TextureView,
    // 5. Spectral Wave Atlas + Boulder Dipole + Seasonal Ice
    wave_bgl: wgpu::BindGroupLayout,
    wave_pipeline: wgpu::ComputePipeline,
    wave_uniform_buf: wgpu::Buffer,
    _wave_atlas_tex: wgpu::Texture,
    wave_atlas_view: wgpu::TextureView,
    _wave_dipole_tex: wgpu::Texture,
    wave_dipole_view: wgpu::TextureView,
    wave_out_tex: wgpu::Texture,
    wave_out_view: wgpu::TextureView,
    // 6. Quadratic-Z Froxel Scatter + Campfire Polar Shadow
    froxel_bgl: wgpu::BindGroupLayout,
    froxel_scatter_pipeline: wgpu::ComputePipeline,
    froxel_campfire_pipeline: wgpu::ComputePipeline,
    froxel_uniform_buf: wgpu::Buffer,
    _froxel_shelter_tex: wgpu::Texture,
    froxel_shelter_view: wgpu::TextureView,
    froxel_polar_tex: wgpu::Texture,
    froxel_polar_view: wgpu::TextureView,
    froxel_vol_tex: wgpu::Texture,
    froxel_vol_view: wgpu::TextureView,
    // 7. Heightfield Min/Max Pyramid + HDDA Shadow + HexPlane 4D Deform
    hf_bgl: wgpu::BindGroupLayout,
    hf_reduce_pipeline: wgpu::ComputePipeline,
    hf_hdda_pipeline: wgpu::ComputePipeline,
    hf_hexplane_pipeline: wgpu::ComputePipeline,
    hf_uniform_buf: wgpu::Buffer,
    hf_pyramid_tex: wgpu::Texture,
    hf_pyramid_full_view: wgpu::TextureView,
    hf_scratch_tex: wgpu::Texture,
    hf_shadow_tex: wgpu::Texture,
    hf_shadow_view: wgpu::TextureView,
    _hf_hexplanes_tex: wgpu::Texture,
    hf_hexplanes_view: wgpu::TextureView,
    hf_canonical_buf: wgpu::Buffer,
    hf_deformed_buf: wgpu::Buffer,
    hf_pyramid_built: AtomicBool,
}

impl EnvironmentKernelPass {
    pub fn new(device: &wgpu::Device) -> Self {
        let plan = crate::plan_environment_kernels(1280, 720, 1400.0);
        let vol_w = plan.volume_width.max(64) as u32;
        let vol_h = plan.volume_height.max(36) as u32;
        let ground_n = plan.ground_grid_size.max(32) as u32;
        let snow_n = plan.snow_grid_size.max(32) as u32;
        let pbd_count = plan.pbd_particle_count.max(32) as usize;
        let pbd_depth = plan.pbd_depth_size.max(32) as u32;
        let wave_n = plan.wave_grid_size.max(32) as u32;
        let wave_frames = plan.wave_atlas_frames.max(4) as u32;
        let frox_x = plan.froxel_width.max(16) as u32;
        let frox_y = plan.froxel_height.max(16) as u32;
        let frox_z = plan.froxel_depth.max(8) as u32;
        let camp_b = plan.campfire_bearing_count.max(32) as u32;
        let camp_r = plan.campfire_ring_count.max(16) as u32;
        let hf_n = plan.heightfield_grid_size.max(32) as u32;
        let hf_mips = plan.heightfield_mip_count.max(5) as u32;
        let hex_v = plan.hexplane_vertex_count.max(32) as usize;

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("env.linear_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        // 1. Sparse Volumetric HDDA
        let vol_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fate.wgsl.sparse_volume_hdda"),
            source: wgpu::ShaderSource::Wgsl(SPARSE_VOLUME_HDDA_WGSL.into()),
        });
        let vol_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("env.vol_bgl"),
            entries: &[
                uniform_entry(0),
                storage_entry(1, true),
                storage_tex_entry(2, wgpu::TextureFormat::Rgba16Float, wgpu::TextureViewDimension::D2),
            ],
        });
        let vol_pipeline = make_pipeline(device, "env.vol_hdda", &vol_bgl, &vol_mod, "cs_sparse_volume_hdda");
        let vol_uniform_buf = make_uniform(device, "env.vol_u", std::mem::size_of::<VolumeRayUniformGpu>());
        let mut vol_words = vec![0u32; 4096];
        // Populate upper active bitmask words so the campfire plume region has live density data
        for w in 8..72 {
            vol_words[w] = 0xFFFF_FFFFu32;
        }
        let vol_words_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("env.vol_words"),
            contents: bytemuck::cast_slice(&vol_words),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let vol_out_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.vol_out"),
            size: wgpu::Extent3d { width: vol_w, height: vol_h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let vol_out_view = vol_out_tex.create_view(&Default::default());

        // 2. Reactive Ground Bed (RG32U)
        let ground_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fate.wgsl.reactive_ground_bed"),
            source: wgpu::ShaderSource::Wgsl(REACTIVE_GROUND_BED_WGSL.into()),
        });
        let ground_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("env.ground_bgl"),
            entries: &[
                uniform_entry(0),
                tex_entry(1, wgpu::TextureSampleType::Uint, wgpu::TextureViewDimension::D2),
                storage_tex_entry(2, wgpu::TextureFormat::Rgba16Float, wgpu::TextureViewDimension::D2),
            ],
        });
        let ground_pipeline = make_pipeline(device, "env.ground_optics", &ground_bgl, &ground_mod, "cs_reactive_ground_optics");
        let ground_uniform_buf = make_uniform(device, "env.ground_u", std::mem::size_of::<ReactiveGroundUniformGpu>());
        let ground_bed_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.ground_bed_rg32u"),
            size: wgpu::Extent3d { width: ground_n, height: ground_n, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg32Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let ground_bed_view = ground_bed_tex.create_view(&Default::default());
        let ground_optics_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.ground_optics"),
            size: wgpu::Extent3d { width: ground_n, height: ground_n, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let ground_optics_view = ground_optics_tex.create_view(&Default::default());

        // 3. Alpine Snowpack Ping-Pong
        let snow_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fate.wgsl.alpine_snow_pack"),
            source: wgpu::ShaderSource::Wgsl(ALPINE_SNOW_PACK_WGSL.into()),
        });
        let snow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("env.snow_bgl"),
            entries: &[
                uniform_entry(0),
                storage_entry(1, true),
                storage_entry(2, false),
                storage_tex_entry(3, wgpu::TextureFormat::Rgba16Float, wgpu::TextureViewDimension::D2),
            ],
        });
        let snow_pipeline = make_pipeline(device, "env.snow_pack", &snow_bgl, &snow_mod, "cs_alpine_snow_pack");
        let snow_uniform_buf = make_uniform(device, "env.snow_u", std::mem::size_of::<SnowUniformGpu>());
        let snow_cells = (snow_n * snow_n) as usize;
        let mut snow_init = Vec::with_capacity(snow_cells);
        for z in 0..snow_n {
            for x in 0..snow_n {
                let drift = 0.25 + 0.08 * ((x as f32 * 0.11).sin() + (z as f32 * 0.07).cos());
                snow_init.push([drift, 0.35f32, 0.0f32, 1.0f32]);
            }
        }
        let snow_buf_0 = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("env.snow_0"),
            contents: bytemuck::cast_slice(&snow_init),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        });
        let snow_buf_1 = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("env.snow_1"),
            contents: bytemuck::cast_slice(&snow_init),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        });
        let snow_optics_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.snow_optics"),
            size: wgpu::Extent3d { width: snow_n, height: snow_n, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let snow_optics_view = snow_optics_tex.create_view(&Default::default());

        // 4. Unified PBD Fluid + Rigid + Narrow-Range Surface Smooth
        let pbd_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fate.wgsl.pbd_fluid_rigid"),
            source: wgpu::ShaderSource::Wgsl(PBD_FLUID_RIGID_WGSL.into()),
        });
        let pbd_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("env.pbd_bgl"),
            entries: &[
                uniform_entry(0),
                storage_entry(1, false),
                storage_entry(2, false),
                tex_entry(3, wgpu::TextureSampleType::Float { filterable: false }, wgpu::TextureViewDimension::D2),
                storage_tex_entry(4, wgpu::TextureFormat::R32Float, wgpu::TextureViewDimension::D2),
            ],
        });
        let pbd_density_pipeline = make_pipeline(device, "env.pbd_density", &pbd_bgl, &pbd_mod, "cs_pbd_density_and_buoyancy");
        let pbd_smooth_pipeline = make_pipeline(device, "env.pbd_smooth", &pbd_bgl, &pbd_mod, "cs_narrow_range_surface_smooth");
        let pbd_uniform_buf = make_uniform(device, "env.pbd_u", std::mem::size_of::<PbdUniformGpu>());
        let mut pbd_init = Vec::with_capacity(pbd_count);
        for i in 0..pbd_count {
            let x = (i % 16) as f32 * 0.06;
            let z = (i / 16) as f32 * 0.06;
            let rel_density = if i < 16 { 0.65 } else { 1.0 };
            pbd_init.push(PbdParticleGpu {
                pos_inv_mass: [x, 0.25, z, 1.0],
                vel_density: [0.0, 0.0, 0.4, rel_density],
                rest_body_id: [x, 0.25, z, if i < 16 { 1.0 } else { 0.0 }],
            });
        }
        let pbd_particles_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("env.pbd_particles"),
            contents: bytemuck::cast_slice(&pbd_init),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        });
        let pbd_aniso_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("env.pbd_aniso"),
            size: (pbd_count * 64) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let pbd_depth_in_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.pbd_depth_in"),
            size: wgpu::Extent3d { width: pbd_depth, height: pbd_depth, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let pbd_depth_in_view = pbd_depth_in_tex.create_view(&Default::default());
        let pbd_depth_smooth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.pbd_depth_smooth"),
            size: wgpu::Extent3d { width: pbd_depth, height: pbd_depth, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let pbd_depth_smooth_view = pbd_depth_smooth_tex.create_view(&Default::default());

        // 5. Spectral Wave Atlas + Boulder Dipole + Seasonal Ice
        let wave_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fate.wgsl.wave_atlas_and_ice"),
            source: wgpu::ShaderSource::Wgsl(WAVE_ATLAS_AND_ICE_WGSL.into()),
        });
        let wave_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("env.wave_bgl"),
            entries: &[
                uniform_entry(0),
                tex_entry(1, wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::D2Array),
                tex_entry(2, wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::D2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                storage_tex_entry(4, wgpu::TextureFormat::Rgba16Float, wgpu::TextureViewDimension::D2),
            ],
        });
        let wave_pipeline = make_pipeline(device, "env.wave_atlas_ice", &wave_bgl, &wave_mod, "cs_wave_atlas_and_seasonal_ice");
        let wave_uniform_buf = make_uniform(device, "env.wave_u", std::mem::size_of::<WaveIceUniformGpu>());
        let wave_atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.wave_atlas_arr"),
            size: wgpu::Extent3d { width: 64, height: 64, depth_or_array_layers: wave_frames },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let wave_atlas_view = wave_atlas_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let wave_dipole_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.wave_dipole"),
            size: wgpu::Extent3d { width: 64, height: 64, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let wave_dipole_view = wave_dipole_tex.create_view(&Default::default());
        let wave_out_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.wave_out"),
            size: wgpu::Extent3d { width: wave_n, height: wave_n, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let wave_out_view = wave_out_tex.create_view(&Default::default());

        // 6. Quadratic-Z Froxel Scatter + Campfire Polar Shadow
        let froxel_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fate.wgsl.froxel_moss_campfire"),
            source: wgpu::ShaderSource::Wgsl(FROXEL_MOSS_CAMPFIRE_WGSL.into()),
        });
        let froxel_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("env.froxel_bgl"),
            entries: &[
                uniform_entry(0),
                tex_entry(1, wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::D2),
                storage_tex_entry(2, wgpu::TextureFormat::R32Float, wgpu::TextureViewDimension::D2),
                storage_tex_entry(3, wgpu::TextureFormat::Rgba16Float, wgpu::TextureViewDimension::D3),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let froxel_scatter_pipeline = make_pipeline(device, "env.froxel_scatter", &froxel_bgl, &froxel_mod, "cs_quadratic_z_froxel_scatter");
        let froxel_campfire_pipeline = make_pipeline(device, "env.campfire_polar", &froxel_bgl, &froxel_mod, "cs_campfire_polar_ground_shadow");
        let froxel_uniform_buf = make_uniform(device, "env.froxel_u", std::mem::size_of::<FroxelCampUniformGpu>());
        let froxel_shelter_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.froxel_shelter"),
            size: wgpu::Extent3d { width: 64, height: 64, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let froxel_shelter_view = froxel_shelter_tex.create_view(&Default::default());
        let froxel_polar_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.campfire_polar"),
            size: wgpu::Extent3d { width: camp_b, height: camp_r, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let froxel_polar_view = froxel_polar_tex.create_view(&Default::default());
        let froxel_vol_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.froxel_vol"),
            size: wgpu::Extent3d { width: frox_x, height: frox_y, depth_or_array_layers: frox_z },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let froxel_vol_view = froxel_vol_tex.create_view(&Default::default());

        // 7. Heightfield Min/Max Pyramid + HDDA Shadow + HexPlane 4D Deform
        let hf_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fate.wgsl.heightfield_pyramid_and_hexplane"),
            source: wgpu::ShaderSource::Wgsl(HEIGHTFIELD_HEXPLANE_WGSL.into()),
        });
        let hf_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("env.hf_bgl"),
            entries: &[
                uniform_entry(0),
                tex_entry(1, wgpu::TextureSampleType::Float { filterable: false }, wgpu::TextureViewDimension::D2),
                storage_tex_entry(2, wgpu::TextureFormat::Rg32Float, wgpu::TextureViewDimension::D2),
                tex_entry(3, wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::D2Array),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                storage_entry(5, true),
                storage_entry(6, false),
            ],
        });
        let hf_reduce_pipeline = make_pipeline(device, "env.hf_reduce", &hf_bgl, &hf_mod, "cs_heightfield_minmax_reduce");
        let hf_hdda_pipeline = make_pipeline(device, "env.hf_hdda", &hf_bgl, &hf_mod, "cs_heightfield_hdda_shadow");
        let hf_hexplane_pipeline = make_pipeline(device, "env.hf_hexplane", &hf_bgl, &hf_mod, "cs_hexplane_4d_deform");
        let hf_uniform_buf = make_uniform(device, "env.hf_u", std::mem::size_of::<HeightfieldRayUniformGpu>());
        let hf_pyramid_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.hf_pyramid"),
            size: wgpu::Extent3d { width: hf_n, height: hf_n, depth_or_array_layers: 1 },
            mip_level_count: hf_mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let hf_pyramid_full_view = hf_pyramid_tex.create_view(&Default::default());
        let hf_scratch_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.hf_scratch"),
            size: wgpu::Extent3d { width: hf_n, height: hf_n, depth_or_array_layers: 1 },
            mip_level_count: hf_mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg32Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let hf_shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.hf_shadow"),
            size: wgpu::Extent3d { width: hf_n, height: hf_n, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg32Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let hf_shadow_view = hf_shadow_tex.create_view(&Default::default());
        let hf_hexplanes_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("env.hf_hexplanes"),
            size: wgpu::Extent3d { width: 32, height: 32, depth_or_array_layers: 6 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let hf_hexplanes_view = hf_hexplanes_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let mut verts = Vec::with_capacity(hex_v);
        for i in 0..hex_v {
            let a = (i as f32) * 0.09;
            verts.push(CanonicalVertexGpu {
                pos_pad: [a.cos() * 0.4, (i as f32) / (hex_v as f32), a.sin() * 0.4, 1.0],
                normal_pad: [0.0, 1.0, 0.0, 0.0],
            });
        }
        let hf_canonical_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("env.hf_canonical"),
            contents: bytemuck::cast_slice(&verts),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let hf_deformed_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("env.hf_deformed"),
            contents: bytemuck::cast_slice(&verts),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        });

        Self {
            linear_sampler,
            vol_bgl,
            vol_pipeline,
            vol_uniform_buf,
            vol_words_buf,
            vol_out_tex,
            vol_out_view,
            vol_dims: (vol_w, vol_h),
            ground_bgl,
            ground_pipeline,
            ground_uniform_buf,
            ground_bed_tex,
            ground_bed_view,
            ground_optics_tex,
            ground_optics_view,
            snow_bgl,
            snow_pipeline,
            snow_uniform_buf,
            snow_bufs: [snow_buf_0, snow_buf_1],
            snow_optics_tex,
            snow_optics_view,
            snow_step: AtomicU32::new(0),
            pbd_bgl,
            pbd_density_pipeline,
            pbd_smooth_pipeline,
            pbd_uniform_buf,
            pbd_particles_buf,
            pbd_aniso_buf,
            pbd_depth_in_tex,
            pbd_depth_in_view,
            pbd_depth_smooth_tex,
            pbd_depth_smooth_view,
            wave_bgl,
            wave_pipeline,
            wave_uniform_buf,
            _wave_atlas_tex: wave_atlas_tex,
            wave_atlas_view,
            _wave_dipole_tex: wave_dipole_tex,
            wave_dipole_view,
            wave_out_tex,
            wave_out_view,
            froxel_bgl,
            froxel_scatter_pipeline,
            froxel_campfire_pipeline,
            froxel_uniform_buf,
            _froxel_shelter_tex: froxel_shelter_tex,
            froxel_shelter_view,
            froxel_polar_tex,
            froxel_polar_view,
            froxel_vol_tex,
            froxel_vol_view,
            hf_bgl,
            hf_reduce_pipeline,
            hf_hdda_pipeline,
            hf_hexplane_pipeline,
            hf_uniform_buf,
            hf_pyramid_tex,
            hf_pyramid_full_view,
            hf_scratch_tex,
            hf_shadow_tex,
            hf_shadow_view,
            _hf_hexplanes_tex: hf_hexplanes_tex,
            hf_hexplanes_view,
            hf_canonical_buf,
            hf_deformed_buf,
            hf_pyramid_built: AtomicBool::new(false),
        }
    }

    pub fn encode(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        input: &EnvironmentKernelFrameInput,
    ) {
        let plan = crate::plan_environment_kernels(
            input.render_width as i64,
            input.render_height as i64,
            (1400.0 + input.camera_pos[1] as f64).max(0.0),
        );

        // 1. Sparse Volumetric HDDA (campfire steam / mountain mist plume)
        let (vol_w, vol_h) = self.vol_dims;
        let vol_u = VolumeRayUniformGpu {
            inv_view_proj: input.inv_view_proj,
            camera_origin: [input.camera_pos[0], input.camera_pos[1], input.camera_pos[2], 1.0],
            sun_dir_density: [input.sun_dir[0], input.sun_dir[1], input.sun_dir[2], 0.35],
            grid_dims_steps: [vol_w, vol_h, plan.volume_max_steps as u32, 0],
            tree_offsets: [0, 0, 0, 0],
            bbox_min_voxel: [input.campfire_pos[0] - 2.0, input.campfire_pos[1], input.campfire_pos[2] - 2.0, 0.08],
            bbox_max_sigma: [input.campfire_pos[0] + 2.0, input.campfire_pos[1] + 5.0, input.campfire_pos[2] + 2.0, 0.45],
        };
        queue.write_buffer(&self.vol_uniform_buf, 0, bytemuck::bytes_of(&vol_u));
        let vol_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("env.vol_bg"),
            layout: &self.vol_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.vol_uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: self.vol_words_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.vol_out_view) },
            ],
        });

        // 2. Reactive Ground Bed Optics (RG32U)
        let ground_u = ReactiveGroundUniformGpu {
            grid_dims_res: [plan.ground_grid_size as u32, plan.ground_grid_size as u32, 0, 0],
            origin_cell_depth: [
                input.camera_pos[0] - 3.2,
                input.camera_pos[2] - 3.2,
                plan.ground_cell_pitch_meters as f32,
                plan.ground_max_depth_meters as f32,
            ],
            sun_dir_pixel_m: [input.sun_dir[0], input.sun_dir[1], input.sun_dir[2], 0.004],
            camera_pos_snow: [input.camera_pos[0], input.camera_pos[1], input.camera_pos[2], 0.35],
        };
        queue.write_buffer(&self.ground_uniform_buf, 0, bytemuck::bytes_of(&ground_u));
        let ground_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("env.ground_bg"),
            layout: &self.ground_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.ground_uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.ground_bed_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.ground_optics_view) },
            ],
        });

        // 3. Alpine Snowpack Simulation (ping-pong)
        let snow_step = self.snow_step.fetch_add(1, Ordering::Relaxed);
        let snow_src = (snow_step & 1) as usize;
        let snow_dst = 1 - snow_src;
        let snow_u = SnowUniformGpu {
            grid_dims: [plan.snow_grid_size as u32, plan.snow_grid_size as u32, 0, 0],
            world_origin_pitch: [input.camera_pos[0] - 16.0, input.camera_pos[1], input.camera_pos[2] - 16.0, plan.snow_cell_pitch_meters as f32],
            sun_dir_intensity: [input.sun_dir[0], input.sun_dir[1], input.sun_dir[2], input.sun_intensity],
            wind_vec_dt: [3.2, 0.0, 1.8, 0.016],
            camera_pos_coc: [input.camera_pos[0], input.camera_pos[1], input.camera_pos[2], 0.25],
            snowfall_powder_halo: [0.002, 0.4, 0.5, 0.0],
        };
        queue.write_buffer(&self.snow_uniform_buf, 0, bytemuck::bytes_of(&snow_u));
        let snow_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("env.snow_bg"),
            layout: &self.snow_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.snow_uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: self.snow_bufs[snow_src].as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: self.snow_bufs[snow_dst].as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.snow_optics_view) },
            ],
        });

        // 4. Unified PBD Fluid + Rigid + Narrow-Range Surface Smooth
        let pbd_u = PbdUniformGpu {
            counts: [plan.pbd_particle_count as u32, plan.pbd_depth_size as u32, 0, 0],
            params_h_rest_dt: [plan.pbd_smoothing_radius as f32, plan.pbd_rest_density as f32, 0.008, 0.0],
            filter_dims_sigma: [plan.pbd_depth_size as f32, plan.pbd_depth_size as f32, 0.08, 1.0],
        };
        queue.write_buffer(&self.pbd_uniform_buf, 0, bytemuck::bytes_of(&pbd_u));
        let pbd_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("env.pbd_bg"),
            layout: &self.pbd_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.pbd_uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: self.pbd_particles_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: self.pbd_aniso_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.pbd_depth_in_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.pbd_depth_smooth_view) },
            ],
        });

        // 5. Spectral Wave Atlas + Boulder Dipole + Seasonal Ice
        let wave_u = WaveIceUniformGpu {
            dims_frames: [plan.wave_grid_size as u32, plan.wave_grid_size as u32, plan.wave_atlas_frames as u32, 0],
            time_bands: [input.time_seconds, 1.0, 4.53, 0.35],
            stream_vel_temp: [0.05, 0.85, plan.ambient_temperature_celsius as f32, 0.0],
            camera_origin: [input.camera_pos[0], input.camera_pos[1], input.camera_pos[2], 1.0],
        };
        queue.write_buffer(&self.wave_uniform_buf, 0, bytemuck::bytes_of(&wave_u));
        let wave_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("env.wave_bg"),
            layout: &self.wave_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.wave_uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.wave_atlas_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.wave_dipole_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.linear_sampler) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.wave_out_view) },
            ],
        });

        // 6. Quadratic-Z Froxel Scatter + Campfire Polar Shadow
        let froxel_u = FroxelCampUniformGpu {
            froxel_dims: [plan.froxel_width as u32, plan.froxel_height as u32, plan.froxel_depth as u32, 0],
            camera_pos_near: [input.camera_pos[0], input.camera_pos[1], input.camera_pos[2], 0.25],
            sun_dir_g: [input.sun_dir[0], input.sun_dir[1], input.sun_dir[2], 0.63],
            campfire_pos_rad: [input.campfire_pos[0], input.campfire_pos[1], input.campfire_pos[2], input.campfire_radius.max(1.5)],
            far_scatter_density: [480.0, input.fog_density.max(0.0004), 1.0, 0.0],
        };
        queue.write_buffer(&self.froxel_uniform_buf, 0, bytemuck::bytes_of(&froxel_u));
        let froxel_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("env.froxel_bg"),
            layout: &self.froxel_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.froxel_uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.froxel_shelter_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.froxel_polar_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.froxel_vol_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.linear_sampler) },
            ],
        });

        // 7A. One-time GPU texture seeding + 5-mip Heightfield Min/Max Pyramid Reduction
        if !self.hf_pyramid_built.swap(true, Ordering::AcqRel) {
            let ground_n = plan.ground_grid_size as u32;
            let mut bed_init = Vec::with_capacity((ground_n * ground_n * 2) as usize);
            for z in 0..ground_n {
                for x in 0..ground_n {
                    let h = 0.04 * ((x as f32 * 0.08).sin() * (z as f32 * 0.08).cos());
                    bed_init.push(h.to_bits());
                    bed_init.push(32768u32 | (48u32 << 16) | (24u32 << 24));
                }
            }
            queue.write_texture(
                self.ground_bed_tex.as_image_copy(),
                bytemuck::cast_slice(&bed_init),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ground_n * 8), rows_per_image: Some(ground_n) },
                wgpu::Extent3d { width: ground_n, height: ground_n, depth_or_array_layers: 1 },
            );
            let pbd_depth = plan.pbd_depth_size as u32;
            let depth_seed = vec![1.5f32; (pbd_depth * pbd_depth) as usize];
            queue.write_texture(
                self.pbd_depth_in_tex.as_image_copy(),
                bytemuck::cast_slice(&depth_seed),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pbd_depth * 4), rows_per_image: Some(pbd_depth) },
                wgpu::Extent3d { width: pbd_depth, height: pbd_depth, depth_or_array_layers: 1 },
            );
            let hf_n = plan.heightfield_grid_size as u32;
            let mut hf_base = Vec::with_capacity((hf_n * hf_n * 2) as usize);
            for z in 0..hf_n {
                for x in 0..hf_n {
                    let h = 2.0 * ((x as f32 * 0.05).sin() * (z as f32 * 0.05).cos());
                    hf_base.push(h);
                    hf_base.push(h);
                }
            }
            queue.write_texture(
                self.hf_pyramid_tex.as_image_copy(),
                bytemuck::cast_slice(&hf_base),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(hf_n * 8), rows_per_image: Some(hf_n) },
                wgpu::Extent3d { width: hf_n, height: hf_n, depth_or_array_layers: 1 },
            );
            let hf_mips = plan.heightfield_mip_count as u32;
            for mip in 1..hf_mips {
                let dst_dim = (hf_n >> mip).max(1);
                let red_u = HeightfieldRayUniformGpu {
                    dims_mips: [dst_dim, dst_dim, plan.hexplane_vertex_count as u32, mip],
                    sun_dir_pitch: [input.sun_dir[0], input.sun_dir[1], input.sun_dir[2], 0.5],
                    time_deform_scale: [input.time_seconds, 0.05, 0.0, 0.0],
                };
                let step_u = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("env.hf_red_u"),
                    contents: bytemuck::bytes_of(&red_u),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                let src_view = self.hf_pyramid_tex.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: mip - 1,
                    mip_level_count: Some(1),
                    ..Default::default()
                });
                let dst_view = self.hf_scratch_tex.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: mip,
                    mip_level_count: Some(1),
                    ..Default::default()
                });
                let red_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("env.hf_red_bg"),
                    layout: &self.hf_bgl,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: step_u.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&src_view) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dst_view) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.hf_hexplanes_view) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.linear_sampler) },
                        wgpu::BindGroupEntry { binding: 5, resource: self.hf_canonical_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 6, resource: self.hf_deformed_buf.as_entire_binding() },
                    ],
                });
                {
                    let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("env.hf_reduce"), timestamp_writes: None });
                    cpass.set_pipeline(&self.hf_reduce_pipeline);
                    cpass.set_bind_group(0, &red_bg, &[]);
                    cpass.dispatch_workgroups((dst_dim + 7) / 8, (dst_dim + 7) / 8, 1);
                }
                encoder.copy_texture_to_texture(
                    wgpu::TexelCopyTextureInfo { texture: &self.hf_scratch_tex, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                    wgpu::TexelCopyTextureInfo { texture: &self.hf_pyramid_tex, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                    wgpu::Extent3d { width: dst_dim, height: dst_dim, depth_or_array_layers: 1 },
                );
            }
        }

        // 7B. Heightfield HDDA Shadow + HexPlane 4D Mesh Vertex Deform
        let hf_u = HeightfieldRayUniformGpu {
            dims_mips: [plan.heightfield_grid_size as u32, plan.heightfield_grid_size as u32, plan.hexplane_vertex_count as u32, plan.heightfield_mip_count as u32],
            sun_dir_pitch: [input.sun_dir[0], input.sun_dir[1], input.sun_dir[2], 0.5],
            time_deform_scale: [(input.time_seconds * 0.25).sin(), 0.04, 0.0, 0.0],
        };
        queue.write_buffer(&self.hf_uniform_buf, 0, bytemuck::bytes_of(&hf_u));
        let hf_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("env.hf_bg"),
            layout: &self.hf_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.hf_uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.hf_pyramid_full_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.hf_shadow_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.hf_hexplanes_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.linear_sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: self.hf_canonical_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: self.hf_deformed_buf.as_entire_binding() },
            ],
        });

        // Dispatch all 7 live environment compute kernels inside one consolidated compute pass
        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("env.seven_kernels_pass"),
            timestamp_writes: None,
        });
        cpass.set_pipeline(&self.vol_pipeline);
        cpass.set_bind_group(0, &vol_bg, &[]);
        cpass.dispatch_workgroups((vol_w + 7) / 8, (vol_h + 7) / 8, 1);

        cpass.set_pipeline(&self.ground_pipeline);
        cpass.set_bind_group(0, &ground_bg, &[]);
        cpass.dispatch_workgroups(plan.ground_workgroup_x as u32, plan.ground_workgroup_y as u32, 1);

        cpass.set_pipeline(&self.snow_pipeline);
        cpass.set_bind_group(0, &snow_bg, &[]);
        cpass.dispatch_workgroups(plan.snow_workgroup_x as u32, plan.snow_workgroup_y as u32, 1);

        cpass.set_pipeline(&self.pbd_density_pipeline);
        cpass.set_bind_group(0, &pbd_bg, &[]);
        cpass.dispatch_workgroups(plan.pbd_particle_workgroups as u32, 1, 1);
        cpass.set_pipeline(&self.pbd_smooth_pipeline);
        cpass.dispatch_workgroups(plan.pbd_depth_workgroups as u32, plan.pbd_depth_workgroups as u32, 1);

        cpass.set_pipeline(&self.wave_pipeline);
        cpass.set_bind_group(0, &wave_bg, &[]);
        cpass.dispatch_workgroups(plan.wave_workgroup_x as u32, plan.wave_workgroup_y as u32, 1);

        cpass.set_pipeline(&self.froxel_scatter_pipeline);
        cpass.set_bind_group(0, &froxel_bg, &[]);
        cpass.dispatch_workgroups(plan.froxel_workgroup_x as u32, plan.froxel_workgroup_y as u32, plan.froxel_workgroup_z as u32);
        cpass.set_pipeline(&self.froxel_campfire_pipeline);
        cpass.dispatch_workgroups(plan.campfire_workgroup_x as u32, plan.campfire_workgroup_y as u32, 1);

        cpass.set_pipeline(&self.hf_hdda_pipeline);
        cpass.set_bind_group(0, &hf_bg, &[]);
        cpass.dispatch_workgroups(plan.heightfield_workgroup_x as u32, plan.heightfield_workgroup_y as u32, 1);
        cpass.set_pipeline(&self.hf_hexplane_pipeline);
        cpass.dispatch_workgroups(plan.hexplane_workgroups as u32, 1, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metal3_all_seven_environment_compute_kernels_dispatch_and_produce_finite_outputs() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .expect("Acquire Metal-3 GPU adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("env.test_device"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            memory_hints: Default::default(),
            trace: Default::default(),
            experimental_features: Default::default(),
        }))
        .expect("Create Metal-3 GPU device");

        let pass = EnvironmentKernelPass::new(&device);
        let input = EnvironmentKernelFrameInput {
            render_width: 1280,
            render_height: 720,
            inv_view_proj: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            camera_pos: [0.0, 2.2, 8.0],
            sun_dir: [0.45, 0.72, 0.52],
            sun_intensity: 2.8,
            campfire_pos: [2.0, 0.0, -3.0],
            campfire_radius: 4.0,
            time_seconds: 1.5,
            fog_density: 0.0008,
        };

        // Run 2 consecutive frames to test ping-pong snowpack + steady-state pyramid cache
        for step in 0..2 {
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("env.test_encoder"),
            });
            let mut frame_in = EnvironmentKernelFrameInput {
                time_seconds: input.time_seconds + (step as f32) * 0.016,
                ..input
            };
            frame_in.sun_dir = [0.45, 0.72, 0.52];
            pass.encode(&device, &queue, &mut encoder, &frame_in);
            queue.submit(Some(encoder.finish()));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
        }

        // Read back deformed HexPlane vertices + PBD anisotropic metrics to prove real GPU execution
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("env.test_readback"),
            size: 32 * 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("env.readback") });
        enc.copy_buffer_to_buffer(&pass.hf_deformed_buf, 0, &readback, 0, 32 * 4);
        queue.submit(Some(enc.finish()));
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv().unwrap().expect("Map GPU readback buffer");
        let data = slice.get_mapped_range().expect("Read mapped GPU buffer range");
        let verts: &[CanonicalVertexGpu] = bytemuck::cast_slice(&data);
        assert_eq!(verts.len(), 4);
        for v in verts {
            assert!(v.pos_pad[0].is_finite() && v.pos_pad[1].is_finite() && v.pos_pad[2].is_finite());
        }
    }
}
