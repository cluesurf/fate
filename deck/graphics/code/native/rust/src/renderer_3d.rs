use glam::Vec3;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use crate::assets::{InstanceRaw, Vertex};
use crate::ibl::{IblResources, PREFILTER_MIP_COUNT};
use crate::render_graph::{
    CompositeUniform, FrameUniform, RenderGraphTargets, ShadowCascadeUniform, MSAA_SAMPLE_COUNT,
};
use crate::world::{WorldScene, WATER_SIM_H, WATER_SIM_W};
use crate::InteractiveCamera;

const SKY_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/sky.wgsl"));
const SCENE_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/scene.wgsl"));
const COMPOSITE_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/composite.wgsl"));
const IMPOSTOR_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/impostor.wgsl"));
const IMPOSTOR_BAKE_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/impostor_bake.wgsl"));
const ATLAS_MIPGEN_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/atlas_mipgen.wgsl"));
const WATER_SIM_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/water_sim.wgsl"));
const WIND_SIM_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/wind_sim.wgsl"));
const FOREST_GENERATE_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/forest_generate.wgsl"));
const FOREST_CULL_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/forest_cull.wgsl"));
const CLOUD_ATLAS_BAKE_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/cloud_atlas_bake.wgsl"));
const FOREST_SHADOW_GRID_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/forest_shadow_grid.wgsl"));
const FOREST_FAR_POINTS_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/forest_far_points.wgsl"));
const LIGHT_POINTS_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/light_points.wgsl"));
const CLOUD_TEMPORAL_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/cloud_temporal.wgsl"));
const TAA_RESOLVE_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/taa_resolve.wgsl"));
const CONTACT_SHADOWS_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/contact_shadows.wgsl"));
const PROBE_GI_FIELD_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/probe_gi_field.wgsl"));
const RAY_SHADOWS_ADAPTIVE_RT_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/ray_shadows_adaptive_rt.wgsl"));
const MESHLET_CULL_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/meshlet_cull.wgsl"));

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct FarTileInfoGpu {
    base_index: u32,
    tree_count: u32,
    origin_x: f32,
    origin_z: f32,
    y_base: f32,
    y_scale: f32,
    far_min_dist: f32,
    max_radius: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct FarPointsUniformGpu {
    view_proj: [[f32; 4]; 4],
    cam_pos_focal: [f32; 4],
    viewport_params: [f32; 4],
    sun_dir_intensity: [f32; 4],
    sun_color_day: [f32; 4],
    fog_color_density: [f32; 4],
    tile_grid: [f32; 4],
    counts: [u32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct LightPointsUniformGpu {
    inv_view_proj: [[f32; 4]; 4],
    cam_pos_time: [f32; 4],
    sun_dir_day: [f32; 4],
    viewport_dims: [u32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct CloudTemporalUniformGpu {
    inv_view_proj: [[f32; 4]; 4],
    prev_view_proj: [[f32; 4]; 4],
    cam_pos_time: [f32; 4],
    sun_dir_intensity: [f32; 4],
    sun_color_day: [f32; 4],
    fog_color_density: [f32; 4],
    dims_frame: [u32; 4],
    temporal_params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct TaaUniformGpu {
    inv_cur_vp: [[f32; 4]; 4],
    prev_vp: [[f32; 4]; 4],
    jitter_and_dims: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ContactShadowUniformGpu {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    sun_dir_enabled: [f32; 4],
    campfire_pos_rad: [f32; 4],
    cam_pos_thickness: [f32; 4],
    dims_params: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<ContactShadowUniformGpu>() == 192);

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ProbeGiUniformGpu {
    inv_view_proj: [[f32; 4]; 4],
    cam_pos_time: [f32; 4],
    sun_dir_day: [f32; 4],
    sun_color_sky: [f32; 4],
    campfire_pos_rad: [f32; 4],
    campfire_color_int: [f32; 4],
    cascade_spacings: [f32; 4],
    dims_flags: [u32; 4],
}
const _: () = assert!(std::mem::size_of::<ProbeGiUniformGpu>() == 176);

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct RtShadowUniformGpu {
    inv_view_proj: [[f32; 4]; 4],
    cam_pos_pixel: [f32; 4],
    sun_dir_reach: [f32; 4],
    dims_flags: [u32; 4],
}
const _: () = assert!(std::mem::size_of::<RtShadowUniformGpu>() == 112);

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct CloudBakeUniform {
    dims: [u32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ForestShadowUniform {
    grid_origin_span: [f32; 4],
    sun_dir_enabled: [f32; 4],
    counts: [u32; 4],
    canopy_params: [f32; 4],
}

const CLOUD_BILLOW_DIM: u32 = 128;
const CLOUD_DETAIL_DIM: u32 = 64;
const CLOUD_MAP_DIM: u32 = 512;
const FOREST_SHADOW_GRID_DIM: u32 = 512;
const FOREST_SHADOW_SPAN_M: f32 = 4096.0;

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct WaterSimUniform {
    grid_w: u32,
    grid_h: u32,
    step_index: u32,
    pad0: u32,
    dt: f32,
    time_sec: f32,
    dx: f32,
    dz: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct WindSimUniform {
    grid_w: u32,
    grid_h: u32,
    pad0: u32,
    pad1: u32,
    time_sec: f32,
    world_span: f32,
    base_dir_x: f32,
    base_dir_z: f32,
}

const WIND_SIM_SIZE: u32 = 128;

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ImpostorUniform { atlas_params: [f32; 4], foliage_tint: [f32; 4] }

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct MipGenUniform { dst_width: u32, dst_height: u32, is_normal: u32, alpha_boost: f32 }

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct BakeUniform {
    view_proj: [[f32; 4]; 4],
    bounds_min: [f32; 4],
    bounds_max: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ForestGenerateUniform {
    massif_center_span: [f32; 4],
    massif_elev_dem: [f32; 4],
    terrain_params: [f32; 4],
    clearing_params: [f32; 4],
    species_radii: [f32; 4],
    species_heights: [f32; 4],
    counts: [u32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ForestCullUniform {
    cam_pos_focal: [f32; 4],
    frustum_0: [f32; 4],
    frustum_1: [f32; 4],
    frustum_2: [f32; 4],
    frustum_3: [f32; 4],
    frustum_4: [f32; 4],
    frustum_5: [f32; 4],
    dist_and_pixels: [f32; 4],
    species_native_heights: [f32; 4],
    species_native_min_y: [f32; 4],
    massif_center_span: [f32; 4],
    massif_elev_dem: [f32; 4],
    counts: [u32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ForestTreeGpu {
    pos_radius: [f32; 4],
    height_meta: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct DrawIndirectArgs {
    vertex_count: u32,
    instance_count: u32,
    first_vertex: u32,
    first_instance: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct DrawIndexedIndirectArgs {
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct MeshletCullUniforms {
    cam_origin_focal: [f32; 4],
    cam_forward_near: [f32; 4],
    frustum_planes: [[f32; 4]; 6],
    lod_pixel_bounds: [f32; 4],
    counts_and_flags: [u32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuInstanceTransform {
    row0: [f32; 4],
    row1: [f32; 4],
    row2: [f32; 4],
    scale_and_lod: [f32; 4],
}

const IMPOSTOR_GRID: u32 = 12;
const IMPOSTOR_CELL_SIZE: u32 = 256;
const IMPOSTOR_ATLAS_SIZE: u32 = IMPOSTOR_GRID * IMPOSTOR_CELL_SIZE;
const IMPOSTOR_MIP_LEVELS: u32 = 6;
const IMPOSTOR_SPECIES_COUNT: usize = 4;
const FOREST_DISTANCE_BANDS: usize = 2;
const FOREST_BUCKET_COUNT: usize = IMPOSTOR_SPECIES_COUNT * FOREST_DISTANCE_BANDS;
const BAKE_UNIFORM_STRIDE: usize = 256;
const FOREST_GRID_N: u32 = 1024;
const FOREST_TOTAL_TREES: u32 = FOREST_GRID_N * FOREST_GRID_N;
const FOREST_MAX_VISIBLE_PER_BUCKET: u32 = 131_072;
const FOREST_MAX_NEAR_3D_PER_SPECIES: u32 = 768;
const FOREST_MAX_PRIMS_PER_SPECIES: usize = 8;
const MESHLET_CULL_MAX: u32 = 4096;

fn forest_species_asset_indices(n_assets: usize) -> [usize; IMPOSTOR_SPECIES_COUNT] {
    let list = crate::forest_species_asset_indices(n_assets as i64).to_cloned_vec();
    std::array::from_fn(|i| list.get(i).copied().unwrap_or(0).max(0) as usize)
}

fn impostor_species_index(material_name: &str, asset_index: usize) -> usize {
    (crate::impostor_species_index(material_name.to_string(), asset_index as i64).max(0) as usize) % IMPOSTOR_SPECIES_COUNT
}

trait FateF64List { fn to_f64_vec(&self) -> Vec<f64>; }
impl FateF64List for Vec<f64> { fn to_f64_vec(&self) -> Vec<f64> { self.clone() } }
impl FateF64List for std::rc::Rc<std::cell::RefCell<Vec<f64>>> { fn to_f64_vec(&self) -> Vec<f64> { self.borrow().clone() } }

trait FateListClone<T: Clone> { fn to_cloned_vec(&self) -> Vec<T>; }
impl<T: Clone> FateListClone<T> for Vec<T> { fn to_cloned_vec(&self) -> Vec<T> { self.clone() } }
impl<T: Clone> FateListClone<T> for std::rc::Rc<std::cell::RefCell<Vec<T>>> { fn to_cloned_vec(&self) -> Vec<T> { self.borrow().clone() } }

pub struct Renderer3d {
    pub material_bgl: wgpu::BindGroupLayout,
    frame_buffer: wgpu::Buffer,
    cascade_buffers: [wgpu::Buffer; 2],
    cascade_bind_groups: [wgpu::BindGroup; 2],
    composite_buffer: wgpu::Buffer,
    frame_bgl: wgpu::BindGroupLayout,
    shadow_frame_bg: wgpu::BindGroup,
    sky_bgl: wgpu::BindGroupLayout,
    composite_bgl: wgpu::BindGroupLayout,
    env_sampler: wgpu::Sampler,
    clamp_sampler: wgpu::Sampler,
    shadow_sampler: wgpu::Sampler,
    shadow_opaque_pipeline: wgpu::RenderPipeline,
    shadow_alpha_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    scene_opaque_pipeline: wgpu::RenderPipeline,
    scene_foliage_pipeline: wgpu::RenderPipeline,
    scene_water_pipeline: wgpu::RenderPipeline,
    scene_emissive_pipeline: wgpu::RenderPipeline,
    impostor_frame_bg: wgpu::BindGroup,
    impostor_species_bgs: [wgpu::BindGroup; IMPOSTOR_SPECIES_COUNT],
    impostor_pipeline: wgpu::RenderPipeline,
    forest_impostor_pipeline: wgpu::RenderPipeline,
    impostor_bake_bgl: wgpu::BindGroupLayout,
    impostor_bake_pipeline: wgpu::RenderPipeline,
    atlas_mipgen_bgl: wgpu::BindGroupLayout,
    atlas_mipgen_pipeline: wgpu::ComputePipeline,
    impostor_atlases: ([(wgpu::Texture, wgpu::Texture, wgpu::Buffer); IMPOSTOR_SPECIES_COUNT], AtomicBool),
    forest_gen_bgl: wgpu::BindGroupLayout,
    forest_gen_pipeline: wgpu::ComputePipeline,
    forest_gen_uniform_buf: wgpu::Buffer,
    forest_cull_bgl: wgpu::BindGroupLayout,
    forest_cull_pipeline: wgpu::ComputePipeline,
    forest_finalize_pipeline: wgpu::ComputePipeline,
    forest_cull_uniform_buf: wgpu::Buffer,
    forest_all_buf: wgpu::Buffer,
    forest_visible_buf: wgpu::Buffer,
    forest_indirect_buf: wgpu::Buffer,
    forest_near3d_buf: wgpu::Buffer,
    forest_near3d_indirect_buf: wgpu::Buffer,
    forest_species_metrics: Mutex<([f32; 4], [f32; 4])>,
    meshlet_cull_bgl: wgpu::BindGroupLayout,
    meshlet_cull_pipeline: wgpu::ComputePipeline,
    meshlet_cull_uniform_buf: wgpu::Buffer,
    meshlet_cull_instance_buf: wgpu::Buffer,
    meshlet_cull_visible_buf: wgpu::Buffer,
    meshlet_cull_indirect_buf: wgpu::Buffer,
    water_sim_bgl: wgpu::BindGroupLayout,
    water_sim_pipeline: wgpu::ComputePipeline,
    water_sim_uniform_buf: wgpu::Buffer,
    _water_sim_textures: [wgpu::Texture; 2],
    water_sim_views: [wgpu::TextureView; 2],
    water_sim_step: AtomicU32,
    wind_sim_bgl: wgpu::BindGroupLayout,
    wind_sim_pipeline: wgpu::ComputePipeline,
    wind_sim_uniform_buf: wgpu::Buffer,
    _wind_field_texture: wgpu::Texture,
    wind_field_view: wgpu::TextureView,
    cloud_bake_bgl: wgpu::BindGroupLayout,
    cloud_bake_billow_pipeline: wgpu::ComputePipeline,
    cloud_bake_detail_pipeline: wgpu::ComputePipeline,
    cloud_bake_weather_pipeline: wgpu::ComputePipeline,
    cloud_bake_cirrus_pipeline: wgpu::ComputePipeline,
    _cloud_billow3d_tex: wgpu::Texture,
    cloud_billow3d_view: wgpu::TextureView,
    _cloud_detail3d_tex: wgpu::Texture,
    cloud_detail3d_view: wgpu::TextureView,
    _cloud_weather2d_tex: wgpu::Texture,
    cloud_weather2d_view: wgpu::TextureView,
    _cloud_cirrus2d_tex: wgpu::Texture,
    cloud_cirrus2d_view: wgpu::TextureView,
    cloud_atlas_baked: AtomicBool,
    forest_shadow_bgl: wgpu::BindGroupLayout,
    forest_shadow_clear_pipeline: wgpu::ComputePipeline,
    forest_shadow_splat_pipeline: wgpu::ComputePipeline,
    forest_shadow_march_pipeline: wgpu::ComputePipeline,
    forest_shadow_uniform_buf: wgpu::Buffer,
    forest_canopy_cells_buf: wgpu::Buffer,
    _forest_shadow_tex: wgpu::Texture,
    forest_shadow_view: wgpu::TextureView,
    forest_shadow_sun: Mutex<Option<[f32; 3]>>,
    far_points_bgl: wgpu::BindGroupLayout,
    far_points_pack_pipeline: wgpu::ComputePipeline,
    far_points_splat_depth_pipeline: wgpu::ComputePipeline,
    far_points_splat_id_pipeline: wgpu::ComputePipeline,
    far_points_resolve_pipeline: wgpu::ComputePipeline,
    far_points_uniform_buf: wgpu::Buffer,
    far_points_records_buf: wgpu::Buffer,
    far_points_tiles_buf: wgpu::Buffer,
    far_points_packed: AtomicBool,
    light_points_bgl: wgpu::BindGroupLayout,
    light_points_place_pipeline: wgpu::ComputePipeline,
    light_points_smooth_pipeline: wgpu::ComputePipeline,
    light_points_resolve_pipeline: wgpu::ComputePipeline,
    light_points_uniform_buf: wgpu::Buffer,
    cloud_temporal_bgl: wgpu::BindGroupLayout,
    cloud_march_quarter_pipeline: wgpu::ComputePipeline,
    cloud_temporal_resolve_pipeline: wgpu::ComputePipeline,
    cloud_temporal_uniform_buf: wgpu::Buffer,
    taa_bgl: wgpu::BindGroupLayout,
    taa_resolve_pipeline: wgpu::ComputePipeline,
    taa_uniform_buf: wgpu::Buffer,
    contact_shadow_bgl: wgpu::BindGroupLayout,
    contact_shadow_pipeline: wgpu::ComputePipeline,
    contact_shadow_uniform_buf: wgpu::Buffer,
    probe_gi_bgl: wgpu::BindGroupLayout,
    probe_gi_update_pipeline: wgpu::ComputePipeline,
    probe_gi_eval_pipeline: wgpu::ComputePipeline,
    probe_gi_uniform_buf: wgpu::Buffer,
    rt_shadow_bgl: Option<wgpu::BindGroupLayout>,
    rt_shadow_trace_pipeline: Option<wgpu::ComputePipeline>,
    rt_shadow_filter_pipeline: Option<wgpu::ComputePipeline>,
    rt_shadow_uniform_buf: wgpu::Buffer,
    temporal_state: Mutex<Option<([f32; 3], [f32; 3], Vec<f64>, u64)>>,
    composite_pipeline: wgpu::RenderPipeline,
    environment_kernels: crate::environment_kernels::EnvironmentKernelPass,
    static_cascade_sun: Mutex<Option<[f32; 3]>>,
    cached_c0: Mutex<Option<([i32; 2], [f32; 3], (u32, u32), [[f32; 4]; 4])>>,
}

#[allow(clippy::too_many_arguments)]
fn bake_species_atlases_and_forest(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    bake_bgl: &wgpu::BindGroupLayout,
    bake_pipeline: &wgpu::RenderPipeline,
    mipgen_bgl: &wgpu::BindGroupLayout,
    mipgen_pipeline: &wgpu::ComputePipeline,
    atlases: &[(wgpu::Texture, wgpu::Texture, wgpu::Buffer); IMPOSTOR_SPECIES_COUNT],
    forest_gen_bgl: &wgpu::BindGroupLayout,
    forest_gen_pipeline: &wgpu::ComputePipeline,
    forest_gen_uniform_buf: &wgpu::Buffer,
    forest_all_buf: &wgpu::Buffer,
    species_metrics: &Mutex<([f32; 4], [f32; 4])>,
    scene: &WorldScene,
) {
    let n_assets = scene.assets.len();
    if n_assets == 0 { return; }
    let species_asset_indices = forest_species_asset_indices(n_assets);

    let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("r3d.imp_bake_depth"),
        size: wgpu::Extent3d { width: IMPOSTOR_ATLAS_SIZE, height: IMPOSTOR_ATLAS_SIZE, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
    });
    let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let cells = (IMPOSTOR_GRID * IMPOSTOR_GRID) as usize;
    let uniform_bytes_len = cells * BAKE_UNIFORM_STRIDE;
    let mut native_heights = [16.0f32; 4];
    let mut native_min_ys = [0.0f32; 4];

    for (sp, (albedo_tex, normal_tex, imp_uniform_buf)) in atlases.iter().enumerate() {
        let asset = &scene.assets[species_asset_indices[sp]];
        let (prim_start, prim_end) = asset.mesh_primitive_ranges.first().copied().unwrap_or((0, asset.primitives.len()));
        let mut min_b = Vec3::splat(f32::INFINITY);
        let mut max_b = Vec3::splat(f32::NEG_INFINITY);
        for prim in &asset.primitives[prim_start..prim_end] {
            min_b = min_b.min(prim.min_bounds);
            max_b = max_b.max(prim.max_bounds);
        }
        if !min_b.is_finite() || !max_b.is_finite() {
            min_b = Vec3::new(-2.0, 0.0, -2.0);
            max_b = Vec3::new(2.0, 10.0, 2.0);
        }
        let bake_plan = crate::build_impostor_bake_cell_matrices(
            min_b.x as f64, min_b.y as f64, min_b.z as f64,
            max_b.x as f64, max_b.y as f64, max_b.z as f64,
            IMPOSTOR_GRID as i64,
        );
        native_heights[sp] = bake_plan.native_height as f32;
        native_min_ys[sp] = bake_plan.native_minimum_y as f32;

        let bake_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.imp_bake_uniforms"),
            size: uniform_bytes_len as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cell_mats = bake_plan.cell_matrices.to_f64_vec();
        let mut staged = vec![0u8; uniform_bytes_len];
        for cell_idx in 0..cells {
            let m_off = cell_idx * 16;
            let u = BakeUniform {
                view_proj: cols_f64_to_mat4_arr(&cell_mats[m_off..m_off + 16]),
                bounds_min: [bake_plan.bounds_minimum_x as f32, bake_plan.bounds_minimum_y as f32, bake_plan.bounds_minimum_z as f32, 0.0],
                bounds_max: [bake_plan.bounds_maximum_x as f32, bake_plan.bounds_maximum_y as f32, bake_plan.bounds_maximum_z as f32, 0.0],
            };
            let off = cell_idx * BAKE_UNIFORM_STRIDE;
            staged[off..off + std::mem::size_of::<BakeUniform>()].copy_from_slice(bytemuck::bytes_of(&u));
        }
        queue.write_buffer(&bake_uniform_buf, 0, &staged);

        let bake_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("r3d.imp_bake_bg"),
            layout: bake_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &bake_uniform_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<BakeUniform>() as u64),
                }),
            }],
        });

        let mip0_desc = wgpu::TextureViewDescriptor { base_mip_level: 0, mip_level_count: Some(1), ..Default::default() };
        let albedo_view = albedo_tex.create_view(&mip0_desc);
        let normal_view = normal_tex.create_view(&mip0_desc);

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("r3d.bake_octahedral_species"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &albedo_view, depth_slice: None, resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &normal_view, depth_slice: None, resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.5, g: 0.5, b: 1.0, a: 0.0 }), store: wgpu::StoreOp::Store },
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(bake_pipeline);
            for iy in 0..IMPOSTOR_GRID {
                for ix in 0..IMPOSTOR_GRID {
                    let cell_idx = (iy * IMPOSTOR_GRID + ix) as u32;
                    let vx = (ix * IMPOSTOR_CELL_SIZE) as f32;
                    let vy = (iy * IMPOSTOR_CELL_SIZE) as f32;
                    let sz = IMPOSTOR_CELL_SIZE as f32;
                    pass.set_viewport(vx, vy, sz, sz, 0.0, 1.0);
                    pass.set_scissor_rect(ix * IMPOSTOR_CELL_SIZE, iy * IMPOSTOR_CELL_SIZE, IMPOSTOR_CELL_SIZE, IMPOSTOR_CELL_SIZE);
                    pass.set_bind_group(0, &bake_bg, &[cell_idx * (BAKE_UNIFORM_STRIDE as u32)]);
                    for prim in &asset.primitives[prim_start..prim_end] {
                        let mat = &asset.materials[prim.material_index];
                        pass.set_bind_group(1, &mat.bind_group, &[]);
                        pass.set_vertex_buffer(0, prim.vertex_buffer.slice(..));
                        pass.set_index_buffer(prim.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..prim.index_count, 0, 0..1);
                    }
                }
            }
        }

        // Generate 5 tile-safe Castano alpha-preserved mip levels (1024 -> 64) for both albedo & normal atlases
        for (tex, is_normal, alpha_boost) in [(albedo_tex, 0u32, 1.09f32), (normal_tex, 1u32, 1.0f32)] {
            for mip in 1..IMPOSTOR_MIP_LEVELS {
                let dst_dim = (IMPOSTOR_ATLAS_SIZE >> mip).max(1);
                let src_view = tex.create_view(&wgpu::TextureViewDescriptor { base_mip_level: mip - 1, mip_level_count: Some(1), ..Default::default() });
                let dst_view = tex.create_view(&wgpu::TextureViewDescriptor { base_mip_level: mip, mip_level_count: Some(1), ..Default::default() });
                let u_buf = make_uniform_buf(device, "r3d.mipgen_u", std::mem::size_of::<MipGenUniform>() as u64);
                queue.write_buffer(&u_buf, 0, bytemuck::bytes_of(&MipGenUniform { dst_width: dst_dim, dst_height: dst_dim, is_normal, alpha_boost }));
                let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("r3d.mipgen_bg"),
                    layout: mipgen_bgl,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: u_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&src_view) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dst_view) },
                    ],
                });
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.atlas_mipgen"), timestamp_writes: None });
                cpass.set_pipeline(mipgen_pipeline);
                cpass.set_bind_group(0, &bg, &[]);
                cpass.dispatch_workgroups((dst_dim + 7) / 8, (dst_dim + 7) / 8, 1);
            }
        }

        queue.write_buffer(imp_uniform_buf, 0, bytemuck::bytes_of(&ImpostorUniform {
            atlas_params: [IMPOSTOR_GRID as f32, 1.0 / (IMPOSTOR_GRID as f32), 0.34, 1.06],
            foliage_tint: [1.0, 1.0, 1.0, 0.34],
        }));
    }
    *species_metrics.lock().unwrap() = (native_heights, native_min_ys);

    // Dispatch one-time GPU 1,048,576-tree forest generator directly onto DEM + 9 km valley skirt
    let mp = scene.massif_params;
    let tp = scene.terrain_params;
    let (dw, dh) = scene.massif_dem_dims;
    let gen_u = ForestGenerateUniform {
        massif_center_span: [mp[0], mp[1], mp[2], mp[3]],
        massif_elev_dem: [mp[4], mp[5], dw as f32, dh as f32],
        terrain_params: tp,
        clearing_params: [4.0, -4.0, 56.0, 0.0],
        species_radii: [3.6, 3.4, 3.8, 4.6],
        species_heights: [23.5, 22.0, 14.5, 12.5],
        counts: [FOREST_TOTAL_TREES, FOREST_GRID_N, 0, 0],
    };
    queue.write_buffer(forest_gen_uniform_buf, 0, bytemuck::bytes_of(&gen_u));
    let gen_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("r3d.forest_gen_bg"),
        layout: forest_gen_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: forest_gen_uniform_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&scene.massif_dem_view) },
            wgpu::BindGroupEntry { binding: 2, resource: forest_all_buf.as_entire_binding() },
        ],
    });
    let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.forest_generate"), timestamp_writes: None });
    cpass.set_pipeline(forest_gen_pipeline);
    cpass.set_bind_group(0, &gen_bg, &[]);
    cpass.dispatch_workgroups((FOREST_TOTAL_TREES + 63) / 64, 1, 1);
}

fn bgl_storage(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

fn cols_f64_to_mat4_arr(cols: &[f64]) -> [[f32; 4]; 4] {
    let g = |i: usize| cols.get(i).copied().unwrap_or(0.0) as f32;
    [[g(0), g(1), g(2), g(3)], [g(4), g(5), g(6), g(7)], [g(8), g(9), g(10), g(11)], [g(12), g(13), g(14), g(15)]]
}

fn bgl_uniform(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

fn bgl_tex_2d(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn bgl_sampler(binding: u32, ty: wgpu::SamplerBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(ty), count: None }
}

fn make_uniform_buf(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn make_shadow_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    label: &str,
    fragment_entry: Option<&str>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vsShadow"),
            compilation_options: Default::default(),
            buffers: &[Some(Vertex::layout()), Some(InstanceRaw::layout())],
        },
        fragment: fragment_entry.map(|ep| wgpu::FragmentState {
            module: shader,
            entry_point: Some(ep),
            compilation_options: Default::default(),
            targets: &[],
        }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: wgpu::DepthBiasState { constant: 2, slope_scale: 1.8, clamp: 0.0 },
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

#[allow(clippy::too_many_arguments)]
fn make_scene_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    label: &str,
    blend: Option<wgpu::BlendState>,
    cull_mode: Option<wgpu::Face>,
    depth_write: bool,
    depth_compare: wgpu::CompareFunction,
    alpha_to_coverage_enabled: bool,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vsMain"),
            compilation_options: Default::default(),
            buffers: &[Some(Vertex::layout()), Some(InstanceRaw::layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fsMain"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(depth_write),
            depth_compare: Some(depth_compare),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState { count: MSAA_SAMPLE_COUNT, mask: !0, alpha_to_coverage_enabled },
        multiview_mask: None,
        cache: None,
    })
}

impl Renderer3d {
    pub fn new(device: &wgpu::Device, surface_format: wgpu::TextureFormat) -> Self {
        let frame_buffer = make_uniform_buf(device, "r3d.frame_uniform", std::mem::size_of::<FrameUniform>() as u64);
        let composite_buffer = make_uniform_buf(device, "r3d.composite_uniform", std::mem::size_of::<CompositeUniform>() as u64);

        let env_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("r3d.env_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let clamp_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("r3d.clamp_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("r3d.shadow_cmp_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        // Group 0 for scene: frame uniform + IBL + shadow map + samplers
        let frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.frame_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                bgl_tex_2d(1),
                bgl_tex_2d(2),
                bgl_tex_2d(3),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                bgl_sampler(5, wgpu::SamplerBindingType::Filtering),
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                bgl_sampler(7, wgpu::SamplerBindingType::Comparison),
                bgl_tex_2d(8),
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 12,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        // Group 1: Material textures + factors
        let material_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.material_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                bgl_tex_2d(1),
                bgl_tex_2d(2),
                bgl_tex_2d(3),
                bgl_tex_2d(4),
                bgl_sampler(5, wgpu::SamplerBindingType::Filtering),
            ],
        });

        // Group 2: Shadow cascade matrix
        let cascade_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.cascade_bgl"),
            entries: &[bgl_uniform(0, wgpu::ShaderStages::VERTEX)],
        });
        let cascade_size = std::mem::size_of::<ShadowCascadeUniform>() as u64;
        let cascade_buf_0 = make_uniform_buf(device, "r3d.cascade_0", cascade_size);
        let cascade_buf_1 = make_uniform_buf(device, "r3d.cascade_1", cascade_size);
        let cascade_bg_0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("r3d.cascade_bg_0"),
            layout: &cascade_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: cascade_buf_0.as_entire_binding() }],
        });
        let cascade_bg_1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("r3d.cascade_bg_1"),
            layout: &cascade_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: cascade_buf_1.as_entire_binding() }],
        });

        let sky_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.sky_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::FRAGMENT),
                bgl_tex_2d(1),
                bgl_sampler(2, wgpu::SamplerBindingType::Filtering),
                bgl_tex_2d(3),
                bgl_sampler(4, wgpu::SamplerBindingType::Filtering),
            ],
        });
        let composite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.composite_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::FRAGMENT),
                bgl_tex_2d(1),
                bgl_tex_2d(2),
                bgl_sampler(3, wgpu::SamplerBindingType::Filtering),
            ],
        });

        let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.slang.sky"),
            source: wgpu::ShaderSource::Wgsl(SKY_WGSL.into()),
        });
        let scene_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.slang.scene"),
            source: wgpu::ShaderSource::Wgsl(SCENE_WGSL.into()),
        });
        let composite_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.slang.composite"),
            source: wgpu::ShaderSource::Wgsl(COMPOSITE_WGSL.into()),
        });

        // Group 0 for shadow passes: only uFrame (never binds tShadowMap while writing to it!)
        let shadow_frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.shadow_frame_bgl"),
            entries: &[bgl_uniform(0, wgpu::ShaderStages::VERTEX)],
        });
        let shadow_frame_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("r3d.shadow_frame_bg"),
            layout: &shadow_frame_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: frame_buffer.as_entire_binding() }],
        });

        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.shadow_layout"),
            bind_group_layouts: &[Some(&shadow_frame_bgl), Some(&material_bgl), Some(&cascade_bgl)],
            immediate_size: 0,
        });
        let shadow_opaque_pipeline = make_shadow_pipeline(device, &shadow_layout, &scene_shader, "r3d.shadow_opaque", None);
        let shadow_alpha_pipeline = make_shadow_pipeline(device, &shadow_layout, &scene_shader, "r3d.shadow_alpha", Some("fsShadowAlpha"));

        let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.sky_layout"),
            bind_group_layouts: &[Some(&sky_bgl)],
            immediate_size: 0,
        });
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("r3d.sky"),
            layout: Some(&sky_layout),
            vertex: wgpu::VertexState { module: &sky_shader, entry_point: Some("vsSky"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &sky_shader,
                entry_point: Some("fsSky"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: MSAA_SAMPLE_COUNT, mask: !0, alpha_to_coverage_enabled: false },
            multiview_mask: None,
            cache: None,
        });

        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.scene_layout"),
            bind_group_layouts: &[Some(&frame_bgl), Some(&material_bgl)],
            immediate_size: 0,
        });
        let scene_opaque_pipeline = make_scene_pipeline(
            device, &scene_layout, &scene_shader, "r3d.scene_opaque", None, None, true, wgpu::CompareFunction::Less, false,
        );
        let scene_foliage_pipeline = make_scene_pipeline(
            device, &scene_layout, &scene_shader, "r3d.scene_foliage_a2c", None, None, true, wgpu::CompareFunction::Less, MSAA_SAMPLE_COUNT > 1,
        );
        let scene_water_pipeline = make_scene_pipeline(
            device, &scene_layout, &scene_shader, "r3d.scene_water_transparent", Some(wgpu::BlendState::ALPHA_BLENDING), None, false, wgpu::CompareFunction::LessEqual, false,
        );
        let scene_emissive_pipeline = make_scene_pipeline(
            device, &scene_layout, &scene_shader, "r3d.scene_volumetric_fire", Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), Some(wgpu::Face::Back), false, wgpu::CompareFunction::LessEqual, false,
        );

        let imp_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("term.slang.impostor"), source: wgpu::ShaderSource::Wgsl(IMPOSTOR_WGSL.into()) });
        let imp_frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("r3d.imp_frame_bgl"), entries: &[bgl_uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT)] });
        let impostor_frame_bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("r3d.imp_frame_bg"), layout: &imp_frame_bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: frame_buffer.as_entire_binding() }] });
        let imp_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("r3d.imp_bgl"), entries: &[bgl_uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT), bgl_tex_2d(1), bgl_tex_2d(2), bgl_sampler(3, wgpu::SamplerBindingType::Filtering)] });
        let impostor_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("r3d.impostor_trilinear_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8, ..Default::default()
        });
        let mk_imp_tex = |l: &str| device.create_texture(&wgpu::TextureDescriptor { label: Some(l), size: wgpu::Extent3d { width: IMPOSTOR_ATLAS_SIZE, height: IMPOSTOR_ATLAS_SIZE, depth_or_array_layers: 1 }, mip_level_count: IMPOSTOR_MIP_LEVELS, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
        let imp_atlases: [(wgpu::Texture, wgpu::Texture, wgpu::Buffer); IMPOSTOR_SPECIES_COUNT] = std::array::from_fn(|sp| {
            (mk_imp_tex(&format!("r3d.imp_alb.{sp}")), mk_imp_tex(&format!("r3d.imp_nrm.{sp}")), make_uniform_buf(device, &format!("r3d.imp_uniform.{sp}"), std::mem::size_of::<ImpostorUniform>() as u64))
        });
        let impostor_species_bgs: [wgpu::BindGroup; IMPOSTOR_SPECIES_COUNT] = std::array::from_fn(|sp| {
            let (av, nv) = (imp_atlases[sp].0.create_view(&Default::default()), imp_atlases[sp].1.create_view(&Default::default()));
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(&format!("r3d.imp_bg.{sp}")), layout: &imp_bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: imp_atlases[sp].2.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&av) }, wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&nv) }, wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&impostor_sampler) }] })
        });
        let imp_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("r3d.imp_layout"), bind_group_layouts: &[Some(&imp_frame_bgl), Some(&imp_bgl)], immediate_size: 0 });
        let imp_vbl = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<InstanceRaw>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Instance, attributes: &[wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x4 }, wgpu::VertexAttribute { offset: 16, shader_location: 1, format: wgpu::VertexFormat::Float32x4 }] };
        let impostor_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("r3d.impostor_octahedral"), layout: Some(&imp_layout),
            vertex: wgpu::VertexState { module: &imp_shader, entry_point: Some("vsImpostor"), compilation_options: Default::default(), buffers: &[Some(imp_vbl)] },
            fragment: Some(wgpu::FragmentState { module: &imp_shader, entry_point: Some("fsImpostor"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
            multisample: wgpu::MultisampleState { count: MSAA_SAMPLE_COUNT, mask: !0, alpha_to_coverage_enabled: MSAA_SAMPLE_COUNT > 1 }, multiview_mask: None, cache: None,
        });
        let forest_imp_vbl = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<ForestTreeGpu>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Instance, attributes: &[wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x4 }, wgpu::VertexAttribute { offset: 16, shader_location: 1, format: wgpu::VertexFormat::Float32x4 }] };
        let forest_impostor_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("r3d.forest_impostor_octahedral"), layout: Some(&imp_layout),
            vertex: wgpu::VertexState { module: &imp_shader, entry_point: Some("vsImpostor"), compilation_options: Default::default(), buffers: &[Some(forest_imp_vbl)] },
            fragment: Some(wgpu::FragmentState { module: &imp_shader, entry_point: Some("fsImpostor"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
            multisample: wgpu::MultisampleState { count: MSAA_SAMPLE_COUNT, mask: !0, alpha_to_coverage_enabled: MSAA_SAMPLE_COUNT > 1 }, multiview_mask: None, cache: None,
        });

        let bake_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("term.wgsl.impostor_bake"), source: wgpu::ShaderSource::Wgsl(IMPOSTOR_BAKE_WGSL.into()) });
        let impostor_bake_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.imp_bake_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<BakeUniform>() as u64) },
                count: None,
            }],
        });
        let bake_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("r3d.imp_bake_layout"), bind_group_layouts: &[Some(&impostor_bake_bgl), Some(&material_bgl)], immediate_size: 0 });
        let impostor_bake_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("r3d.imp_bake"), layout: Some(&bake_layout),
            vertex: wgpu::VertexState { module: &bake_shader, entry_point: Some("vsImpostorBake"), compilation_options: Default::default(), buffers: &[Some(Vertex::layout())] },
            fragment: Some(wgpu::FragmentState {
                module: &bake_shader, entry_point: Some("fsImpostorBake"), compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                    Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                ],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
            multisample: wgpu::MultisampleState::default(), multiview_mask: None, cache: None,
        });

        let mipgen_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("term.wgsl.atlas_mipgen"), source: wgpu::ShaderSource::Wgsl(ATLAS_MIPGEN_WGSL.into()) });
        let atlas_mipgen_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.atlas_mipgen_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                wgpu::BindGroupLayoutEntry {
                    binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba8Unorm, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
            ],
        });
        let mipgen_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("r3d.atlas_mipgen_layout"), bind_group_layouts: &[Some(&atlas_mipgen_bgl)], immediate_size: 0 });
        let atlas_mipgen_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("r3d.atlas_mipgen"), layout: Some(&mipgen_layout), module: &mipgen_shader, entry_point: Some("cs_atlas_mipgen"), compilation_options: Default::default(), cache: None });

        let forest_gen_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("term.wgsl.forest_gen"), source: wgpu::ShaderSource::Wgsl(FOREST_GENERATE_WGSL.into()) });
        let forest_gen_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.forest_gen_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                wgpu::BindGroupLayoutEntry {
                    binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                bgl_storage(2, false),
            ],
        });
        let forest_gen_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("r3d.forest_gen_layout"), bind_group_layouts: &[Some(&forest_gen_bgl)], immediate_size: 0 });
        let forest_gen_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("r3d.forest_gen"), layout: Some(&forest_gen_layout), module: &forest_gen_shader, entry_point: Some("cs_forest_generate"), compilation_options: Default::default(), cache: None });
        let forest_gen_uniform_buf = make_uniform_buf(device, "r3d.forest_gen_uniform", std::mem::size_of::<ForestGenerateUniform>() as u64);

        let forest_cull_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("term.wgsl.forest_cull"), source: wgpu::ShaderSource::Wgsl(FOREST_CULL_WGSL.into()) });
        let forest_cull_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.forest_cull_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                bgl_storage(1, true),
                bgl_storage(2, false),
                bgl_storage(3, false),
                bgl_storage(4, false),
                bgl_storage(5, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 6, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });
        let forest_cull_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("r3d.forest_cull_layout"), bind_group_layouts: &[Some(&forest_cull_bgl)], immediate_size: 0 });
        let forest_cull_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("r3d.forest_cull"), layout: Some(&forest_cull_layout), module: &forest_cull_shader, entry_point: Some("cs_forest_cull"), compilation_options: Default::default(), cache: None });
        let forest_finalize_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("r3d.forest_finalize"), layout: Some(&forest_cull_layout), module: &forest_cull_shader, entry_point: Some("cs_forest_finalize_indirect"), compilation_options: Default::default(), cache: None });
        let forest_cull_uniform_buf = make_uniform_buf(device, "r3d.forest_cull_uniform", std::mem::size_of::<ForestCullUniform>() as u64);
        let forest_all_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.forest_all_1m"),
            size: (FOREST_TOTAL_TREES as u64) * (std::mem::size_of::<ForestTreeGpu>() as u64),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let forest_visible_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.forest_vis_all"),
            size: (FOREST_BUCKET_COUNT as u64) * (FOREST_MAX_VISIBLE_PER_BUCKET as u64) * (std::mem::size_of::<ForestTreeGpu>() as u64),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::VERTEX,
            mapped_at_creation: false,
        });
        let forest_indirect_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.forest_indirect"),
            size: (FOREST_BUCKET_COUNT as u64) * (std::mem::size_of::<DrawIndirectArgs>() as u64),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let forest_near3d_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.forest_near3d_all"),
            size: (IMPOSTOR_SPECIES_COUNT as u64) * (FOREST_MAX_NEAR_3D_PER_SPECIES as u64) * (std::mem::size_of::<InstanceRaw>() as u64),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::VERTEX,
            mapped_at_creation: false,
        });
        let forest_near3d_indirect_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.forest_near3d_indirect"),
            size: ((IMPOSTOR_SPECIES_COUNT * FOREST_MAX_PRIMS_PER_SPECIES) as u64) * (std::mem::size_of::<DrawIndexedIndirectArgs>() as u64),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let meshlet_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.slang.meshlet_cull"),
            source: wgpu::ShaderSource::Wgsl(MESHLET_CULL_WGSL.into()),
        });
        let meshlet_cull_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.meshlet_cull_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                bgl_storage(1, true),
                bgl_storage(2, true),
                bgl_storage(3, false),
                bgl_storage(4, false),
            ],
        });
        let meshlet_cull_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.meshlet_cull_layout"),
            bind_group_layouts: &[Some(&meshlet_cull_bgl)],
            immediate_size: 0,
        });
        let meshlet_cull_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.meshlet_cull"),
            layout: Some(&meshlet_cull_layout),
            module: &meshlet_shader,
            entry_point: Some("cs_meshlet_cull"),
            compilation_options: Default::default(),
            cache: None,
        });
        let meshlet_cull_uniform_buf = make_uniform_buf(device, "r3d.meshlet_cull_uniform", std::mem::size_of::<MeshletCullUniforms>() as u64);
        let meshlet_cull_instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.meshlet_cull_instances"),
            size: std::mem::size_of::<GpuInstanceTransform>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let meshlet_cull_visible_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.meshlet_cull_visible"),
            size: (MESHLET_CULL_MAX as u64) * 16,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let meshlet_cull_indirect_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.meshlet_cull_indirect"),
            size: (MESHLET_CULL_MAX as u64) * 32,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let water_sim_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.wgsl.water_sim"),
            source: wgpu::ShaderSource::Wgsl(WATER_SIM_WGSL.into()),
        });
        let water_sim_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.water_sim_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<WaterSimUniform>() as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
            ],
        });
        let water_sim_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.water_sim_layout"),
            bind_group_layouts: &[Some(&water_sim_bgl)],
            immediate_size: 0,
        });
        let water_sim_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.water_sim"),
            layout: Some(&water_sim_layout),
            module: &water_sim_shader,
            entry_point: Some("cs_water_sim"),
            compilation_options: Default::default(),
            cache: None,
        });
        let water_sim_uniform_buf = make_uniform_buf(device, "r3d.water_sim_uniform", 512);
        let mk_water_sim_tex = |lbl: &str| device.create_texture(&wgpu::TextureDescriptor {
            label: Some(lbl),
            size: wgpu::Extent3d { width: WATER_SIM_W, height: WATER_SIM_H, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let water_sim_textures = [mk_water_sim_tex("r3d.water_sim.0"), mk_water_sim_tex("r3d.water_sim.1")];
        let water_sim_views = [
            water_sim_textures[0].create_view(&Default::default()),
            water_sim_textures[1].create_view(&Default::default()),
        ];

        let wind_sim_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.wgsl.wind_sim"),
            source: wgpu::ShaderSource::Wgsl(WIND_SIM_WGSL.into()),
        });
        let wind_sim_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.wind_sim_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                wgpu::BindGroupLayoutEntry {
                    binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
            ],
        });
        let wind_sim_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.wind_sim_layout"),
            bind_group_layouts: &[Some(&wind_sim_bgl)],
            immediate_size: 0,
        });
        let wind_sim_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.wind_sim"),
            layout: Some(&wind_sim_layout),
            module: &wind_sim_shader,
            entry_point: Some("cs_wind_sim"),
            compilation_options: Default::default(),
            cache: None,
        });
        let wind_sim_uniform_buf = make_uniform_buf(device, "r3d.wind_sim_uniform", std::mem::size_of::<WindSimUniform>() as u64);
        let wind_field_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("r3d.wind_field_rgba16f"),
            size: wgpu::Extent3d { width: WIND_SIM_SIZE, height: WIND_SIM_SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let wind_field_view = wind_field_texture.create_view(&Default::default());

        // One-time startup Cloud-Atlas GPU bakery (`128^3` billow3D, `64^3` detail3D, `512^2` weather2D, `512^2` LIC cirrus2D)
        let cloud_bake_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.wgsl.cloud_atlas_bake"),
            source: wgpu::ShaderSource::Wgsl(CLOUD_ATLAS_BAKE_WGSL.into()),
        });
        let cloud_bake_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.cloud_bake_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                wgpu::BindGroupLayoutEntry {
                    binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba8Unorm, view_dimension: wgpu::TextureViewDimension::D3 },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
            ],
        });
        let cloud_bake_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.cloud_bake_layout"),
            bind_group_layouts: &[Some(&cloud_bake_bgl)],
            immediate_size: 0,
        });
        let make_cloud_pipe = |label: &str, entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label), layout: Some(&cloud_bake_layout), module: &cloud_bake_shader,
                entry_point: Some(entry), compilation_options: Default::default(), cache: None,
            })
        };
        let cloud_bake_billow_pipeline = make_cloud_pipe("r3d.cloud_bake_billow3d", "cs_bake_cloud_billow3d");
        let cloud_bake_detail_pipeline = make_cloud_pipe("r3d.cloud_bake_detail3d", "cs_bake_cloud_detail3d");
        let cloud_bake_weather_pipeline = make_cloud_pipe("r3d.cloud_bake_weather2d", "cs_bake_cloud_weather2d");
        let cloud_bake_cirrus_pipeline = make_cloud_pipe("r3d.cloud_bake_cirrus2d", "cs_bake_cloud_cirrus2d");
        let cloud_billow3d_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("r3d.cloud_billow3d"),
            size: wgpu::Extent3d { width: CLOUD_BILLOW_DIM, height: CLOUD_BILLOW_DIM, depth_or_array_layers: CLOUD_BILLOW_DIM },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let cloud_billow3d_view = cloud_billow3d_tex.create_view(&Default::default());
        let cloud_detail3d_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("r3d.cloud_detail3d"),
            size: wgpu::Extent3d { width: CLOUD_DETAIL_DIM, height: CLOUD_DETAIL_DIM, depth_or_array_layers: CLOUD_DETAIL_DIM },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let cloud_detail3d_view = cloud_detail3d_tex.create_view(&Default::default());
        let cloud_weather2d_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("r3d.cloud_weather2d"),
            size: wgpu::Extent3d { width: CLOUD_MAP_DIM, height: CLOUD_MAP_DIM, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let cloud_weather2d_view = cloud_weather2d_tex.create_view(&Default::default());
        let cloud_cirrus2d_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("r3d.cloud_cirrus2d"),
            size: wgpu::Extent3d { width: CLOUD_MAP_DIM, height: CLOUD_MAP_DIM, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let cloud_cirrus2d_view = cloud_cirrus2d_tex.create_view(&Default::default());

        // SmartImposter 2.5D 8 m Canopy Shadow Grid + 16-threshold stratified sun march + SGGX canopy sky visibility
        let forest_shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.wgsl.forest_shadow_grid"),
            source: wgpu::ShaderSource::Wgsl(FOREST_SHADOW_GRID_WGSL.into()),
        });
        let forest_shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.forest_shadow_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                bgl_storage(1, true),
                bgl_storage(2, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 3, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
            ],
        });
        let forest_shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.forest_shadow_layout"),
            bind_group_layouts: &[Some(&forest_shadow_bgl)],
            immediate_size: 0,
        });
        let forest_shadow_clear_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.forest_shadow_clear"), layout: Some(&forest_shadow_layout), module: &forest_shadow_shader,
            entry_point: Some("cs_clear_canopy_grid"), compilation_options: Default::default(), cache: None,
        });
        let forest_shadow_splat_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.forest_shadow_splat"), layout: Some(&forest_shadow_layout), module: &forest_shadow_shader,
            entry_point: Some("cs_splat_canopy_grid"), compilation_options: Default::default(), cache: None,
        });
        let forest_shadow_march_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.forest_shadow_march"), layout: Some(&forest_shadow_layout), module: &forest_shadow_shader,
            entry_point: Some("cs_march_forest_shadow"), compilation_options: Default::default(), cache: None,
        });
        let forest_shadow_uniform_buf = make_uniform_buf(device, "r3d.forest_shadow_uniform", std::mem::size_of::<ForestShadowUniform>() as u64);
        let forest_canopy_cells_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.forest_canopy_cells"),
            size: ((FOREST_SHADOW_GRID_DIM * FOREST_SHADOW_GRID_DIM * 2) as u64) * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let forest_shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("r3d.forest_shadow_rgba16f"),
            size: wgpu::Extent3d { width: FOREST_SHADOW_GRID_DIM, height: FOREST_SHADOW_GRID_DIM, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let forest_shadow_view = forest_shadow_tex.create_view(&Default::default());

        // Wave 2 Pass A: SmartImposter 8-byte atomic far-forest micro-splat rasterizer
        let far_points_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.wgsl.forest_far_points"),
            source: wgpu::ShaderSource::Wgsl(FOREST_FAR_POINTS_WGSL.into()),
        });
        let far_points_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.far_points_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                bgl_storage(1, true),
                bgl_storage(2, false),
                bgl_storage(3, false),
                bgl_storage(4, false),
                bgl_storage(5, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 6, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });
        let far_points_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.far_points_layout"), bind_group_layouts: &[Some(&far_points_bgl)], immediate_size: 0,
        });
        let mk_far_pipe = |lbl: &str, ep: &str| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(lbl), layout: Some(&far_points_layout), module: &far_points_shader, entry_point: Some(ep), compilation_options: Default::default(), cache: None,
        });
        let far_points_pack_pipeline = mk_far_pipe("r3d.far_pack", "cs_far_pack_records");
        let far_points_splat_depth_pipeline = mk_far_pipe("r3d.far_splat_depth", "cs_far_splat_depth");
        let far_points_splat_id_pipeline = mk_far_pipe("r3d.far_splat_id", "cs_far_splat_id");
        let far_points_resolve_pipeline = mk_far_pipe("r3d.far_resolve", "cs_far_resolve_color");
        let far_points_uniform_buf = make_uniform_buf(device, "r3d.far_points_uniform", std::mem::size_of::<FarPointsUniformGpu>() as u64);
        let far_points_records_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.far_points_records"),
            size: (FOREST_TOTAL_TREES as u64) * 8,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let far_points_tiles_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("r3d.far_points_tiles"),
            size: 64 * (std::mem::size_of::<FarTileInfoGpu>() as u64),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Wave 2 Pass B: RaySynapse 4x4 Dual-Surface Light Points + 12x12 LDS Tile Decode
        let light_points_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.wgsl.light_points"),
            source: wgpu::ShaderSource::Wgsl(LIGHT_POINTS_WGSL.into()),
        });
        let light_points_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.light_points_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                wgpu::BindGroupLayoutEntry {
                    binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                bgl_storage(2, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 3, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
            ],
        });
        let light_points_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.light_points_layout"), bind_group_layouts: &[Some(&light_points_bgl)], immediate_size: 0,
        });
        let mk_lp_pipe = |lbl: &str, ep: &str| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(lbl), layout: Some(&light_points_layout), module: &light_points_shader, entry_point: Some(ep), compilation_options: Default::default(), cache: None,
        });
        let light_points_place_pipeline = mk_lp_pipe("r3d.lp_place", "cs_light_points_place");
        let light_points_smooth_pipeline = mk_lp_pipe("r3d.lp_smooth", "cs_light_points_smooth");
        let light_points_resolve_pipeline = mk_lp_pipe("r3d.lp_resolve", "cs_light_points_resolve");
        let light_points_uniform_buf = make_uniform_buf(device, "r3d.light_points_uniform", std::mem::size_of::<LightPointsUniformGpu>() as u64);

        // Wave 2 Pass C: RaySynapse 64-Section Beam-Skipper + Quarter-Res Halton Cloud Temporal Resolve
        let cloud_temporal_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.wgsl.cloud_temporal"),
            source: wgpu::ShaderSource::Wgsl(CLOUD_TEMPORAL_WGSL.into()),
        });
        let cloud_temporal_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.cloud_temporal_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                wgpu::BindGroupLayoutEntry {
                    binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
            ],
        });
        let cloud_temporal_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.cloud_temporal_layout"), bind_group_layouts: &[Some(&cloud_temporal_bgl)], immediate_size: 0,
        });
        let cloud_march_quarter_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.cloud_march_quarter"), layout: Some(&cloud_temporal_layout), module: &cloud_temporal_shader,
            entry_point: Some("cs_cloud_march_quarter"), compilation_options: Default::default(), cache: None,
        });
        let cloud_temporal_resolve_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.cloud_temporal_resolve"), layout: Some(&cloud_temporal_layout), module: &cloud_temporal_shader,
            entry_point: Some("cs_cloud_temporal_resolve"), compilation_options: Default::default(), cache: None,
        });
        let cloud_temporal_uniform_buf = make_uniform_buf(device, "r3d.cloud_temporal_uniform", std::mem::size_of::<CloudTemporalUniformGpu>() as u64);

        // Wave 2 Pass D: Halton-2,3 Jittered TAA + Closest-Depth Reprojection + Far-Forest & Light-Points Composite
        let taa_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.wgsl.taa_resolve"),
            source: wgpu::ShaderSource::Wgsl(TAA_RESOLVE_WGSL.into()),
        });
        let taa_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.taa_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                wgpu::BindGroupLayoutEntry {
                    binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });
        let taa_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.taa_layout"), bind_group_layouts: &[Some(&taa_bgl)], immediate_size: 0,
        });
        let taa_resolve_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.taa_resolve"), layout: Some(&taa_layout), module: &taa_shader,
            entry_point: Some("cs_taa_resolve"), compilation_options: Default::default(), cache: None,
        });
        let taa_uniform_buf = make_uniform_buf(device, "r3d.taa_uniform", std::mem::size_of::<TaaUniformGpu>() as u64);

        // Wave 3 Pass A: Bend Studio single-dispatch screen-space contact shadows (sun + campfire)
        let contact_shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.wgsl.contact_shadows"),
            source: wgpu::ShaderSource::Wgsl(CONTACT_SHADOWS_WGSL.into()),
        });
        let contact_shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.contact_shadow_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                wgpu::BindGroupLayoutEntry {
                    binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
            ],
        });
        let contact_shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.contact_shadow_layout"), bind_group_layouts: &[Some(&contact_shadow_bgl)], immediate_size: 0,
        });
        let contact_shadow_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.contact_shadows"), layout: Some(&contact_shadow_layout), module: &contact_shadow_shader,
            entry_point: Some("cs_contact_shadows"), compilation_options: Default::default(), cache: None,
        });
        let contact_shadow_uniform_buf = make_uniform_buf(device, "r3d.contact_shadow_uniform", std::mem::size_of::<ContactShadowUniformGpu>() as u64);

        // Wave 3 Pass B: 4-Cascade world-locked 16x16 octahedral Probe GI + combined shadow packer
        let probe_gi_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("term.wgsl.probe_gi_field"),
            source: wgpu::ShaderSource::Wgsl(PROBE_GI_FIELD_WGSL.into()),
        });
        let probe_gi_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("r3d.probe_gi_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                wgpu::BindGroupLayoutEntry {
                    binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
            ],
        });
        let probe_gi_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.probe_gi_layout"), bind_group_layouts: &[Some(&probe_gi_bgl)], immediate_size: 0,
        });
        let probe_gi_update_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.probe_gi_update"), layout: Some(&probe_gi_layout), module: &probe_gi_shader,
            entry_point: Some("cs_probe_gi_update"), compilation_options: Default::default(), cache: None,
        });
        let probe_gi_eval_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("r3d.probe_gi_eval"), layout: Some(&probe_gi_layout), module: &probe_gi_shader,
            entry_point: Some("cs_probe_gi_eval"), compilation_options: Default::default(), cache: None,
        });
        let probe_gi_uniform_buf = make_uniform_buf(device, "r3d.probe_gi_uniform", std::mem::size_of::<ProbeGiUniformGpu>() as u64);

        // Wave 3 Pass C: Metal-3 hardware `wgpu_ray_query` adaptive sun shadow trace & 5x5 bilateral filter
        let rt_shadow_uniform_buf = make_uniform_buf(device, "r3d.rt_shadow_uniform", std::mem::size_of::<RtShadowUniformGpu>() as u64);
        let (rt_shadow_bgl, rt_shadow_trace_pipeline, rt_shadow_filter_pipeline) =
            if device.features().contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY) {
                let rt_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("term.wgsl.ray_shadows_adaptive_rt"),
                    source: wgpu::ShaderSource::Wgsl(RAY_SHADOWS_ADAPTIVE_RT_WGSL.into()),
                });
                let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("r3d.rt_shadow_bgl"),
                    entries: &[
                        bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                        wgpu::BindGroupLayoutEntry {
                            binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::AccelerationStructure { vertex_return: false },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 2, visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 3, visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 4, visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                            count: None,
                        },
                    ],
                });
                let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("r3d.rt_shadow_layout"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0,
                });
                let trace_pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("r3d.rt_shadow_trace"), layout: Some(&layout), module: &rt_shader,
                    entry_point: Some("cs_rt_shadow_trace"), compilation_options: Default::default(), cache: None,
                });
                let filter_pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("r3d.rt_shadow_filter"), layout: Some(&layout), module: &rt_shader,
                    entry_point: Some("cs_rt_shadow_filter"), compilation_options: Default::default(), cache: None,
                });
                (Some(bgl), Some(trace_pipe), Some(filter_pipe))
            } else {
                (None, None, None)
            };

        let composite_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("r3d.composite_layout"),
            bind_group_layouts: &[Some(&composite_bgl)],
            immediate_size: 0,
        });
        let composite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("r3d.composite"),
            layout: Some(&composite_layout),
            vertex: wgpu::VertexState { module: &composite_shader, entry_point: Some("vsComposite"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &composite_shader,
                entry_point: Some("fsComposite"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: surface_format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        Self {
            material_bgl,
            frame_buffer,
            cascade_buffers: [cascade_buf_0, cascade_buf_1],
            cascade_bind_groups: [cascade_bg_0, cascade_bg_1],
            composite_buffer,
            frame_bgl,
            shadow_frame_bg,
            sky_bgl,
            composite_bgl,
            env_sampler,
            clamp_sampler,
            shadow_sampler,
            shadow_opaque_pipeline,
            shadow_alpha_pipeline,
            sky_pipeline,
            scene_opaque_pipeline,
            scene_foliage_pipeline,
            scene_water_pipeline,
            scene_emissive_pipeline,
            impostor_frame_bg,
            impostor_species_bgs,
            impostor_pipeline,
            forest_impostor_pipeline,
            impostor_bake_bgl,
            impostor_bake_pipeline,
            atlas_mipgen_bgl,
            atlas_mipgen_pipeline,
            impostor_atlases: (imp_atlases, AtomicBool::new(false)),
            forest_gen_bgl,
            forest_gen_pipeline,
            forest_gen_uniform_buf,
            forest_cull_bgl,
            forest_cull_pipeline,
            forest_finalize_pipeline,
            forest_cull_uniform_buf,
            forest_all_buf,
            forest_visible_buf,
            forest_indirect_buf,
            forest_near3d_buf,
            forest_near3d_indirect_buf,
            forest_species_metrics: Mutex::new(([16.0, 14.0, 14.0, 10.0], [0.0; 4])),
            meshlet_cull_bgl,
            meshlet_cull_pipeline,
            meshlet_cull_uniform_buf,
            meshlet_cull_instance_buf,
            meshlet_cull_visible_buf,
            meshlet_cull_indirect_buf,
            water_sim_bgl,
            water_sim_pipeline,
            water_sim_uniform_buf,
            _water_sim_textures: water_sim_textures,
            water_sim_views: water_sim_views,
            water_sim_step: AtomicU32::new(0),
            wind_sim_bgl,
            wind_sim_pipeline,
            wind_sim_uniform_buf,
            _wind_field_texture: wind_field_texture,
            wind_field_view,
            cloud_bake_bgl,
            cloud_bake_billow_pipeline,
            cloud_bake_detail_pipeline,
            cloud_bake_weather_pipeline,
            cloud_bake_cirrus_pipeline,
            _cloud_billow3d_tex: cloud_billow3d_tex,
            cloud_billow3d_view,
            _cloud_detail3d_tex: cloud_detail3d_tex,
            cloud_detail3d_view,
            _cloud_weather2d_tex: cloud_weather2d_tex,
            cloud_weather2d_view,
            _cloud_cirrus2d_tex: cloud_cirrus2d_tex,
            cloud_cirrus2d_view,
            cloud_atlas_baked: AtomicBool::new(false),
            forest_shadow_bgl,
            forest_shadow_clear_pipeline,
            forest_shadow_splat_pipeline,
            forest_shadow_march_pipeline,
            forest_shadow_uniform_buf,
            forest_canopy_cells_buf,
            _forest_shadow_tex: forest_shadow_tex,
            forest_shadow_view,
            forest_shadow_sun: Mutex::new(None),
            far_points_bgl,
            far_points_pack_pipeline,
            far_points_splat_depth_pipeline,
            far_points_splat_id_pipeline,
            far_points_resolve_pipeline,
            far_points_uniform_buf,
            far_points_records_buf,
            far_points_tiles_buf,
            far_points_packed: AtomicBool::new(false),
            light_points_bgl,
            light_points_place_pipeline,
            light_points_smooth_pipeline,
            light_points_resolve_pipeline,
            light_points_uniform_buf,
            cloud_temporal_bgl,
            cloud_march_quarter_pipeline,
            cloud_temporal_resolve_pipeline,
            cloud_temporal_uniform_buf,
            taa_bgl,
            taa_resolve_pipeline,
            taa_uniform_buf,
            contact_shadow_bgl,
            contact_shadow_pipeline,
            contact_shadow_uniform_buf,
            probe_gi_bgl,
            probe_gi_update_pipeline,
            probe_gi_eval_pipeline,
            probe_gi_uniform_buf,
            rt_shadow_bgl,
            rt_shadow_trace_pipeline,
            rt_shadow_filter_pipeline,
            rt_shadow_uniform_buf,
            temporal_state: Mutex::new(None),
            composite_pipeline,
            environment_kernels: crate::environment_kernels::EnvironmentKernelPass::new(device),
            static_cascade_sun: Mutex::new(None),
            cached_c0: Mutex::new(None),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn encode_frame(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        targets: &RenderGraphTargets,
        output_view: &wgpu::TextureView,
        ibl: &IblResources,
        scene: &WorldScene,
        camera: &InteractiveCamera,
        time_seconds: f32,
        hud_enabled: bool,
    ) {
        let aspect = (targets.width as f32) / (targets.height.max(1) as f32);
        let l = &scene.lighting;
        let cf = &scene.campfire;
        let cf_pos = scene.campfire_world_pos;
        let fwd = crate::camera_forward(camera);
        let (prev_sun, prev_valid) = {
            let guard = self.static_cascade_sun.lock().unwrap();
            (guard.unwrap_or([0.0, 0.0, 0.0]), guard.is_some())
        };
        let plan = crate::build_renderer_3d_frame_plan(
            camera.position_x, camera.position_y, camera.position_z,
            fwd.x, fwd.y, fwd.z,
            camera.field_of_view_degrees, aspect as f64, camera.near, camera.far,
            ibl.sun_direction.x as f64, ibl.sun_direction.y as f64, ibl.sun_direction.z as f64,
            prev_sun[0] as f64, prev_sun[1] as f64, prev_sun[2] as f64, prev_valid,
            l.fog_color[0] as f64, l.fog_color[1] as f64, l.fog_color[2] as f64,
            ibl.fog_color.x as f64, ibl.fog_color.y as f64, ibl.fog_color.z as f64,
            time_seconds as f64, cf.intensity as f64, cf.enabled,
        );
        let refresh_c1 = plan.refresh_static_cascade;
        if refresh_c1 {
            *self.static_cascade_sun.lock().unwrap() = Some([ibl.sun_direction.x, ibl.sun_direction.y, ibl.sun_direction.z]);
        }

        let unjittered_vp_vec = plan.view_projection.to_f64_vec();
        let inv_vp_cols = plan.inverse_view_projection.borrow();
        let unjittered_inv_vp_arr = cols_f64_to_mat4_arr(&inv_vp_cols);
        let c1_cols = plan.light_view_projection_1.borrow();
        let c1_arr = cols_f64_to_mat4_arr(&c1_cols);

        // Pure-Fate 4m world-locked Cascade 0 cache anchor planning
        let cur_sun = [ibl.sun_direction.x, ibl.sun_direction.y, ibl.sun_direction.z];
        let cur_dims = (targets.width, targets.height);
        let (refresh_c0, anchor_x, anchor_z, c0_arr, c0_cols_vec) = {
            let mut guard = self.cached_c0.lock().unwrap();
            let (prev_cx, prev_cz, prev_s, prev_ok, cached_m) = match *guard {
                Some((c, s, d, m)) if d == cur_dims => (c[0] as i64, c[1] as i64, s, true, m),
                _ => (0, 0, [0.0; 3], false, [[0.0; 4]; 4]),
            };
            let c0_plan = crate::plan_cascade_0_cache_anchor(
                camera.position_x, camera.position_z,
                cur_sun[0] as f64, cur_sun[1] as f64, cur_sun[2] as f64,
                prev_cx, prev_cz,
                prev_s[0] as f64, prev_s[1] as f64, prev_s[2] as f64,
                prev_ok, refresh_c1,
            );
            if c0_plan.should_refresh {
                let cols_v = c0_plan.light_view_projection.to_f64_vec();
                let m = cols_f64_to_mat4_arr(&cols_v);
                *guard = Some(([c0_plan.cell_x as i32, c0_plan.cell_z as i32], cur_sun, cur_dims, m));
                (true, c0_plan.anchor_x, c0_plan.anchor_z, m, cols_v)
            } else {
                (false, c0_plan.anchor_x, c0_plan.anchor_z, cached_m, Vec::new())
            }
        };

        // Pure-Fate temporal state tracking (Halton TAA jitter + quarter-res cloud temporal resolve)
        let cur_pos = [camera.position_x as f32, camera.position_y as f32, camera.position_z as f32];
        let cur_fwd = [fwd.x as f32, fwd.y as f32, fwd.z as f32];
        let (frame_idx, camera_cut, prev_vp_vec) = {
            let mut ts = self.temporal_state.lock().unwrap();
            let (fi, cut, pvp) = match *ts {
                None => (0u64, true, unjittered_vp_vec.clone()),
                Some((pp, pf, ref pvp_old, old_fi)) => {
                    let dp = (cur_pos[0] - pp[0]).powi(2) + (cur_pos[1] - pp[1]).powi(2) + (cur_pos[2] - pp[2]).powi(2);
                    let df = cur_fwd[0] * pf[0] + cur_fwd[1] * pf[1] + cur_fwd[2] * pf[2];
                    let is_cut = dp > 36.0 || df < 0.75;
                    let next_fi = if is_cut { 0 } else { old_fi + 1 };
                    (next_fi, is_cut, if is_cut { unjittered_vp_vec.clone() } else { pvp_old.clone() })
                }
            };
            *ts = Some((cur_pos, cur_fwd, unjittered_vp_vec.clone(), fi));
            (fi, cut, pvp)
        };
        let taa_plan = crate::plan_taa_jitter_frame(
            frame_idx as i64, targets.render_width as i64, targets.render_height as i64,
            &unjittered_vp_vec, &prev_vp_vec, camera_cut,
        );
        let cloud_t_plan = crate::plan_cloud_temporal_frame(
            frame_idx as i64, targets.render_width as i64, targets.render_height as i64, camera_cut,
        );
        let lp_plan = crate::plan_light_points_frame(targets.render_width as i64, targets.render_height as i64);
        let jittered_vp_arr = cols_f64_to_mat4_arr(&taa_plan.jittered_view_projection.to_f64_vec());
        let inv_jittered_vp_arr = cols_f64_to_mat4_arr(&taa_plan.inverse_jittered_view_projection.to_f64_vec());
        let prev_vp_arr = cols_f64_to_mat4_arr(&prev_vp_vec);
        let cloud_write_idx = (frame_idx & 1) as usize;
        let cloud_read_idx = 1 - cloud_write_idx;
        let taa_write_idx = (frame_idx & 1) as usize;
        let taa_read_idx = 1 - taa_write_idx;

        let frame_uniform = FrameUniform {
            view_projection: jittered_vp_arr,
            inverse_view_projection: inv_jittered_vp_arr,
            light_view_projection_0: c0_arr,
            light_view_projection_1: c1_arr,
            camera_position: [camera.position_x as f32, camera.position_y as f32, camera.position_z as f32, time_seconds],
            sun_direction: [ibl.sun_direction.x, ibl.sun_direction.y, ibl.sun_direction.z, l.sun_intensity],
            sun_color: [ibl.sun_color.x, ibl.sun_color.y, ibl.sun_color.z, l.ibl_intensity],
            fog_color: [plan.alpine_fog_red as f32, plan.alpine_fog_green as f32, plan.alpine_fog_blue as f32, l.fog_density],
            render_params: [l.exposure, 13.0, l.shadow_bias, (PREFILTER_MIP_COUNT - 1) as f32],
            viewport_size: [targets.render_width as f32, targets.render_height as f32, 1.0 / (targets.render_width.max(1) as f32), 1.0 / (targets.render_height.max(1) as f32)],
            campfire_position: [cf_pos.x, cf_pos.y + 0.34, cf_pos.z, cf.radius],
            campfire_color: [cf.color[0], cf.color[1], cf.color[2], if cf.enabled { plan.campfire_emission_scale as f32 } else { 0.0 }],
        };
        queue.write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&frame_uniform));
        queue.write_buffer(&self.cascade_buffers[0], 0, bytemuck::bytes_of(&ShadowCascadeUniform { light_view_projection: c0_arr }));
        queue.write_buffer(&self.cascade_buffers[1], 0, bytemuck::bytes_of(&ShadowCascadeUniform { light_view_projection: c1_arr }));
        let composite_uniform = CompositeUniform { exposure: l.exposure, hud_enabled: if hud_enabled { 1.0 } else { 0.0 }, vignette_strength: l.vignette_strength, padding: 0.0 };
        queue.write_buffer(&self.composite_buffer, 0, bytemuck::bytes_of(&composite_uniform));

        // Pass 0: Real GPU 2D Curl Wind Field + 2D Shallow-Water Equations liquid simulation
        let water_read_idx = {
            let wind_u = WindSimUniform {
                grid_w: WIND_SIM_SIZE,
                grid_h: WIND_SIM_SIZE,
                pad0: 0,
                pad1: 0,
                time_sec: time_seconds,
                world_span: 128.0,
                base_dir_x: 0.84,
                base_dir_z: 0.54,
            };
            queue.write_buffer(&self.wind_sim_uniform_buf, 0, bytemuck::bytes_of(&wind_u));
            let wind_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("r3d.wind_sim_bg"),
                layout: &self.wind_sim_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.wind_sim_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.wind_field_view) },
                ],
            });
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.wind_sim"), timestamp_writes: None });
                cpass.set_pipeline(&self.wind_sim_pipeline);
                cpass.set_bind_group(0, &wind_bg, &[]);
                cpass.dispatch_workgroups((WIND_SIM_SIZE + 7) / 8, (WIND_SIM_SIZE + 7) / 8, 1);
            }

            let cur_step = self.water_sim_step.load(Ordering::Relaxed);
            let substeps: u32 = if cur_step == 0 { 48 } else { 4 };
            let u0 = WaterSimUniform {
                grid_w: WATER_SIM_W,
                grid_h: WATER_SIM_H,
                step_index: 0,
                pad0: 0,
                dt: 0.0045,
                time_sec: time_seconds,
                dx: 6.4 / (WATER_SIM_W as f32),
                dz: 48.0 / (WATER_SIM_H as f32),
            };
            let u1 = WaterSimUniform { step_index: 1, ..u0 };
            queue.write_buffer(&self.water_sim_uniform_buf, 0, bytemuck::bytes_of(&u0));
            queue.write_buffer(&self.water_sim_uniform_buf, 256, bytemuck::bytes_of(&u1));
            let u_size = std::mem::size_of::<WaterSimUniform>() as u64;
            let bg_0_to_1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("r3d.water_sim_bg_01"),
                layout: &self.water_sim_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.water_sim_uniform_buf, offset: 0, size: wgpu::BufferSize::new(u_size) }) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&scene.water_bed_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.water_sim_views[0]) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.water_sim_views[1]) },
                ],
            });
            let bg_1_to_0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("r3d.water_sim_bg_10"),
                layout: &self.water_sim_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.water_sim_uniform_buf, offset: 0, size: wgpu::BufferSize::new(u_size) }) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&scene.water_bed_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.water_sim_views[1]) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.water_sim_views[0]) },
                ],
            });
            let mut step = cur_step;
            for _ in 0..substeps {
                let dyn_off: u32 = if step == 0 { 0 } else { 256 };
                let bg = if (step & 1) == 0 { &bg_0_to_1 } else { &bg_1_to_0 };
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.water_sim_step"), timestamp_writes: None });
                cpass.set_pipeline(&self.water_sim_pipeline);
                cpass.set_bind_group(0, bg, &[dyn_off]);
                cpass.dispatch_workgroups((WATER_SIM_W + 7) / 8, (WATER_SIM_H + 7) / 8, 1);
                step += 1;
            }
            self.water_sim_step.store(step, Ordering::Relaxed);
            (step & 1) as usize
        };

        // Pass 0B: Live Metal-3 dispatch of the 7 pure-Fate environment compute kernels
        // (sparse volumetric HDDA, reactive RG32U ground optics, alpine snowpack ping-pong,
        // unified PBD fluid/rigid + narrow-range smoothing, wave atlas + seasonal ice,
        // quadratic-Z froxel scatter + campfire polar shadow, heightfield HDDA + HexPlane 4D)
        self.environment_kernels.encode(
            device,
            queue,
            encoder,
            &crate::environment_kernels::EnvironmentKernelFrameInput {
                render_width: targets.render_width,
                render_height: targets.render_height,
                inv_view_proj: inv_jittered_vp_arr,
                camera_pos: [camera.position_x as f32, camera.position_y as f32, camera.position_z as f32],
                sun_dir: [ibl.sun_direction.x, ibl.sun_direction.y, ibl.sun_direction.z],
                sun_intensity: l.sun_intensity,
                campfire_pos: [cf_pos.x, cf_pos.y, cf_pos.z],
                campfire_radius: cf.radius.max(1.5),
                time_seconds,
                fog_density: l.fog_density,
            },
        );

        let frame_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("r3d.frame_bg"), layout: &self.frame_bgl, entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.frame_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&ibl.irradiance_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&ibl.prefilter_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&ibl.brdf_lut_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&targets.shadow_array_view) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.env_sampler) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&self.clamp_sampler) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.shadow_sampler) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&targets.scene_color_copy_view) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_copy_view) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&self.water_sim_views[water_read_idx]) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(&self.wind_field_view) },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(&self.forest_shadow_view) },
            ],
        });
        let sky_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("r3d.sky_bg"), layout: &self.sky_bgl, entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.frame_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&ibl.sky_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.env_sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.cloud_resolved_views[cloud_write_idx]) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.clamp_sampler) },
            ],
        });
        let composite_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("r3d.composite_bg"), layout: &self.composite_bgl, entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.composite_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&targets.taa_history_views[taa_write_idx]) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.overlay_2d_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.clamp_sampler) },
            ],
        });

        // One-time startup GPU bake of 128^3 billow3D, 64^3 detail3D, 512^2 dome weather2D, and 512^2 48-step LIC cirrus2D (< 25 ms)
        if !self.cloud_atlas_baked.swap(true, Ordering::AcqRel) {
            let u_size = std::mem::size_of::<CloudBakeUniform>() as u64;
            let u_billow = make_uniform_buf(device, "r3d.cloud_u_billow", u_size);
            queue.write_buffer(&u_billow, 0, bytemuck::bytes_of(&CloudBakeUniform { dims: [CLOUD_BILLOW_DIM, CLOUD_BILLOW_DIM, CLOUD_BILLOW_DIM, 0], params: [1.0, 0.0, 0.0, 0.0] }));
            let u_detail = make_uniform_buf(device, "r3d.cloud_u_detail", u_size);
            queue.write_buffer(&u_detail, 0, bytemuck::bytes_of(&CloudBakeUniform { dims: [CLOUD_DETAIL_DIM, CLOUD_DETAIL_DIM, CLOUD_DETAIL_DIM, 0], params: [1.0, 0.0, 0.0, 0.0] }));
            let u_weather = make_uniform_buf(device, "r3d.cloud_u_weather", u_size);
            queue.write_buffer(&u_weather, 0, bytemuck::bytes_of(&CloudBakeUniform { dims: [CLOUD_MAP_DIM, CLOUD_MAP_DIM, 1, 0], params: [0.40, 1.0, 0.0, 0.0] }));
            let u_cirrus = make_uniform_buf(device, "r3d.cloud_u_cirrus", u_size);
            queue.write_buffer(&u_cirrus, 0, bytemuck::bytes_of(&CloudBakeUniform { dims: [CLOUD_MAP_DIM, CLOUD_MAP_DIM, 1, 0], params: [1.0, 0.0, 0.0, 0.0] }));

            let make_bg = |label: &str, u: &wgpu::Buffer, v3: &wgpu::TextureView, v2: &wgpu::TextureView| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(label), layout: &self.cloud_bake_bgl,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: u.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(v3) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(v2) },
                    ],
                })
            };
            let bg_billow = make_bg("r3d.cloud_bg_billow", &u_billow, &self.cloud_billow3d_view, &self.cloud_weather2d_view);
            let bg_detail = make_bg("r3d.cloud_bg_detail", &u_detail, &self.cloud_detail3d_view, &self.cloud_cirrus2d_view);
            let bg_weather = make_bg("r3d.cloud_bg_weather", &u_weather, &self.cloud_billow3d_view, &self.cloud_weather2d_view);
            let bg_cirrus = make_bg("r3d.cloud_bg_cirrus", &u_cirrus, &self.cloud_detail3d_view, &self.cloud_cirrus2d_view);

            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.cloud_atlas_bake"), timestamp_writes: None });
            cpass.set_pipeline(&self.cloud_bake_billow_pipeline);
            cpass.set_bind_group(0, &bg_billow, &[]);
            cpass.dispatch_workgroups((CLOUD_BILLOW_DIM + 3) / 4, (CLOUD_BILLOW_DIM + 3) / 4, (CLOUD_BILLOW_DIM + 3) / 4);
            cpass.set_pipeline(&self.cloud_bake_detail_pipeline);
            cpass.set_bind_group(0, &bg_detail, &[]);
            cpass.dispatch_workgroups((CLOUD_DETAIL_DIM + 3) / 4, (CLOUD_DETAIL_DIM + 3) / 4, (CLOUD_DETAIL_DIM + 3) / 4);
            cpass.set_pipeline(&self.cloud_bake_weather_pipeline);
            cpass.set_bind_group(0, &bg_weather, &[]);
            cpass.dispatch_workgroups((CLOUD_MAP_DIM + 7) / 8, (CLOUD_MAP_DIM + 7) / 8, 1);
            cpass.set_pipeline(&self.cloud_bake_cirrus_pipeline);
            cpass.set_bind_group(0, &bg_cirrus, &[]);
            cpass.dispatch_workgroups((CLOUD_MAP_DIM + 7) / 8, (CLOUD_MAP_DIM + 7) / 8, 1);
        }

        // Wave 2: 64-section groupshared beam-skipping quarter-res Halton cloud march + temporal resolve
        // Skipped completely at night/twilight (`day_factor <= 0.05`) so starfield/Milky Way frames pay zero cloud cost!
        {
            let day_factor = ((l.sun_intensity - 1.2) / 1.6).clamp(0.0, 1.0);
            if day_factor > 0.05 {
            let cloud_u = CloudTemporalUniformGpu {
                inv_view_proj: unjittered_inv_vp_arr,
                prev_view_proj: prev_vp_arr,
                cam_pos_time: [camera.position_x as f32, camera.position_y as f32, camera.position_z as f32, time_seconds],
                sun_dir_intensity: [ibl.sun_direction.x, ibl.sun_direction.y, ibl.sun_direction.z, l.sun_intensity],
                sun_color_day: [ibl.sun_color.x, ibl.sun_color.y, ibl.sun_color.z, day_factor],
                fog_color_density: [plan.alpine_fog_red as f32, plan.alpine_fog_green as f32, plan.alpine_fog_blue as f32, l.fog_density],
                dims_frame: [
                    cloud_t_plan.render_width as u32,
                    cloud_t_plan.render_height as u32,
                    cloud_t_plan.render_width as u32,
                    cloud_t_plan.render_height as u32,
                ],
                temporal_params: [
                    frame_idx as f32,
                    (cloud_t_plan.temporal_blend_alpha as f32).min(0.76),
                    cloud_t_plan.reset_flag as f32,
                    cloud_t_plan.sub_frame_phase as f32,
                ],
            };
            queue.write_buffer(&self.cloud_temporal_uniform_buf, 0, bytemuck::bytes_of(&cloud_u));
            let bg_march = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("r3d.cloud_march_bg"),
                layout: &self.cloud_temporal_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.cloud_temporal_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.cloud_billow3d_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.cloud_detail3d_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.cloud_weather2d_view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.cloud_cirrus2d_view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.env_sampler) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&targets.cloud_resolved_views[cloud_read_idx]) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&targets.cloud_resolved_views[cloud_read_idx]) },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&targets.cloud_quarter_view) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&targets.cloud_resolved_views[cloud_write_idx]) },
                ],
            });
            let bg_resolve = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("r3d.cloud_resolve_bg"),
                layout: &self.cloud_temporal_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.cloud_temporal_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.cloud_billow3d_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.cloud_detail3d_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.cloud_weather2d_view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.cloud_cirrus2d_view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.clamp_sampler) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&targets.cloud_quarter_view) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&targets.cloud_resolved_views[cloud_read_idx]) },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&targets.far_forest_color_view) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&targets.cloud_resolved_views[cloud_write_idx]) },
                ],
            });
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.cloud_march_quarter"), timestamp_writes: None });
                cpass.set_pipeline(&self.cloud_march_quarter_pipeline);
                cpass.set_bind_group(0, &bg_march, &[]);
                cpass.dispatch_workgroups(cloud_t_plan.resolve_workgroup_x as u32, cloud_t_plan.resolve_workgroup_y as u32, 1);
            }
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.cloud_temporal_resolve"), timestamp_writes: None });
                cpass.set_pipeline(&self.cloud_temporal_resolve_pipeline);
                cpass.set_bind_group(0, &bg_resolve, &[]);
                cpass.dispatch_workgroups(cloud_t_plan.resolve_workgroup_x as u32, cloud_t_plan.resolve_workgroup_y as u32, 1);
            }
            }
        }

        if !self.impostor_atlases.1.swap(true, Ordering::AcqRel) {
            bake_species_atlases_and_forest(
                device, queue, encoder,
                &self.impostor_bake_bgl, &self.impostor_bake_pipeline,
                &self.atlas_mipgen_bgl, &self.atlas_mipgen_pipeline,
                &self.impostor_atlases.0,
                &self.forest_gen_bgl, &self.forest_gen_pipeline, &self.forest_gen_uniform_buf,
                &self.forest_all_buf, &self.forest_species_metrics, scene,
            );
        }

        // SmartImposter 2.5D 8 m Canopy Shadow Grid + SGGX sky light (rebaked only on startup or sun move > 0.015 rad)
        {
            let cur_sun = [frame_uniform.sun_direction[0], frame_uniform.sun_direction[1], frame_uniform.sun_direction[2]];
            let mut cached = self.forest_shadow_sun.lock().unwrap();
            let needs_rebake = match *cached {
                None => true,
                Some(prev) => {
                    let dot = prev[0] * cur_sun[0] + prev[1] * cur_sun[1] + prev[2] * cur_sun[2];
                    dot < 0.99985
                }
            };
            if needs_rebake {
                *cached = Some(cur_sun);
                let mp = scene.massif_params;
                let shadow_u = ForestShadowUniform {
                    grid_origin_span: [0.0, 0.0, FOREST_SHADOW_SPAN_M, FOREST_SHADOW_GRID_DIM as f32],
                    sun_dir_enabled: [cur_sun[0], cur_sun[1], cur_sun[2], if frame_uniform.sun_direction[3] > 0.5 { 1.0 } else { 0.0 }],
                    counts: [FOREST_TOTAL_TREES, FOREST_SHADOW_GRID_DIM, FOREST_SHADOW_GRID_DIM, 0],
                    canopy_params: [1.0, 0.65, mp[4], mp[5]],
                };
                queue.write_buffer(&self.forest_shadow_uniform_buf, 0, bytemuck::bytes_of(&shadow_u));
                let shadow_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("r3d.forest_shadow_bg"),
                    layout: &self.forest_shadow_bgl,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: self.forest_shadow_uniform_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: self.forest_all_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: self.forest_canopy_cells_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&scene.massif_dem_view) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.forest_shadow_view) },
                    ],
                });
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.forest_shadow_grid"), timestamp_writes: None });
                cpass.set_pipeline(&self.forest_shadow_clear_pipeline);
                cpass.set_bind_group(0, &shadow_bg, &[]);
                cpass.dispatch_workgroups((FOREST_SHADOW_GRID_DIM + 7) / 8, (FOREST_SHADOW_GRID_DIM + 7) / 8, 1);
                cpass.set_pipeline(&self.forest_shadow_splat_pipeline);
                cpass.set_bind_group(0, &shadow_bg, &[]);
                cpass.dispatch_workgroups((FOREST_TOTAL_TREES + 255) / 256, 1, 1);
                cpass.set_pipeline(&self.forest_shadow_march_pipeline);
                cpass.set_bind_group(0, &shadow_bg, &[]);
                cpass.dispatch_workgroups((FOREST_SHADOW_GRID_DIM + 7) / 8, (FOREST_SHADOW_GRID_DIM + 7) / 8, 1);
            }
        }

        // Per-frame GPU frustum + projected-pixel indirect cull + land-anywhere near-3D glTF promotion (< 0.4 ms)
        let sp_assets = forest_species_asset_indices(scene.assets.len());
        {
            let reset_args = [DrawIndirectArgs { vertex_count: 6, instance_count: 0, first_vertex: 0, first_instance: 0 }; FOREST_BUCKET_COUNT];
            queue.write_buffer(&self.forest_indirect_buf, 0, bytemuck::cast_slice(&reset_args));
            let mut near_reset = [DrawIndexedIndirectArgs { index_count: 0, instance_count: 0, first_index: 0, base_vertex: 0, first_instance: 0 }; IMPOSTOR_SPECIES_COUNT * FOREST_MAX_PRIMS_PER_SPECIES];
            if !scene.assets.is_empty() {
                for sp in 0..IMPOSTOR_SPECIES_COUNT {
                    let asset = &scene.assets[sp_assets[sp]];
                    let (ps, pe) = asset.mesh_primitive_ranges.first().copied().unwrap_or((0, asset.primitives.len()));
                    for (slot, prim_idx) in (ps..pe).take(FOREST_MAX_PRIMS_PER_SPECIES).enumerate() {
                        let is_fol = asset.materials[asset.primitives[prim_idx].material_index].is_alpha_masked;
                        let (io, ic) = asset.primitives[prim_idx].lod_ranges[if is_fol { 1 } else { 0 }];
                        near_reset[sp * FOREST_MAX_PRIMS_PER_SPECIES + slot] = DrawIndexedIndirectArgs { index_count: ic, instance_count: 0, first_index: io, base_vertex: 0, first_instance: 0 };
                    }
                }
            }
            queue.write_buffer(&self.forest_near3d_indirect_buf, 0, bytemuck::cast_slice(&near_reset));

            let fp = crate::extract_world_frustum_planes(&plan.view_projection);
            let fp_ref = fp.borrow();
            let plane = |i: usize| -> [f32; 4] {
                let o = i * 4;
                if o + 3 < fp_ref.len() { [fp_ref[o] as f32, fp_ref[o + 1] as f32, fp_ref[o + 2] as f32, fp_ref[o + 3] as f32] } else { [0.0, 1.0, 0.0, 1.0e6] }
            };
            let focal_px = (targets.render_height.max(1) as f32) / (2.0 * (camera.field_of_view_degrees.to_radians() as f32 * 0.5).tan().max(0.01));
            let (native_h, native_min_y) = *self.forest_species_metrics.lock().unwrap();
            let mp = scene.massif_params;
            let (dw, dh) = scene.massif_dem_dims;
            let cull_u = ForestCullUniform {
                cam_pos_focal: [camera.position_x as f32, camera.position_y as f32, camera.position_z as f32, focal_px],
                frustum_0: plane(0), frustum_1: plane(1), frustum_2: plane(2),
                frustum_3: plane(3), frustum_4: plane(4), frustum_5: plane(5),
                dist_and_pixels: [66.0, 8800.0, 2.8, 55.5],
                species_native_heights: native_h,
                species_native_min_y: native_min_y,
                massif_center_span: [mp[0], mp[1], mp[2], mp[3]],
                massif_elev_dem: [mp[4], mp[5], dw as f32, dh as f32],
                counts: [FOREST_TOTAL_TREES, FOREST_MAX_VISIBLE_PER_BUCKET, FOREST_MAX_NEAR_3D_PER_SPECIES, 0],
            };
            queue.write_buffer(&self.forest_cull_uniform_buf, 0, bytemuck::bytes_of(&cull_u));
            let forest_cull_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("r3d.forest_cull_bg"),
                layout: &self.forest_cull_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.forest_cull_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: self.forest_all_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: self.forest_visible_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: self.forest_indirect_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: self.forest_near3d_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 5, resource: self.forest_near3d_indirect_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&scene.massif_dem_view) },
                ],
            });
            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.forest_cull_1m"), timestamp_writes: None });
            cpass.set_pipeline(&self.forest_cull_pipeline);
            cpass.set_bind_group(0, &forest_cull_bg, &[]);
            cpass.dispatch_workgroups((FOREST_TOTAL_TREES + 63) / 64, 1, 1);
            cpass.set_pipeline(&self.forest_finalize_pipeline);
            cpass.dispatch_workgroups(1, 1, 1);
        }

        // Pure-Fate 5-tier 60 FPS steady-state LOD budget, frustum/impostor culling, and indirect draw batching
        let tan_hf = (camera.field_of_view_degrees.to_radians() * 0.5).tan();
        let vh = targets.render_height.max(1) as f64;
        let (cx, cy, cz) = (camera.position_x, camera.position_y, camera.position_z);
        let total_scene_instances: i64 = scene.batches.iter().map(|b| b.sphere_r.len() as i64).sum();
        let budget = crate::host_compute_steady_state_lod_budget(vh, 16.67, total_scene_instances, total_scene_instances >= 400);
        let mut main_lod_ranges: Vec<[(u32, u32); 5]> = Vec::with_capacity(scene.batches.len());
        let (mut c0_counts, mut c1_counts) = (Vec::with_capacity(scene.batches.len()), Vec::with_capacity(scene.batches.len()));
        let (mut bx, mut by, mut bz) = (Vec::with_capacity(scene.batches.len()), Vec::with_capacity(scene.batches.len()), Vec::with_capacity(scene.batches.len()));
        let mut tmp_inst: Vec<InstanceRaw> = Vec::new();
        let (mut fol_flags, mut gcov_flags): (Vec<bool>, Vec<bool>) = (Vec::new(), Vec::new());
        for batch in &scene.batches {
            bx.push(batch.batch_center.x as f64); by.push(batch.batch_center.y as f64); bz.push(batch.batch_center.z as f64);
            if batch.sphere_r.is_empty() {
                main_lod_ranges.push([(0, 0); 5]);
                c0_counts.push(0);
                c1_counts.push(0);
                continue;
            }
            let prim = &scene.assets[batch.asset_index].primitives[batch.primitive_index];
            let is_fol = scene.assets[batch.asset_index].materials[prim.material_index].is_alpha_masked;
            fol_flags.clear();
            fol_flags.resize(batch.sphere_r.len(), is_fol);
            gcov_flags.clear();
            gcov_flags.extend(batch.sphere_r.iter().map(|&r| r < 1.25));
            let codes = crate::host_cull_world_octahedral_60fps(
                &plan.view_projection, cx, cy, cz, tan_hf, vh,
                &batch.sphere_cx, &batch.sphere_cy, &batch.sphere_cz, &batch.sphere_r,
                &fol_flags, &gcov_flags,
                budget.lod0_maximum_distance, budget.lod1_maximum_distance, budget.lod2_maximum_distance,
                budget.impostor_distance, budget.maximum_distance, budget.minimum_pixels,
            );
            tmp_inst.clear();
            let mut ranges = [(0u32, 0u32); 5];
            let ext = prim.max_bounds - prim.min_bounds;
            for lod in 0..5usize {
                let start = tmp_inst.len() as u32;
                for (idx, &code) in codes.borrow().iter().enumerate() {
                    if code != lod as i64 { continue; }
                    if lod == 4 && is_fol {
                        let mut imp = batch.instances[idx];
                        let len3 = |c: [f32; 4]| (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
                        let (r, h) = ((0.5 * (ext.x * len3(imp.model_col_0)).max(ext.z * len3(imp.model_col_2))).max(0.5), (ext.y * len3(imp.model_col_1)).max(0.5));
                        let (yaw, tint) = ((-imp.model_col_0[2]).atan2(imp.model_col_0[0]), ((imp.instance_tint[0] + imp.instance_tint[1] + imp.instance_tint[2]) / 3.0).max(0.15));
                        imp.model_col_0 = [batch.sphere_cx[idx] as f32, batch.sphere_cy[idx] as f32 - 0.5 * h, batch.sphere_cz[idx] as f32, r];
                        imp.model_col_1 = [h, yaw, tint, (idx as f32) * 1.37];
                        tmp_inst.push(imp);
                    } else { tmp_inst.push(batch.instances[idx]); }
                }
                ranges[lod] = (start, tmp_inst.len() as u32);
            }
            if !tmp_inst.is_empty() { queue.write_buffer(&batch.instance_buffer, 0, bytemuck::cast_slice(&tmp_inst)); }
            main_lod_ranges.push(ranges);

            // World-locked 4m-quantized light-frustum culling for Cascade 0 (cached across stationary/rotating frames!)
            if refresh_c0 {
                let vis0 = crate::cull_shadow_cascade_instances(
                    &c0_cols_vec, anchor_x, 2.0, anchor_z, 74.0, 0.55,
                    &batch.sphere_cx, &batch.sphere_cy, &batch.sphere_cz, &batch.sphere_r,
                );
                tmp_inst.clear();
                for (idx, &v) in vis0.iter().enumerate() { if v != 0 { tmp_inst.push(batch.instances[idx]); } }
                if !tmp_inst.is_empty() { queue.write_buffer(&batch.shadow_c0_buffer, 0, bytemuck::cast_slice(&tmp_inst)); }
                c0_counts.push(tmp_inst.len() as u32);
            } else { c0_counts.push(0); }

            if refresh_c1 && scene.asset_cast_far_shadow.get(batch.asset_index).copied().unwrap_or(false) {
                let vis1 = crate::cull_shadow_cascade_instances(&*c1_cols, 0.0, 4.0, -24.0, 190.0, 0.85, &batch.sphere_cx, &batch.sphere_cy, &batch.sphere_cz, &batch.sphere_r);
                tmp_inst.clear();
                for (idx, &v) in vis1.iter().enumerate() { if v != 0 { tmp_inst.push(batch.instances[idx]); } }
                if !tmp_inst.is_empty() { queue.write_buffer(&batch.shadow_c1_buffer, 0, bytemuck::cast_slice(&tmp_inst)); }
                c1_counts.push(tmp_inst.len() as u32);
            } else { c1_counts.push(0); }
        }
        let sorted_order: Vec<usize> = crate::host_sort_batches_front_to_back(cx, cy, cz, &bx, &by, &bz).borrow().iter().map(|&i| i as usize).collect();

        // Compact non-empty opaque, foliage, and octahedral impostor draws via pure-Fate indirect draw planner
        let (mut cand_batch, mut cand_lod, mut cand_io, mut cand_ic, mut cand_first, mut cand_count, mut cand_imp) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for pass_masked in [false, true] {
            let max_lod = if pass_masked { 4usize } else { 5usize };
            for &bi in &sorted_order {
                let batch = &scene.batches[bi];
                let asset = &scene.assets[batch.asset_index];
                let primitive = &asset.primitives[batch.primitive_index];
                let material = &asset.materials[primitive.material_index];
                if material.is_alpha_masked != pass_masked { continue; }
                let lods = main_lod_ranges[bi];
                for lod in 0..max_lod {
                    let (s, e) = lods[lod];
                    let (io, ic) = primitive.lod_ranges[lod];
                    if s < e && ic > 0 {
                        cand_batch.push(bi as i64);
                        cand_lod.push(lod as i64);
                        cand_io.push(io as i64);
                        cand_ic.push(ic as i64);
                        cand_first.push(s as i64);
                        cand_count.push((e - s) as i64);
                        cand_imp.push(false);
                    }
                }
            }
        }
        for &bi in &sorted_order {
            let batch = &scene.batches[bi];
            let asset = &scene.assets[batch.asset_index];
            let material = &asset.materials[asset.primitives[batch.primitive_index].material_index];
            let (s, e) = main_lod_ranges[bi][4];
            if s < e && material.is_alpha_masked {
                cand_batch.push(bi as i64);
                cand_lod.push(4);
                cand_io.push(0);
                cand_ic.push(6);
                cand_first.push(s as i64);
                cand_count.push((e - s) as i64);
                cand_imp.push(true);
            }
        }
        let indirect_plan = crate::host_build_indirect_draw_commands(
            &cand_batch, &cand_lod, &cand_io, &cand_ic, &cand_first, &cand_count, &cand_imp, budget.triangle_budget,
        );
        let indirect_commands = indirect_plan.commands.to_cloned_vec();

        // GPU indirect meshlet visibility pass helper (`cs_meshlet_cull` / `MESHLET_CULL_WGSL`)
        // stays compiled and ready via `dispatch_meshlet_cull` without paying a redundant
        // Metal compute-to-render barrier before indirect meshlet draws replace CPU LOD ranges.
        let _ = (&self.meshlet_cull_pipeline, &self.meshlet_cull_bgl, &self.meshlet_cull_uniform_buf, &self.meshlet_cull_instance_buf, &self.meshlet_cull_visible_buf, &self.meshlet_cull_indirect_buf);

        // Pass 1 & 2: World-locked 4m-cached 2048x2048 near shadow cascade + static far shadow cascade (LOD2)
        for cascade_index in 0..2 {
            if cascade_index == 0 && !refresh_c0 { continue; }
            if cascade_index == 1 && !refresh_c1 { continue; }
            let mut shadow_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(if cascade_index == 0 { "rdg.shadow_cascade_0" } else { "rdg.shadow_cascade_1" }),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.shadow_cascade_views[cascade_index],
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            shadow_pass.set_bind_group(0, &self.shadow_frame_bg, &[]);
            shadow_pass.set_bind_group(2, &self.cascade_bind_groups[cascade_index], &[]);
            let shadow_lod = if cascade_index == 0 { 2usize } else { 2usize };
            for (bi, batch) in scene.batches.iter().enumerate() {
                let count = if cascade_index == 0 { c0_counts[bi] } else { c1_counts[bi] };
                if count == 0 { continue; }
                let asset = &scene.assets[batch.asset_index];
                let primitive = &asset.primitives[batch.primitive_index];
                let material = &asset.materials[primitive.material_index];
                let (idx_off, idx_cnt) = primitive.lod_ranges[shadow_lod];
                if idx_cnt == 0 { continue; }
                shadow_pass.set_pipeline(if material.is_alpha_masked { &self.shadow_alpha_pipeline } else { &self.shadow_opaque_pipeline });
                shadow_pass.set_bind_group(1, &material.bind_group, &[]);
                shadow_pass.set_vertex_buffer(0, primitive.vertex_buffer.slice(..));
                shadow_pass.set_vertex_buffer(1, if cascade_index == 0 { batch.shadow_c0_buffer.slice(..) } else { batch.shadow_c1_buffer.slice(..) });
                shadow_pass.set_index_buffer(primitive.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                shadow_pass.draw_indexed(idx_off..idx_off + idx_cnt, 0, 0..count);
            }
        }

        // Pass 3A: Main 1x HDR Opaque Scene + Sky pass (stores depth + color for true depth-refracted water)
        {
            let mut main_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rdg.hdr_scene_opaque"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.hdr_resolve_view, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.05, g: 0.07, b: 0.09, a: 1.0 }), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });

            main_pass.set_bind_group(0, &frame_bg, &[]);
            main_pass.set_pipeline(&self.scene_opaque_pipeline);
            main_pass.set_bind_group(1, &scene.terrain_material.bind_group, &[]);
            main_pass.set_vertex_buffer(0, scene.terrain_primitive.vertex_buffer.slice(..));
            main_pass.set_vertex_buffer(1, scene.terrain_instance_buffer.slice(..));
            main_pass.set_index_buffer(scene.terrain_primitive.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            main_pass.draw_indexed(0..scene.terrain_primitive.index_count, 0, 0..1);

            main_pass.set_bind_group(1, &scene.valley_skirt_material.bind_group, &[]);
            main_pass.set_vertex_buffer(0, scene.valley_skirt_primitive.vertex_buffer.slice(..));
            main_pass.set_vertex_buffer(1, scene.terrain_instance_buffer.slice(..));
            main_pass.set_index_buffer(scene.valley_skirt_primitive.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            main_pass.draw_indexed(0..scene.valley_skirt_primitive.index_count, 0, 0..1);

            if let (Some(massif_prim), Some(massif_mat)) = (&scene.massif_primitive, &scene.massif_material) {
                main_pass.set_bind_group(1, &massif_mat.bind_group, &[]);
                main_pass.set_vertex_buffer(0, massif_prim.vertex_buffer.slice(..));
                main_pass.set_vertex_buffer(1, scene.terrain_instance_buffer.slice(..));
                main_pass.set_index_buffer(massif_prim.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                main_pass.draw_indexed(0..massif_prim.index_count, 0, 0..1);
            }

            // Compacted opaque, foliage (LOD0..3), and octahedral impostor (LOD4) draw stream
            let mut active_mode: u8 = 0; // 0 = opaque, 1 = foliage, 2 = impostor
            let mut bound_batch: Option<usize> = None;
            let mut last_species: Option<usize> = None;
            for cmd in &indirect_commands {
                let bi = cmd.batch_index as usize;
                let batch = &scene.batches[bi];
                let asset = &scene.assets[batch.asset_index];
                let primitive = &asset.primitives[batch.primitive_index];
                let material = &asset.materials[primitive.material_index];
                let first_inst = cmd.first_instance as u32;
                let end_inst = first_inst + (cmd.instance_count as u32);
                if cmd.is_impostor {
                    if active_mode != 2 {
                        main_pass.set_pipeline(&self.impostor_pipeline);
                        main_pass.set_bind_group(0, &self.impostor_frame_bg, &[]);
                        active_mode = 2;
                        bound_batch = None;
                    }
                    let sp = impostor_species_index(&material.name, batch.asset_index);
                    if last_species != Some(sp) {
                        main_pass.set_bind_group(1, &self.impostor_species_bgs[sp], &[]);
                        last_species = Some(sp);
                    }
                    if bound_batch != Some(bi) {
                        main_pass.set_vertex_buffer(0, batch.instance_buffer.slice(..));
                        bound_batch = Some(bi);
                    }
                    main_pass.draw(0..6, first_inst..end_inst);
                } else {
                    let target_mode = if material.is_alpha_masked { 1u8 } else { 0u8 };
                    if active_mode != target_mode {
                        main_pass.set_pipeline(if target_mode == 1 { &self.scene_foliage_pipeline } else { &self.scene_opaque_pipeline });
                        active_mode = target_mode;
                        bound_batch = None;
                    }
                    if bound_batch != Some(bi) {
                        main_pass.set_bind_group(1, &material.bind_group, &[]);
                        main_pass.set_vertex_buffer(0, primitive.vertex_buffer.slice(..));
                        main_pass.set_vertex_buffer(1, batch.instance_buffer.slice(..));
                        main_pass.set_index_buffer(primitive.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                        bound_batch = Some(bi);
                    }
                    let io = cmd.first_index as u32;
                    let ic = cmd.index_count as u32;
                    main_pass.draw_indexed(io..io + ic, 0, first_inst..end_inst);
                }
            }

            // Land-anywhere GPU-promoted near-3D scanned glTF trees (0..74 m anywhere in the 9 km valley!)
            if !scene.assets.is_empty() {
                main_pass.set_bind_group(0, &frame_bg, &[]);
                let sp_near_bytes = (FOREST_MAX_NEAR_3D_PER_SPECIES as u64) * (std::mem::size_of::<InstanceRaw>() as u64);
                let arg_stride = std::mem::size_of::<DrawIndexedIndirectArgs>() as u64;
                for sp in 0..IMPOSTOR_SPECIES_COUNT {
                    let asset = &scene.assets[sp_assets[sp]];
                    let (ps, pe) = asset.mesh_primitive_ranges.first().copied().unwrap_or((0, asset.primitives.len()));
                    let inst_start = (sp as u64) * sp_near_bytes;
                    let inst_end = inst_start + sp_near_bytes;
                    for (slot, prim_idx) in (ps..pe).take(FOREST_MAX_PRIMS_PER_SPECIES).enumerate() {
                        let primitive = &asset.primitives[prim_idx];
                        let material = &asset.materials[primitive.material_index];
                        main_pass.set_pipeline(if material.is_alpha_masked { &self.scene_foliage_pipeline } else { &self.scene_opaque_pipeline });
                        main_pass.set_bind_group(1, &material.bind_group, &[]);
                        main_pass.set_vertex_buffer(0, primitive.vertex_buffer.slice(..));
                        main_pass.set_vertex_buffer(1, self.forest_near3d_buf.slice(inst_start..inst_end));
                        main_pass.set_index_buffer(primitive.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                        let indirect_off = ((sp * FOREST_MAX_PRIMS_PER_SPECIES + slot) as u64) * arg_stride;
                        main_pass.draw_indexed_indirect(&self.forest_near3d_indirect_buf, indirect_off);
                    }
                }
            }

            // GPU-driven 1,048,576-tree octahedral forest drawn front-to-back in 2 distance bands
            // (58..520 m first, 520..8800 m second) for Metal hardware Early-Z overdraw rejection!
            main_pass.set_pipeline(&self.forest_impostor_pipeline);
            main_pass.set_bind_group(0, &self.impostor_frame_bg, &[]);
            let bucket_bytes = (FOREST_MAX_VISIBLE_PER_BUCKET as u64) * (std::mem::size_of::<ForestTreeGpu>() as u64);
            let draw_arg_bytes = std::mem::size_of::<DrawIndirectArgs>() as u64;
            for band in 0..FOREST_DISTANCE_BANDS {
                for sp in 0..IMPOSTOR_SPECIES_COUNT {
                    let bucket = sp * FOREST_DISTANCE_BANDS + band;
                    let start = (bucket as u64) * bucket_bytes;
                    main_pass.set_bind_group(1, &self.impostor_species_bgs[sp], &[]);
                    main_pass.set_vertex_buffer(0, self.forest_visible_buf.slice(start..start + bucket_bytes));
                    main_pass.draw_indirect(&self.forest_indirect_buf, (bucket as u64) * draw_arg_bytes);
                }
            }

            // HDR Equirectangular Sky Dome + volumetric Cascade clouds (rendered where depth == 1.0)
            main_pass.set_pipeline(&self.sky_pipeline);
            main_pass.set_bind_group(0, &sky_bg, &[]);
            main_pass.draw(0..3, 0..1);
        }

        // Snapshot opaque HDR color + Depth32Float (< 0.1 ms GPU blit) for depth-guarded water refraction & contact foam
        let copy_extent = wgpu::Extent3d { width: targets.render_width, height: targets.render_height, depth_or_array_layers: 1 };
        encoder.copy_texture_to_texture(
            targets.hdr_resolve_texture.as_image_copy(),
            targets.scene_color_copy_texture.as_image_copy(),
            copy_extent,
        );
        encoder.copy_texture_to_texture(
            targets.depth_texture.as_image_copy(),
            targets.scene_depth_copy_texture.as_image_copy(),
            copy_extent,
        );

        // Pass 3B: Depth-refracted physical water + volumetric campfire flames over opaque HDR scene
        {
            let mut trans_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rdg.hdr_scene_water_and_fire"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.hdr_resolve_view, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });

            // Depth-guarded Snell-refracted physical flowing water pass (reveals real submerged cobbles & boulders!)
            if let (Some(water_prim), Some(water_mat)) =
                (&scene.water_primitive, &scene.water_material)
            {
                trans_pass.set_pipeline(&self.scene_water_pipeline);
                trans_pass.set_bind_group(0, &frame_bg, &[]);
                trans_pass.set_bind_group(1, &water_mat.bind_group, &[]);
                trans_pass.set_vertex_buffer(0, water_prim.vertex_buffer.slice(..));
                trans_pass.set_vertex_buffer(1, scene.terrain_instance_buffer.slice(..));
                trans_pass.set_index_buffer(
                    water_prim.index_buffer.slice(..),
                    wgpu::IndexFormat::Uint32,
                );
                trans_pass.draw_indexed(0..water_prim.index_count, 0, 0..1);
            }

            // Additive HDR volumetric campfire flames, glowing embers, and rising sparks
            if let (Some(cf_prim), Some(cf_mat)) =
                (&scene.campfire_primitive, &scene.campfire_material)
            {
                trans_pass.set_pipeline(&self.scene_emissive_pipeline);
                trans_pass.set_bind_group(0, &frame_bg, &[]);
                trans_pass.set_bind_group(1, &cf_mat.bind_group, &[]);
                trans_pass.set_vertex_buffer(0, cf_prim.vertex_buffer.slice(..));
                trans_pass.set_vertex_buffer(1, scene.terrain_instance_buffer.slice(..));
                trans_pass.set_index_buffer(
                    cf_prim.index_buffer.slice(..),
                    wgpu::IndexFormat::Uint32,
                );
                trans_pass.draw_indexed(0..cf_prim.index_count, 0, 0..1);
            }
        }

        // Wave 2 Post-Opaque Compute Passes:
        // 1) SmartImposter 8-byte atomic far-forest micro-splats (depth-tested against opaque scene)
        // 2) RaySynapse 4x4 dual-surface Light Points + 12x12 LDS tile decode
        // 3) Halton-2,3 jittered TAA resolve + closest-depth velocity + YCoCg variance clamp
        {
            let day_factor = ((l.sun_intensity - 1.2) / 1.6).clamp(0.0, 1.0);
            let focal_px = (targets.render_height.max(1) as f32) / (2.0 * (camera.field_of_view_degrees.to_radians() as f32 * 0.5).tan().max(0.01));
            let far_domain = crate::plan_far_forest_tile_domain(FOREST_TOTAL_TREES as i64);
            let far_u = FarPointsUniformGpu {
                view_proj: jittered_vp_arr,
                cam_pos_focal: [camera.position_x as f32, camera.position_y as f32, camera.position_z as f32, focal_px],
                viewport_params: [targets.render_width as f32, targets.render_height as f32, 9200.0, 3.8],
                sun_dir_intensity: [ibl.sun_direction.x, ibl.sun_direction.y, ibl.sun_direction.z, l.sun_intensity],
                sun_color_day: [ibl.sun_color.x, ibl.sun_color.y, ibl.sun_color.z, day_factor],
                fog_color_density: [plan.alpine_fog_red as f32, plan.alpine_fog_green as f32, plan.alpine_fog_blue as f32, l.fog_density],
                tile_grid: [
                    far_domain.origin_x as f32,
                    far_domain.origin_z as f32,
                    far_domain.span as f32,
                    far_domain.tile_count as f32,
                ],
                counts: [FOREST_TOTAL_TREES, far_domain.tile_count as u32, targets.render_width, targets.render_height],
            };
            queue.write_buffer(&self.far_points_uniform_buf, 0, bytemuck::bytes_of(&far_u));
            let far_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("r3d.far_points_bg"),
                layout: &self.far_points_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.far_points_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: self.forest_all_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: self.far_points_records_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: self.far_points_tiles_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: targets.far_forest_depth_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 5, resource: targets.far_forest_winner_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&targets.far_forest_color_view) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_copy_view) },
                ],
            });
            if !self.far_points_packed.swap(true, Ordering::AcqRel) {
                let tile_raw = [FarTileInfoGpu {
                    base_index: 0,
                    tree_count: far_domain.tree_count as u32,
                    origin_x: far_domain.origin_x as f32,
                    origin_z: far_domain.origin_z as f32,
                    y_base: far_domain.base_y as f32,
                    y_scale: far_domain.elevation_scale as f32,
                    far_min_dist: far_domain.far_minimum_distance as f32,
                    max_radius: far_domain.maximum_radius as f32,
                }];
                queue.write_buffer(&self.far_points_tiles_buf, 0, bytemuck::cast_slice(&tile_raw));
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.far_pack"), timestamp_writes: None });
                cpass.set_pipeline(&self.far_points_pack_pipeline);
                cpass.set_bind_group(0, &far_bg, &[]);
                cpass.dispatch_workgroups(far_domain.pack_workgroup_x as u32, 1, 1);
            }
            encoder.clear_buffer(&targets.far_forest_depth_buf, 0, None);
            encoder.clear_buffer(&targets.far_forest_winner_buf, 0, None);
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.far_splat_and_resolve"), timestamp_writes: None });
                cpass.set_pipeline(&self.far_points_splat_depth_pipeline);
                cpass.set_bind_group(0, &far_bg, &[]);
                cpass.dispatch_workgroups(far_domain.splat_workgroup_x as u32, 1, 1);
                cpass.set_pipeline(&self.far_points_splat_id_pipeline);
                cpass.dispatch_workgroups(far_domain.splat_workgroup_x as u32, 1, 1);
                cpass.set_pipeline(&self.far_points_resolve_pipeline);
                cpass.dispatch_workgroups((targets.render_width + 7) / 8, (targets.render_height + 7) / 8, 1);
            }

            // RaySynapse 4x4 dual-surface Light Points + 12x12 LDS tile decode
            let lp_u = LightPointsUniformGpu {
                inv_view_proj: inv_jittered_vp_arr,
                cam_pos_time: [camera.position_x as f32, camera.position_y as f32, camera.position_z as f32, time_seconds],
                sun_dir_day: [ibl.sun_direction.x, ibl.sun_direction.y, ibl.sun_direction.z, day_factor],
                viewport_dims: [
                    lp_plan.render_width as u32,
                    lp_plan.render_height as u32,
                    lp_plan.grid_width as u32,
                    lp_plan.grid_height as u32,
                ],
            };
            queue.write_buffer(&self.light_points_uniform_buf, 0, bytemuck::bytes_of(&lp_u));
            let lp_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("r3d.light_points_bg"),
                layout: &self.light_points_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.light_points_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_copy_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: targets.light_points_records_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.scene_color_copy_view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&targets.light_points_view) },
                ],
            });
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.light_points_4x4"), timestamp_writes: None });
                cpass.set_pipeline(&self.light_points_place_pipeline);
                cpass.set_bind_group(0, &lp_bg, &[]);
                cpass.dispatch_workgroups(lp_plan.place_workgroup_x as u32, lp_plan.place_workgroup_y as u32, 1);
                cpass.set_pipeline(&self.light_points_smooth_pipeline);
                cpass.dispatch_workgroups(lp_plan.smooth_workgroup_x as u32, lp_plan.smooth_workgroup_y as u32, 1);
                cpass.set_pipeline(&self.light_points_resolve_pipeline);
                cpass.dispatch_workgroups(lp_plan.resolve_workgroup_x as u32, lp_plan.resolve_workgroup_y as u32, 1);
            }

            // Wave 3 Pass A: Bend Studio single-dispatch screen-space contact shadows (sun + campfire)
            let sun_enabled_w3 = l.sun_intensity > 0.15 && ibl.sun_direction.y > 0.02;
            let cs_plan = crate::plan_contact_shadows(
                targets.render_width as i64,
                targets.render_height as i64,
                sun_enabled_w3,
                cf.enabled,
            );
            let cs_u = ContactShadowUniformGpu {
                view_proj: jittered_vp_arr,
                inv_view_proj: inv_jittered_vp_arr,
                sun_dir_enabled: [ibl.sun_direction.x, ibl.sun_direction.y, ibl.sun_direction.z, cs_plan.sun_enabled_flag as f32],
                campfire_pos_rad: [cf_pos.x, cf_pos.y + 0.35, cf_pos.z, cs_plan.campfire_radius_meters as f32],
                cam_pos_thickness: [
                    camera.position_x as f32,
                    camera.position_y as f32,
                    camera.position_z as f32,
                    cs_plan.surface_thickness_meters as f32,
                ],
                dims_params: [
                    cs_plan.render_width as f32,
                    cs_plan.render_height as f32,
                    cs_plan.ray_length_meters as f32,
                    cs_plan.strength as f32,
                ],
            };
            queue.write_buffer(&self.contact_shadow_uniform_buf, 0, bytemuck::bytes_of(&cs_u));
            let cs_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("r3d.contact_shadow_bg"),
                layout: &self.contact_shadow_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.contact_shadow_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_copy_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.contact_shadow_view) },
                ],
            });
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.contact_shadows"), timestamp_writes: None });
                cpass.set_pipeline(&self.contact_shadow_pipeline);
                cpass.set_bind_group(0, &cs_bg, &[]);
                cpass.dispatch_workgroups(cs_plan.workgroup_x as u32, cs_plan.workgroup_y as u32, 1);
            }

            // Wave 3 Pass B: Metal-3 hardware `wgpu_ray_query` adaptive sun shadows + 5x5 bilateral filter
            let mut rt_shadow_ran = false;
            if let (Some(tlas), Some(rt_bgl), Some(trace_pipe), Some(filter_pipe)) = (
                scene.rt_shadow_tlas.as_ref(),
                self.rt_shadow_bgl.as_ref(),
                self.rt_shadow_trace_pipeline.as_ref(),
                self.rt_shadow_filter_pipeline.as_ref(),
            ) {
                let rt_plan = crate::plan_adaptive_rt_shadows(
                    targets.render_width as i64,
                    targets.render_height as i64,
                    sun_enabled_w3,
                    85.0,
                );
                if rt_plan.enabled {
                    let rt_u = RtShadowUniformGpu {
                        inv_view_proj: inv_jittered_vp_arr,
                        cam_pos_pixel: [
                            camera.position_x as f32,
                            camera.position_y as f32,
                            camera.position_z as f32,
                            1.0 / focal_px.max(64.0),
                        ],
                        sun_dir_reach: [
                            ibl.sun_direction.x,
                            ibl.sun_direction.y,
                            ibl.sun_direction.z,
                            rt_plan.maximum_reach_meters as f32,
                        ],
                        dims_flags: [
                            rt_plan.render_width as u32,
                            rt_plan.render_height as u32,
                            rt_plan.flags_mask as u32,
                            0,
                        ],
                    };
                    queue.write_buffer(&self.rt_shadow_uniform_buf, 0, bytemuck::bytes_of(&rt_u));
                    let rt_trace_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("r3d.rt_shadow_trace_bg"),
                        layout: rt_bgl,
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: self.rt_shadow_uniform_buf.as_entire_binding() },
                            wgpu::BindGroupEntry { binding: 1, resource: tlas.as_binding() },
                            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_copy_view) },
                            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.rt_shadow_views[0]) },
                            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&targets.rt_shadow_views[1]) },
                        ],
                    });
                    let rt_filter_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("r3d.rt_shadow_filter_bg"),
                        layout: rt_bgl,
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: self.rt_shadow_uniform_buf.as_entire_binding() },
                            wgpu::BindGroupEntry { binding: 1, resource: tlas.as_binding() },
                            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_copy_view) },
                            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.rt_shadow_views[1]) },
                            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&targets.rt_shadow_views[0]) },
                        ],
                    });
                    {
                        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.rt_shadow_trace"), timestamp_writes: None });
                        cpass.set_pipeline(trace_pipe);
                        cpass.set_bind_group(0, &rt_trace_bg, &[]);
                        cpass.dispatch_workgroups(rt_plan.trace_workgroup_x as u32, rt_plan.trace_workgroup_y as u32, 1);
                    }
                    {
                        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.rt_shadow_filter"), timestamp_writes: None });
                        cpass.set_pipeline(filter_pipe);
                        cpass.set_bind_group(0, &rt_filter_bg, &[]);
                        cpass.dispatch_workgroups(rt_plan.filter_workgroup_x as u32, rt_plan.filter_workgroup_y as u32, 1);
                    }
                    rt_shadow_ran = true;
                }
            }

            // Wave 3 Pass C: 4-Cascade World-Locked 16x16 Octahedral Probe GI + Combined Shadow Resolve
            let gi_plan = crate::plan_probe_gi_cascades(
                camera.position_x,
                camera.position_y,
                camera.position_z,
                targets.render_width as i64,
                targets.render_height as i64,
            );
            let gi_spacings = gi_plan.cascade_spacings.to_f64_vec();
            let gi_flags: u32 = 1u32 | if rt_shadow_ran { 2u32 } else { 0u32 } | 4u32;
            let gi_u = ProbeGiUniformGpu {
                inv_view_proj: inv_jittered_vp_arr,
                cam_pos_time: [camera.position_x as f32, camera.position_y as f32, camera.position_z as f32, time_seconds],
                sun_dir_day: [ibl.sun_direction.x, ibl.sun_direction.y, ibl.sun_direction.z, day_factor],
                sun_color_sky: [ibl.sun_color.x, ibl.sun_color.y, ibl.sun_color.z, l.ibl_intensity],
                campfire_pos_rad: [cf_pos.x, cf_pos.y + 0.35, cf_pos.z, if cf.enabled { 24.0 } else { 0.0 }],
                campfire_color_int: [cf.color[0], cf.color[1], cf.color[2], if cf.enabled { cf.intensity } else { 0.0 }],
                cascade_spacings: [
                    gi_spacings.first().copied().unwrap_or(4.0) as f32,
                    gi_spacings.get(1).copied().unwrap_or(12.0) as f32,
                    gi_spacings.get(2).copied().unwrap_or(36.0) as f32,
                    gi_spacings.get(3).copied().unwrap_or(108.0) as f32,
                ],
                dims_flags: [gi_plan.render_width as u32, gi_plan.render_height as u32, gi_flags, 0],
            };
            queue.write_buffer(&self.probe_gi_uniform_buf, 0, bytemuck::bytes_of(&gi_u));
            let gi_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("r3d.probe_gi_bg"),
                layout: &self.probe_gi_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.probe_gi_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: targets.probe_gi_records_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_copy_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.contact_shadow_view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&targets.rt_shadow_views[1]) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&targets.gi_shadow_view) },
                ],
            });
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.probe_gi_4cascade"), timestamp_writes: None });
                cpass.set_pipeline(&self.probe_gi_update_pipeline);
                cpass.set_bind_group(0, &gi_bg, &[]);
                cpass.dispatch_workgroups(
                    gi_plan.update_workgroup_x as u32,
                    gi_plan.update_workgroup_y as u32,
                    gi_plan.update_workgroup_z as u32,
                );
                cpass.set_pipeline(&self.probe_gi_eval_pipeline);
                cpass.dispatch_workgroups(
                    gi_plan.evaluate_workgroup_x as u32,
                    gi_plan.evaluate_workgroup_y as u32,
                    1,
                );
            }

            // Halton-2,3 Jittered TAA Resolve + Far-Forest, Light-Points & Wave 3 GI/Shadow Integration
            let taa_u = TaaUniformGpu {
                inv_cur_vp: unjittered_inv_vp_arr,
                prev_vp: prev_vp_arr,
                jitter_and_dims: [
                    taa_plan.jitter_x as f32,
                    taa_plan.jitter_y as f32,
                    targets.render_width as f32,
                    targets.render_height as f32,
                ],
                params: [
                    taa_plan.history_weight as f32,
                    taa_plan.reset_flag as f32,
                    taa_plan.clamp_gamma as f32,
                    taa_plan.light_point_ambient_occlusion_strength as f32,
                ],
            };
            queue.write_buffer(&self.taa_uniform_buf, 0, bytemuck::bytes_of(&taa_u));
            let taa_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("r3d.taa_resolve_bg"),
                layout: &self.taa_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.taa_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&targets.hdr_resolve_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.taa_history_views[taa_read_idx]) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_copy_view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&targets.light_points_view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.clamp_sampler) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&targets.taa_history_views[taa_write_idx]) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&targets.far_forest_color_view) },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&targets.gi_shadow_view) },
                ],
            });
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("r3d.taa_resolve"), timestamp_writes: None });
                cpass.set_pipeline(&self.taa_resolve_pipeline);
                cpass.set_bind_group(0, &taa_bg, &[]);
                cpass.dispatch_workgroups(taa_plan.workgroup_x as u32, taa_plan.workgroup_y as u32, 1);
            }
        }

        // Pass 4: Final AgX Filmic Tonemap + Vello 2D Vector HUD Composite
        {
            let mut composite_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rdg.agx_vello_composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            composite_pass.set_pipeline(&self.composite_pipeline);
            composite_pass.set_bind_group(0, &composite_bg, &[]);
            composite_pass.draw(0..3, 0..1);
        }
    }
}
