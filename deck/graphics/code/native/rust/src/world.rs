use anyhow::{Context, Result};
use glam::{Mat4, Vec3};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

use crate::assets::{
    load_gltf_asset, upload_rgba8_mipmapped, DefaultTextures, GpuMaterial, GpuMeshPrimitive,
    InstanceRaw, LoadedGltfAsset, Vertex,
};
use crate::render_graph::MaterialUniform;
use crate::{resolve_asset_path, CameraKeyframe, CameraPreset};

#[derive(Clone, Debug, Deserialize)]
pub struct LightingManifest {
    pub hdri_path: String, pub sun_intensity: f32, pub ibl_intensity: f32, pub exposure: f32, pub vignette_strength: f32,
    pub fog_color: [f32; 3], pub fog_density: f32, pub cascade_near_extent: f32, pub cascade_far_extent: f32, pub shadow_bias: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TerrainManifest {
    pub pbr_directory: String, pub half_extent: f32, pub grid_resolution: u32, pub uv_repeat: f32,
    pub base_tint: [f32; 3], pub roughness_scale: f32, pub normal_scale: f32,
    pub undulation_primary: f32, pub undulation_secondary: f32, pub flank_start: f32, pub flank_slope: f32, pub flank_maximum: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct HydrologyManifest {
    pub active: bool, pub base_x: f32,
    pub meander_amplitude_primary: f32, pub meander_frequency_primary: f32, pub meander_phase_primary: f32,
    pub meander_amplitude_secondary: f32, pub meander_frequency_secondary: f32, pub meander_phase_secondary: f32,
    pub bend_start_z: f32, pub bend_curvature: f32, pub half_width: f32, pub carve_depth: f32,
    pub water_surface_drop: f32, pub z_minimum: f32, pub z_maximum: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MassifManifest {
    pub enabled: bool, pub dem_path: String,
    #[serde(default)] pub ortho_path: String,
    #[serde(default)] pub normal_path: String,
    #[serde(default)] pub dark_rock_directory: String,
    #[serde(default)] pub snow_directory: String,
    pub center_x: f32, pub center_z: f32, pub span_x: f32, pub span_z: f32, pub peak_relief: f32, pub base_y: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CampfireManifest {
    pub enabled: bool, pub position: [f32; 3], pub radius: f32, pub flame_height: f32, pub color: [f32; 3], pub intensity: f32,
}

impl Default for CampfireManifest {
    fn default() -> Self {
        Self { enabled: false, position: [0.0; 3], radius: 0.42, flame_height: 0.85, color: [1.0, 0.44, 0.10], intensity: 0.0 }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct SpeciesAssetManifest { pub identifier: String, pub model_path: String, pub mesh_indices: Vec<usize>, pub cast_far_shadow: bool }

#[derive(Clone, Debug, Deserialize)]
pub struct PlacementManifest {
    pub asset_index: usize, pub mesh_index: usize, pub x: f32, pub z: f32, pub sink_offset: f32,
    pub yaw: f32, pub tilt_x: f32, pub tilt_z: f32, pub scale: [f32; 3], pub tint: [f32; 3],
}

#[derive(Clone, Debug, Deserialize)]
pub struct PresetManifest { pub name: String, pub position: [f32; 3], pub target: [f32; 3], pub field_of_view_degrees: f32 }

#[derive(Clone, Debug, Deserialize)]
pub struct KeyframeManifest {
    pub time_normalized: f32, pub stage_name: String, pub position: [f32; 3], pub target: [f32; 3], pub field_of_view_degrees: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WorldManifest {
    pub name: String, pub crowmark_font_path: String, pub lighting: LightingManifest, pub terrain: TerrainManifest,
    pub hydrology: HydrologyManifest, pub massif: MassifManifest,
    #[serde(default)] pub campfire: CampfireManifest,
    pub assets: Vec<SpeciesAssetManifest>, pub placements: Vec<PlacementManifest>,
    pub presets: Vec<PresetManifest>, pub cinema_keyframes: Vec<KeyframeManifest>,
}

impl WorldManifest {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path).with_context(|| format!("Reading pure-Term world manifest {}", path.display()))?;
        serde_json::from_str(&raw).with_context(|| format!("Parsing pure-Term world manifest {}", path.display()))
    }

    pub(crate) fn fate_terrain(&self) -> crate::ManifestTerrain {
        let tr = &self.terrain;
        crate::ManifestTerrain {
            undulation_primary: tr.undulation_primary as f64, undulation_secondary: tr.undulation_secondary as f64,
            flank_start: tr.flank_start as f64, flank_slope: tr.flank_slope as f64, flank_maximum: tr.flank_maximum as f64,
        }
    }

    pub(crate) fn fate_hydrology(&self) -> crate::ManifestHydrology {
        let h = &self.hydrology;
        crate::ManifestHydrology {
            active: h.active, base_x: h.base_x as f64,
            meander_amplitude_primary: h.meander_amplitude_primary as f64, meander_frequency_primary: h.meander_frequency_primary as f64, meander_phase_primary: h.meander_phase_primary as f64,
            meander_amplitude_secondary: h.meander_amplitude_secondary as f64, meander_frequency_secondary: h.meander_frequency_secondary as f64, meander_phase_secondary: h.meander_phase_secondary as f64,
            bend_start_z: h.bend_start_z as f64, bend_curvature: h.bend_curvature as f64,
            half_width: h.half_width as f64, carve_depth: h.carve_depth as f64, water_surface_drop: h.water_surface_drop as f64,
            minimum_z: h.z_minimum as f64, maximum_z: h.z_maximum as f64,
        }
    }

    pub fn creek_center_x(&self, z: f32) -> f32 {
        let h = &self.hydrology;
        crate::eval_manifest_creek_center(
            z as f64, h.base_x as f64, h.meander_amplitude_primary as f64, h.meander_frequency_primary as f64,
            h.meander_phase_primary as f64, h.meander_amplitude_secondary as f64, h.meander_frequency_secondary as f64,
            h.meander_phase_secondary as f64, h.bend_start_z as f64, h.bend_curvature as f64,
        ) as f32
    }

    pub fn terrain_height(&self, x: f32, z: f32) -> f32 {
        if x.abs() > 128.0 || z.abs() > 128.0 {
            crate::evaluate_world_valley_height(x as f64, z as f64, &self.fate_terrain()) as f32
        } else {
            crate::eval_manifest_terrain_height(x as f64, z as f64, &self.fate_terrain(), &self.fate_hydrology()) as f32
        }
    }

    pub fn creek_wetness(&self, x: f32, z: f32) -> f32 {
        crate::eval_manifest_creek_wetness(x as f64, z as f64, &self.fate_hydrology()) as f32
    }

    pub fn camera_presets(&self) -> Vec<CameraPreset> {
        self.presets.iter().map(|p| CameraPreset {
            name: p.name.clone(),
            position_x: p.position[0] as f64, position_y: p.position[1] as f64, position_z: p.position[2] as f64,
            target_x: p.target[0] as f64, target_y: p.target[1] as f64, target_z: p.target[2] as f64,
            field_of_view_degrees: p.field_of_view_degrees as f64,
        }).collect()
    }

    pub fn camera_keyframes(&self) -> Vec<CameraKeyframe> {
        self.cinema_keyframes.iter().map(|k| CameraKeyframe {
            time_normalized: k.time_normalized as f64, stage_name: k.stage_name.clone(),
            position_x: k.position[0] as f64, position_y: k.position[1] as f64, position_z: k.position[2] as f64,
            target_x: k.target[0] as f64, target_y: k.target[1] as f64, target_z: k.target[2] as f64,
            field_of_view_degrees: k.field_of_view_degrees as f64,
        }).collect()
    }
}

pub const WATER_SIM_W: u32 = 256;
pub const WATER_SIM_H: u32 = 512;

#[derive(Clone, Copy, Debug)]
pub struct SolidCollider {
    pub center: Vec3,
    pub half_extents: Vec3,
    pub is_rock: bool,
}

pub struct DrawBatch {
    pub asset_index: usize, pub primitive_index: usize,
    pub instance_buffer: wgpu::Buffer, pub shadow_c0_buffer: wgpu::Buffer, pub shadow_c1_buffer: wgpu::Buffer,
    pub instance_count: u32, pub instances: Vec<InstanceRaw>, pub batch_center: Vec3,
    pub sphere_cx: Vec<f64>, pub sphere_cy: Vec<f64>, pub sphere_cz: Vec<f64>, pub sphere_r: Vec<f64>,
}

pub struct WorldScene {
    pub lighting: LightingManifest, pub campfire: CampfireManifest, pub campfire_world_pos: Vec3,
    pub asset_cast_far_shadow: Vec<bool>, pub assets: Vec<LoadedGltfAsset>,
    pub terrain_primitive: GpuMeshPrimitive, pub terrain_material: GpuMaterial, pub terrain_instance_buffer: wgpu::Buffer,
    pub valley_skirt_primitive: GpuMeshPrimitive, pub valley_skirt_material: GpuMaterial,
    pub water_primitive: Option<GpuMeshPrimitive>, pub water_material: Option<GpuMaterial>,
    pub water_bed_texture: wgpu::Texture, pub water_bed_view: wgpu::TextureView,
    pub solid_colliders: Vec<SolidCollider>,
    pub massif_primitive: Option<GpuMeshPrimitive>, pub massif_material: Option<GpuMaterial>,
    pub massif_dem_texture: wgpu::Texture, pub massif_dem_view: wgpu::TextureView, pub massif_dem_dims: (u32, u32),
    pub massif_dem_grid: Vec<f32>,
    pub massif_params: [f32; 6], pub terrain_params: [f32; 4],
    pub campfire_primitive: Option<GpuMeshPrimitive>, pub campfire_material: Option<GpuMaterial>,
    pub batches: Vec<DrawBatch>,
    // Wave 3 Metal-3 hardware RT shadow acceleration structure + live pure-Fate botanical PBR maps
    pub rt_shadow_blas: Option<wgpu::Blas>,
    pub rt_shadow_tlas: Option<wgpu::Tlas>,
    pub _rt_shadow_vertex_buf: Option<wgpu::Buffer>,
    pub rt_shadow_tri_count: u32,
    pub botanical_bark_albedo: wgpu::Texture,
    pub botanical_bark_normal: wgpu::Texture,
    pub botanical_bark_roughness_ao: wgpu::Texture,
    pub botanical_foliage_albedo: wgpu::Texture,
    pub botanical_foliage_normal: wgpu::Texture,
    pub botanical_foliage_roughness_ao: wgpu::Texture,
    pub botanical_foliage_tint: [f32; 4],
    pub botanical_summary: String,
}

fn load_texture_from_path(device: &wgpu::Device, queue: &wgpu::Queue, path: &Path, is_srgb: bool, is_normal: bool) -> Result<wgpu::Texture> {
    let img = image::open(path).with_context(|| format!("Opening texture {}", path.display()))?.to_rgba8();
    Ok(upload_rgba8_mipmapped(device, queue, &path.to_string_lossy(), img.width(), img.height(), &img, is_srgb, is_normal))
}

fn pack_vertices(pos: &[f64], nrm: &[f64], tan: &[f64], uv: &[f64]) -> Vec<Vertex> {
    (0..(pos.len() / 3)).map(|i| Vertex {
        position: [pos[i * 3] as f32, pos[i * 3 + 1] as f32, pos[i * 3 + 2] as f32],
        normal: [nrm[i * 3] as f32, nrm[i * 3 + 1] as f32, nrm[i * 3 + 2] as f32],
        tangent: [tan[i * 4] as f32, tan[i * 4 + 1] as f32, tan[i * 4 + 2] as f32, tan[i * 4 + 3] as f32],
        uv: [uv[i * 2] as f32, uv[i * 2 + 1] as f32],
    }).collect()
}

trait WorldFateListClone<T: Copy> { fn to_vec_copy(&self) -> Vec<T>; }
impl<T: Copy> WorldFateListClone<T> for Vec<T> { fn to_vec_copy(&self) -> Vec<T> { self.clone() } }
impl<T: Copy> WorldFateListClone<T> for std::rc::Rc<std::cell::RefCell<Vec<T>>> { fn to_vec_copy(&self) -> Vec<T> { self.borrow().clone() } }

#[allow(clippy::too_many_arguments)]
fn upload_procedural_tree_asset(
    device: &wgpu::Device, queue: &wgpu::Queue, material_bgl: &wgpu::BindGroupLayout, defaults: &DefaultTextures,
    species_kind: i64, seed_value: i64,
    bark_views: [&wgpu::TextureView; 3], foliage_views: [&wgpu::TextureView; 3], prospect_t_green: f32,
) -> (LoadedGltfAsset, String) {
    let built = crate::build_procedural_tree_species_mesh(species_kind, seed_value);
    let min_b = Vec3::new(built.minimum_bound_x as f32, built.minimum_bound_y as f32, built.minimum_bound_z as f32);
    let max_b = Vec3::new(built.maximum_bound_x as f32, built.maximum_bound_y as f32, built.maximum_bound_z as f32);
    let upload_part = |lbl: &str, pos: &[f64], nrm: &[f64], tan: &[f64], uv: &[f64], idx: &[i64], offs: &[i64], cnts: &[i64], mat_i: usize| {
        let verts = pack_vertices(pos, nrm, tan, uv);
        let u_idx: Vec<u32> = idx.iter().map(|&i| i as u32).collect();
        let mut prim = upload_mesh_primitive(device, queue, lbl, &verts, &u_idx, min_b, max_b);
        prim.material_index = mat_i;
        for lod in 0..5 {
            prim.lod_ranges[lod] = (offs.get(lod).copied().unwrap_or(0).max(0) as u32, cnts.get(lod).copied().unwrap_or(u_idx.len() as i64).max(0) as u32);
        }
        prim
    };
    let wood_prim = upload_part(&format!("world.proc_tree.{species_kind}.wood"), &built.wood_positions.to_vec_copy(), &built.wood_normals.to_vec_copy(), &built.wood_tangents.to_vec_copy(), &built.wood_uvs.to_vec_copy(), &built.wood_indices.to_vec_copy(), &built.wood_lod_offsets.to_vec_copy(), &built.wood_lod_counts.to_vec_copy(), 0);
    let fol_prim = upload_part(&format!("world.proc_tree.{species_kind}.foliage"), &built.foliage_positions.to_vec_copy(), &built.foliage_normals.to_vec_copy(), &built.foliage_tangents.to_vec_copy(), &built.foliage_uvs.to_vec_copy(), &built.foliage_indices.to_vec_copy(), &built.foliage_lod_offsets.to_vec_copy(), &built.foliage_lod_counts.to_vec_copy(), 1);
    let pal = crate::compute_procedural_tree_material_palette(species_kind, prospect_t_green as f64);
    let bark_u = MaterialUniform { base_color_factor: [pal.bark_r as f32, pal.bark_g as f32, pal.bark_b as f32, 1.0], pbr_factors: [0.0, 1.0, 1.0, 0.96], foliage_params: [0.0; 4], emissive_factor: [0.0, 0.0, 0.0, 1.0] };
    let bark_mat = make_world_material(device, queue, material_bgl, defaults, &format!("world.proc_tree.{species_kind}.bark"), &format!("procedural_tree_bark_{species_kind}"), &bark_u, false, Some(bark_views[0]), Some(bark_views[1]), Some(bark_views[2]), Some(bark_views[2]), &defaults.material_sampler, Vec::new());
    let fol_u = MaterialUniform { base_color_factor: [pal.foliage_r as f32, pal.foliage_g as f32, pal.foliage_b as f32, 1.0], pbr_factors: [0.0, 1.0, 1.0, 0.94], foliage_params: [0.54, pal.transmittance_green as f32, 0.36, 1.0], emissive_factor: [0.0, 0.0, 0.0, 1.0] };
    let mut fol_mat = make_world_material(device, queue, material_bgl, defaults, &format!("world.proc_tree.{species_kind}.foliage"), &format!("procedural_tree_foliage_{species_kind}"), &fol_u, true, Some(foliage_views[0]), Some(foliage_views[1]), Some(foliage_views[2]), Some(foliage_views[2]), &defaults.material_sampler, Vec::new());
    fol_mat.is_alpha_masked = true;
    let info = format!("{}(seed={}, h={:.1}m, branches={}, sprays={}, uv_wraps={}, lod0_fol={} tris)", built.species_name, built.seed_value, built.height_meters, built.branch_count, built.foliage_spray_count, built.bark_uv_wraps, fol_prim.lod_ranges[0].1 / 3);
    (LoadedGltfAsset { primitives: vec![wood_prim, fol_prim], materials: vec![bark_mat, fol_mat], mesh_primitive_ranges: vec![(0, 2)], mesh_min_y: vec![min_b.y], meshlet_buffers: vec![None, None] }, info)
}

fn unpack_world_vertex_mesh(mesh: &crate::WorldVertexMesh) -> (Vec<Vertex>, Vec<u32>, Vec3, Vec3) {
    let vertices = pack_vertices(&mesh.positions, &mesh.normals, &mesh.tangents, &mesh.uvs);
    let indices: Vec<u32> = mesh.indices.iter().map(|&idx| idx as u32).collect();
    let min_b = Vec3::new(mesh.minimum_bound_x as f32, mesh.minimum_bound_y as f32, mesh.minimum_bound_z as f32);
    let max_b = Vec3::new(mesh.maximum_bound_x as f32, mesh.maximum_bound_y as f32, mesh.maximum_bound_z as f32);
    (vertices, indices, min_b, max_b)
}

fn upload_mesh_primitive(
    device: &wgpu::Device, queue: &wgpu::Queue, label: &str,
    vertices: &[Vertex], indices: &[u32], min_bounds: Vec3, max_bounds: Vec3,
) -> GpuMeshPrimitive {
    let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(&format!("{label}.vertices")), size: (vertices.len() * std::mem::size_of::<Vertex>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    queue.write_buffer(&vertex_buffer, 0, bytemuck::cast_slice(vertices));
    let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(&format!("{label}.indices")), size: (indices.len() * std::mem::size_of::<u32>()) as u64,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    queue.write_buffer(&index_buffer, 0, bytemuck::cast_slice(indices));
    let ic = indices.len() as u32;
    GpuMeshPrimitive { vertex_buffer, index_buffer, index_count: ic, lod_ranges: [(0, ic); 5], meshlet_count: 0, material_index: 0, min_bounds, max_bounds }
}

#[allow(clippy::too_many_arguments)]
fn make_world_material(
    device: &wgpu::Device, queue: &wgpu::Queue, material_bgl: &wgpu::BindGroupLayout, defaults: &DefaultTextures,
    label: &str, name: &str, uniform: &MaterialUniform, double_sided: bool,
    base: Option<&wgpu::TextureView>, normal: Option<&wgpu::TextureView>,
    rough: Option<&wgpu::TextureView>, ao: Option<&wgpu::TextureView>,
    sampler: &wgpu::Sampler, owned_textures: Vec<wgpu::Texture>,
) -> GpuMaterial {
    let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(&format!("{label}.uniform")), size: std::mem::size_of::<MaterialUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(uniform));
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(&format!("{label}.bg")), layout: material_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform_buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(base.unwrap_or(&defaults.white_srgb_view)) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(normal.unwrap_or(&defaults.flat_normal_view)) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(rough.unwrap_or(&defaults.white_linear_view)) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(ao.unwrap_or(&defaults.white_linear_view)) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    });
    GpuMaterial { name: name.to_string(), bind_group, is_alpha_masked: false, double_sided, _textures: owned_textures, _uniform_buffer: uniform_buffer }
}

fn resolve_pbr_directory(raw: &str) -> Result<std::path::PathBuf> {
    let direct = resolve_asset_path(raw)?;
    if direct.exists() {
        return Ok(direct);
    }
    let stem = Path::new(raw).file_name().and_then(|s| s.to_str()).unwrap_or("forest_ground_04");
    for cand in [
        format!("/Users/lancepollard/base/land/asset/polyhaven/textures/{stem}"),
        "/Users/lancepollard/base/land/asset/polyhaven/textures/forest_ground_04".to_string(),
        "/Users/lancepollard/base/land/asset/polyhaven/textures/rocks_ground_01".to_string(),
    ] {
        let p = std::path::PathBuf::from(&cand);
        if p.exists() {
            return Ok(p);
        }
    }
    Ok(direct)
}

fn build_manifest_terrain(
    device: &wgpu::Device, queue: &wgpu::Queue, material_bgl: &wgpu::BindGroupLayout,
    defaults: &DefaultTextures, manifest: &WorldManifest,
) -> Result<(GpuMeshPrimitive, GpuMaterial)> {
    let tr = &manifest.terrain;
    let pbr_dir = resolve_pbr_directory(&tr.pbr_directory)?;
    let stem = pbr_dir.file_name().and_then(|s| s.to_str()).unwrap_or("forest_ground_04");
    let mesh = crate::build_manifest_terrain_mesh(
        tr.half_extent as f64, tr.grid_resolution.max(64) as i64, tr.uv_repeat as f64, &manifest.fate_terrain(), &manifest.fate_hydrology(),
    );
    let (mut vertices, indices, min_b, max_b) = unpack_world_vertex_mesh(&mesh);
    if let Some(disp) = image::open(pbr_dir.join(format!("{stem}_disp_2k.png"))).ok().map(|i| i.to_luma8()) {
        let (dw, dh) = (disp.width(), disp.height());
        for v in &mut vertices {
            let (px, py) = (((v.uv[0].fract().max(0.0) * dw as f32) as u32).min(dw - 1), ((v.uv[1].fract().max(0.0) * dh as f32) as u32).min(dh - 1));
            let wetness = (v.tangent[3] - 1.0) * 0.1;
            v.position[1] += ((disp.get_pixel(px, py)[0] as f32) / 255.0 - 0.5) * 0.055 * (1.0 - 0.5 * wetness);
        }
    }
    let primitive = upload_mesh_primitive(device, queue, "world.terrain", &vertices, &indices, min_b - Vec3::Y * 0.1, max_b + Vec3::Y * 0.1);
    let load_opt = |suffix: &str, srgb: bool, norm: bool| load_texture_from_path(device, queue, &pbr_dir.join(format!("{stem}_{suffix}")), srgb, norm).ok();
    let texs = [load_opt("diff_2k.jpg", true, false), load_opt("nor_gl_2k.jpg", false, true), load_opt("rough_2k.jpg", false, false), load_opt("ao_2k.jpg", false, false)];
    let views: Vec<_> = texs.iter().map(|t| t.as_ref().map(|x| x.create_view(&wgpu::TextureViewDescriptor::default()))).collect();
    let uniform = MaterialUniform {
        base_color_factor: [tr.base_tint[0], tr.base_tint[1], tr.base_tint[2], 1.0],
        pbr_factors: [0.0, tr.roughness_scale, tr.normal_scale, 0.98], foliage_params: [0.0, 0.0, 0.0, 30.0], emissive_factor: [0.0, 0.0, 0.0, 1.0],
    };
    let material = make_world_material(
        device, queue, material_bgl, defaults, "world.terrain", "world_terrain", &uniform, false,
        views[0].as_ref(), views[1].as_ref(), views[2].as_ref(), views[3].as_ref(),
        &defaults.material_sampler, texs.into_iter().flatten().collect(),
    );
    Ok((primitive, material))
}

fn build_manifest_water(
    device: &wgpu::Device, queue: &wgpu::Queue, material_bgl: &wgpu::BindGroupLayout,
    defaults: &DefaultTextures, manifest: &WorldManifest,
) -> (GpuMeshPrimitive, GpuMaterial) {
    let mesh = crate::build_manifest_water_mesh(320, 16, &manifest.fate_terrain(), &manifest.fate_hydrology());
    let (vertices, indices, min_b, max_b) = unpack_world_vertex_mesh(&mesh);
    let primitive = upload_mesh_primitive(device, queue, "world.water", &vertices, &indices, min_b, max_b);
    let uniform = MaterialUniform { base_color_factor: [1.0; 4], pbr_factors: [0.0, 0.05, 1.0, 1.0], foliage_params: [0.0, 0.0, 0.0, 10.0], emissive_factor: [0.0, 0.0, 0.0, 1.0] };
    let material = make_world_material(device, queue, material_bgl, defaults, "world.water", "world_flowing_water", &uniform, true, None, None, None, None, &defaults.material_sampler, Vec::new());
    (primitive, material)
}

fn load_binary_dem(path: &Path) -> Result<(usize, usize, Vec<f32>)> {
    let bytes = std::fs::read(path).with_context(|| format!("Reading binary DEM heightfield {}", path.display()))?;
    if bytes.len() < 16 { anyhow::bail!("Binary DEM too small: {}", path.display()); }
    let (width, height) = (u32::from_le_bytes(bytes[0..4].try_into()?) as usize, u32::from_le_bytes(bytes[4..8].try_into()?) as usize);
    let expected = 16 + width * height * 4;
    if bytes.len() < expected { anyhow::bail!("Binary DEM truncated: {} < {expected}", bytes.len()); }
    let grid = (0..width * height).map(|i| f32::from_le_bytes(bytes[16 + i * 4..20 + i * 4].try_into().unwrap())).collect();
    Ok((width, height, grid))
}

fn build_manifest_valley_skirt(
    device: &wgpu::Device, queue: &wgpu::Queue, material_bgl: &wgpu::BindGroupLayout,
    defaults: &DefaultTextures, manifest: &WorldManifest,
) -> Result<(GpuMeshPrimitive, GpuMaterial)> {
    let tr = &manifest.terrain;
    let pbr_dir = resolve_pbr_directory(&tr.pbr_directory)?;
    let stem = pbr_dir.file_name().and_then(|s| s.to_str()).unwrap_or("forest_ground_04");
    let mesh = crate::build_world_valley_skirt(4500.0, 126.0, 256, 1.0, &manifest.fate_terrain());
    let (vertices, indices, min_b, max_b) = unpack_world_vertex_mesh(&mesh);
    let primitive = upload_mesh_primitive(device, queue, "world.valley_skirt", &vertices, &indices, min_b, max_b);
    let load_opt = |suffix: &str, srgb: bool, norm: bool| load_texture_from_path(device, queue, &pbr_dir.join(format!("{stem}_{suffix}")), srgb, norm).ok();
    let texs = [load_opt("diff_2k.jpg", true, false), load_opt("nor_gl_2k.jpg", false, true), load_opt("rough_2k.jpg", false, false), load_opt("ao_2k.jpg", false, false)];
    let views: Vec<_> = texs.iter().map(|t| t.as_ref().map(|x| x.create_view(&wgpu::TextureViewDescriptor::default()))).collect();
    let uniform = MaterialUniform {
        base_color_factor: [tr.base_tint[0], tr.base_tint[1], tr.base_tint[2], 1.0],
        pbr_factors: [0.0, tr.roughness_scale, tr.normal_scale, 0.96], foliage_params: [0.0, 0.0, 0.0, 30.0], emissive_factor: [0.0, 0.0, 0.0, 1.0],
    };
    let material = make_world_material(
        device, queue, material_bgl, defaults, "world.valley_skirt", "world_valley_skirt", &uniform, false,
        views[0].as_ref(), views[1].as_ref(), views[2].as_ref(), views[3].as_ref(),
        &defaults.material_sampler, texs.into_iter().flatten().collect(),
    );
    Ok((primitive, material))
}

fn upload_dem_r32f_texture(device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, grid: &[f32]) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("world.massif_dem_r32f"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        bytemuck::cast_slice(grid),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn build_manifest_massif(
    device: &wgpu::Device, queue: &wgpu::Queue, material_bgl: &wgpu::BindGroupLayout,
    defaults: &DefaultTextures, massif: &MassifManifest,
) -> Result<(GpuMeshPrimitive, GpuMaterial, wgpu::Texture, wgpu::TextureView, (u32, u32), Vec<f32>)> {
    let (w, h, grid) = load_binary_dem(&resolve_asset_path(&massif.dem_path)?)?;
    let (dem_tex, dem_view) = upload_dem_r32f_texture(device, queue, w as u32, h as u32, &grid);
    let grid_f64: Vec<f64> = grid.iter().map(|&v| v as f64).collect();
    let built = crate::build_shasta_massif_mesh(
        &grid_f64, w as i64, h as i64, 1, massif.center_x as f64, massif.center_z as f64,
        massif.span_x as f64, massif.span_z as f64, massif.base_y as f64, massif.peak_relief as f64,
    );
    let vertices: Vec<Vertex> = (0..(built.positions.len() / 3)).map(|i| {
        let (nx, ny, nz) = (built.normals[i * 3] as f32, built.normals[i * 3 + 1] as f32, built.normals[i * 3 + 2] as f32);
        let tan = Vec3::new(ny, -nx, 0.0).try_normalize().unwrap_or(Vec3::X);
        Vertex {
            position: [built.positions[i * 3] as f32, built.positions[i * 3 + 1] as f32, built.positions[i * 3 + 2] as f32],
            normal: [nx, ny, nz], tangent: [tan.x, tan.y, tan.z, -1.0], uv: [built.uvs[i * 2] as f32, built.uvs[i * 2 + 1] as f32],
        }
    }).collect();
    let indices: Vec<u32> = built.indices.iter().map(|&idx| idx as u32).collect();
    let min_b = Vec3::new(massif.center_x - massif.span_x * 0.5, massif.base_y, massif.center_z - massif.span_z * 0.5);
    let max_b = Vec3::new(massif.center_x + massif.span_x * 0.5, massif.base_y + massif.peak_relief, massif.center_z + massif.span_z * 0.5);
    let primitive = upload_mesh_primitive(device, queue, "world.massif", &vertices, &indices, min_b, max_b);

    let ortho_tex = if !massif.ortho_path.is_empty() { Some(load_texture_from_path(device, queue, &resolve_asset_path(&massif.ortho_path)?, true, false)?) } else { None };
    let normal_tex = if !massif.normal_path.is_empty() { Some(load_texture_from_path(device, queue, &resolve_asset_path(&massif.normal_path)?, false, true)?) } else { None };
    let (ov, nv) = (ortho_tex.as_ref().map(|t| t.create_view(&wgpu::TextureViewDescriptor::default())), normal_tex.as_ref().map(|t| t.create_view(&wgpu::TextureViewDescriptor::default())));
    let clamp_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("world.massif.sampler"), address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: 16, ..Default::default()
    });
    let uniform = MaterialUniform { base_color_factor: [1.0; 4], pbr_factors: [0.0, 0.90, 0.95, 1.0], foliage_params: [0.0, 0.0, 0.0, 20.0], emissive_factor: [0.0, 0.0, 0.0, 1.0] };
    let material = make_world_material(
        device, queue, material_bgl, defaults, "world.massif", "world_dem_ortho_massif", &uniform, false,
        ov.as_ref(), nv.as_ref(), None, None, &clamp_sampler, [ortho_tex, normal_tex].into_iter().flatten().collect(),
    );
    Ok((primitive, material, dem_tex, dem_view, (w as u32, h as u32), grid))
}

fn build_manifest_campfire(
    device: &wgpu::Device, queue: &wgpu::Queue, material_bgl: &wgpu::BindGroupLayout,
    defaults: &DefaultTextures, manifest: &WorldManifest,
) -> (Vec3, GpuMeshPrimitive, GpuMaterial) {
    let cf = &manifest.campfire;
    let (cx, cz) = (cf.position[0], cf.position[2]);
    let world_center = Vec3::new(cx, manifest.terrain_height(cx, cz) + cf.position[1], cz);
    let hearth = crate::build_world_campfire_hearth(
        cx as f64, cf.position[1] as f64, cz as f64, cf.radius as f64, cf.flame_height as f64, 24,
        &manifest.fate_terrain(), &manifest.fate_hydrology(),
    );
    let vertices = pack_vertices(&hearth.positions.borrow(), &hearth.normals.borrow(), &hearth.tangents.borrow(), &hearth.uvs.borrow());
    let indices: Vec<u32> = hearth.indices.borrow().iter().map(|&idx| idx as u32).collect();
    let min_b = Vec3::new(hearth.minimum_bound_x as f32, hearth.minimum_bound_y as f32, hearth.minimum_bound_z as f32);
    let max_b = Vec3::new(hearth.maximum_bound_x as f32, hearth.maximum_bound_y as f32, hearth.maximum_bound_z as f32);
    let primitive = upload_mesh_primitive(device, queue, "world.campfire", &vertices, &indices, min_b, max_b);
    let uniform = MaterialUniform {
        base_color_factor: [cf.color[0], cf.color[1], cf.color[2], 1.0], pbr_factors: [0.0, 1.0, 1.0, 1.0],
        foliage_params: [0.0, 0.0, 0.0, 40.0], emissive_factor: [hearth.box_half_radius as f32, hearth.box_height as f32, cf.flame_height, 1.0],
    };
    let material = make_world_material(device, queue, material_bgl, defaults, "world.campfire", "world_campfire_flames", &uniform, true, None, None, None, None, &defaults.material_sampler, Vec::new());
    (world_center, primitive, material)
}

impl WorldScene {
    pub fn from_manifest(
        device: &wgpu::Device, queue: &wgpu::Queue, material_bgl: &wgpu::BindGroupLayout,
        defaults: &DefaultTextures, manifest: &WorldManifest,
    ) -> Result<Self> {
        let bark_maps = crate::bake_shasta_ponderosa_bark_maps(256, 0.14, 0.0, 2026);
        let foliage_maps = crate::bake_shasta_ponderosa_foliage_maps(256, 68.0, 0.14, 2026);
        let up_map = |lbl: &str, w: u32, h: u32, vals: &[i64], srgb: bool, norm: bool| {
            let bytes: Vec<u8> = vals.iter().map(|&v| v.clamp(0, 255) as u8).collect();
            upload_rgba8_mipmapped(device, queue, lbl, w, h, &bytes, srgb, norm)
        };
        let (bw, bh, fw, fh) = (bark_maps.width.max(1) as u32, bark_maps.height.max(1) as u32, foliage_maps.width.max(1) as u32, foliage_maps.height.max(1) as u32);
        let botanical_bark_albedo = up_map("world.botanical.ponderosa_bark_albedo", bw, bh, &bark_maps.albedo_rgba, true, false);
        let botanical_bark_normal = up_map("world.botanical.ponderosa_bark_normal", bw, bh, &bark_maps.normal_rgba, false, true);
        let botanical_bark_roughness_ao = up_map("world.botanical.ponderosa_bark_roughness_ao", bw, bh, &bark_maps.roughness_ao_rgba, false, false);
        let botanical_foliage_albedo = up_map("world.botanical.ponderosa_foliage_albedo", fw, fh, &foliage_maps.albedo_rgba, true, false);
        let botanical_foliage_normal = up_map("world.botanical.ponderosa_foliage_normal", fw, fh, &foliage_maps.normal_rgba, false, true);
        let botanical_foliage_roughness_ao = up_map("world.botanical.ponderosa_foliage_roughness_ao", fw, fh, &foliage_maps.roughness_ao_rgba, false, false);
        let bark_views = [botanical_bark_albedo.create_view(&Default::default()), botanical_bark_normal.create_view(&Default::default()), botanical_bark_roughness_ao.create_view(&Default::default())];
        let foliage_views = [botanical_foliage_albedo.create_view(&Default::default()), botanical_foliage_normal.create_view(&Default::default()), botanical_foliage_roughness_ao.create_view(&Default::default())];
        let prospect_t_green = foliage_maps.prospect_transmittance_green as f32;

        let mut assets = Vec::with_capacity(manifest.assets.len() + 3);
        let mut asset_cast_far_shadow = Vec::with_capacity(manifest.assets.len() + 3);
        for spec in &manifest.assets {
            let filter = if spec.mesh_indices.is_empty() { None } else { Some(spec.mesh_indices.as_slice()) };
            assets.push(load_gltf_asset(device, queue, material_bgl, defaults, &resolve_asset_path(&spec.model_path)?, filter)?);
            asset_cast_far_shadow.push(spec.cast_far_shadow);
        }
        let proc_tree_base_index = assets.len();
        let mut proc_tree_infos = Vec::with_capacity(3);
        for (species_kind, seed_value) in [(0i64, 2026i64), (1i64, 4099i64), (2i64, 7177i64)] {
            let (proc_asset, info) = upload_procedural_tree_asset(device, queue, material_bgl, defaults, species_kind, seed_value, [&bark_views[0], &bark_views[1], &bark_views[2]], [&foliage_views[0], &foliage_views[1], &foliage_views[2]], prospect_t_green);
            assets.push(proc_asset);
            asset_cast_far_shadow.push(true);
            proc_tree_infos.push(info);
        }

        let (terrain_primitive, terrain_material) = build_manifest_terrain(device, queue, material_bgl, defaults, manifest)?;
        let (valley_skirt_primitive, valley_skirt_material) = build_manifest_valley_skirt(device, queue, material_bgl, defaults, manifest)?;
        let (water_primitive, water_material) = if manifest.hydrology.active {
            let (p, m) = build_manifest_water(device, queue, material_bgl, defaults, manifest); (Some(p), Some(m))
        } else { (None, None) };
        let (massif_primitive, massif_material, massif_dem_texture, massif_dem_view, massif_dem_dims, massif_dem_grid) = if manifest.massif.enabled {
            let (p, m, dt, dv, dims, grid) = build_manifest_massif(device, queue, material_bgl, defaults, &manifest.massif)?;
            (Some(p), Some(m), dt, dv, dims, grid)
        } else {
            let (dt, dv) = upload_dem_r32f_texture(device, queue, 2, 2, &[0.0f32; 4]);
            (None, None, dt, dv, (2, 2), vec![0.0f32; 4])
        };
        let massif_params = [
            manifest.massif.center_x, manifest.massif.center_z,
            manifest.massif.span_x, manifest.massif.span_z,
            manifest.massif.base_y, manifest.massif.peak_relief,
        ];
        let terrain_params = [
            manifest.terrain.undulation_primary, manifest.terrain.undulation_secondary,
            manifest.terrain.flank_start, manifest.terrain.flank_slope,
        ];
        let (campfire_world_pos, campfire_primitive, campfire_material) = if manifest.campfire.enabled {
            let (pos, p, m) = build_manifest_campfire(device, queue, material_bgl, defaults, manifest); (pos, Some(p), Some(m))
        } else { (Vec3::ZERO, None, None) };

        let terrain_instance = [InstanceRaw::from_matrix(Mat4::IDENTITY, Vec3::ONE)];
        let terrain_instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("world.terrain.instance"), size: std::mem::size_of::<InstanceRaw>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        queue.write_buffer(&terrain_instance_buffer, 0, bytemuck::cast_slice(&terrain_instance));

        let (fate_terrain, fate_hydrology) = (manifest.fate_terrain(), manifest.fate_hydrology());
        let mut grouped: HashMap<(usize, usize), Vec<(InstanceRaw, Vec<f64>)>> = HashMap::new();
        for p in &manifest.placements {
            if p.asset_index >= assets.len() || assets[p.asset_index].mesh_min_y.is_empty() { continue; }
            let asset = &assets[p.asset_index];
            let mesh_idx = p.mesh_index % asset.mesh_min_y.len();
            let cols_rc = crate::compute_placement_transform_columns(
                p.x as f64, p.z as f64, asset.mesh_min_y[mesh_idx] as f64, p.sink_offset as f64,
                p.scale[0] as f64, p.scale[1] as f64, p.scale[2] as f64,
                p.yaw as f64, p.tilt_x as f64, p.tilt_z as f64, &fate_terrain, &fate_hydrology,
            );
            let cols: Vec<f64> = cols_rc.borrow().clone();
            let mut m = [0.0f32; 16];
            for (dst, &src) in m.iter_mut().zip(cols.iter()) { *dst = src as f32; }
            let model = Mat4::from_cols_array(&m);
            grouped.entry((p.asset_index, mesh_idx)).or_default().push((InstanceRaw::from_matrix(model, Vec3::from(p.tint)), cols));
        }

        // Pure-Fate deterministic 3D ground clutter (submerged riverbed cobbles, wet-bank stones,
        // fallen conifer branches, damp cushion moss, and organically clumped bunchgrass)
        let find_asset = |id: &str| manifest.assets.iter().position(|a| a.identifier == id);
        let clutter_assets = [
            find_asset("volcanic-creek-cobble"), find_asset("lichen-river-stone"), find_asset("fallen-conifer-branches"),
            find_asset("cushion-moss"), find_asset("montane-bunchgrass"), find_asset("fine-montane-grass"),
            find_asset("western-bracken-fern"), find_asset("andesite-boulders-primary"), find_asset("montane-understory-shrub"),
        ];
        if manifest.hydrology.active {
            let c = crate::build_world_ground_clutter(manifest.campfire.position[0] as f64, manifest.campfire.position[2] as f64, &fate_hydrology);
            for i in 0..c.kinds.len() {
                let Some(asset_idx) = clutter_assets.get(c.kinds[i] as usize).copied().flatten() else { continue };
                if asset_idx >= assets.len() || assets[asset_idx].mesh_min_y.is_empty() { continue; }
                let asset = &assets[asset_idx];
                let mesh_idx = i % asset.mesh_min_y.len();
                let cols_rc = crate::compute_placement_transform_columns(
                    c.positions_x[i], c.positions_z[i], asset.mesh_min_y[mesh_idx] as f64, c.sink_offsets[i],
                    c.scales_x[i], c.scales_y[i], c.scales_z[i], c.yaws[i], 0.0, 0.0, &fate_terrain, &fate_hydrology,
                );
                let cols: Vec<f64> = cols_rc.borrow().clone();
                let mut m = [0.0f32; 16];
                for (dst, &src) in m.iter_mut().zip(cols.iter()) { *dst = src as f32; }
                let tint = Vec3::new(c.tints_r[i] as f32, c.tints_g[i] as f32, c.tints_b[i] as f32);
                grouped.entry((asset_idx, mesh_idx)).or_default().push((InstanceRaw::from_matrix(Mat4::from_cols_array(&m), tint), cols));
            }
        }

        // Live pure-Fate procedural Shasta grove placements (Ponderosa Pine, Red Fir, Black Oak)
        {
            let grove = crate::build_procedural_shasta_grove_placements();
            let slots = grove.species_slots.to_vec_copy();
            let gpx = grove.positions_x.to_vec_copy();
            let gpz = grove.positions_z.to_vec_copy();
            let gyaws = grove.yaws.to_vec_copy();
            let gscales = grove.scales.to_vec_copy();
            let gtr = grove.tints_r.to_vec_copy();
            let gtg = grove.tints_g.to_vec_copy();
            let gtb = grove.tints_b.to_vec_copy();
            for i in 0..slots.len() {
                let asset_idx = proc_tree_base_index + (slots[i].clamp(0, 2) as usize);
                if asset_idx >= assets.len() || assets[asset_idx].mesh_min_y.is_empty() { continue; }
                let asset = &assets[asset_idx];
                let cols_rc = crate::compute_placement_transform_columns(
                    gpx[i], gpz[i], asset.mesh_min_y[0] as f64, -0.06,
                    gscales[i], gscales[i], gscales[i], gyaws[i], 0.0, 0.0, &fate_terrain, &fate_hydrology,
                );
                let cols: Vec<f64> = cols_rc.borrow().clone();
                let mut m = [0.0f32; 16];
                for (dst, &src) in m.iter_mut().zip(cols.iter()) { *dst = src as f32; }
                let model = Mat4::from_cols_array(&m);
                let tint = Vec3::new(gtr[i] as f32, gtg[i] as f32, gtb[i] as f32);
                grouped.entry((asset_idx, 0)).or_default().push((InstanceRaw::from_matrix(model, tint), cols));
            }
        }

        let mut keys: Vec<(usize, usize)> = grouped.keys().copied().collect();
        keys.sort_unstable();
        let mut batches = Vec::new();
        let mut solid_colliders: Vec<SolidCollider> = Vec::new();
        for (asset_index, mesh_index) in keys {
            let entries = &grouped[&(asset_index, mesh_index)];
            if entries.is_empty() { continue; }
            let asset = &assets[asset_index];
            let (start, end) = asset.mesh_primitive_ranges[mesh_index];
            let id_lower = manifest.assets.get(asset_index).map(|a| a.identifier.to_ascii_lowercase()).unwrap_or_default();
            let is_rock = id_lower.contains("rock") || id_lower.contains("stone") || id_lower.contains("boulder") || id_lower.contains("cobble");
            let is_wood = id_lower.contains("log") || id_lower.contains("stump");
            let is_tree = asset_index >= proc_tree_base_index
                || id_lower.contains("pine") || id_lower.contains("fir") || id_lower.contains("cedar")
                || id_lower.contains("oak") || id_lower.contains("spruce") || id_lower.contains("tree");
            if (is_rock || is_wood || is_tree) && start < end {
                let mut lmin = Vec3::splat(f32::INFINITY);
                let mut lmax = Vec3::splat(f32::NEG_INFINITY);
                for prim_idx in start..end {
                    lmin = lmin.min(asset.primitives[prim_idx].min_bounds);
                    lmax = lmax.max(asset.primitives[prim_idx].max_bounds);
                }
                if lmin.is_finite() && lmax.is_finite() {
                    let corners = [
                        Vec3::new(lmin.x, lmin.y, lmin.z), Vec3::new(lmax.x, lmin.y, lmin.z),
                        Vec3::new(lmin.x, lmax.y, lmin.z), Vec3::new(lmax.x, lmax.y, lmin.z),
                        Vec3::new(lmin.x, lmin.y, lmax.z), Vec3::new(lmax.x, lmin.y, lmax.z),
                        Vec3::new(lmin.x, lmax.y, lmax.z), Vec3::new(lmax.x, lmax.y, lmax.z),
                    ];
                    for (inst, _) in entries {
                        let mat = Mat4::from_cols_array_2d(&[inst.model_col_0, inst.model_col_1, inst.model_col_2, inst.model_col_3]);
                        let mut wmin = Vec3::splat(f32::INFINITY);
                        let mut wmax = Vec3::splat(f32::NEG_INFINITY);
                        for &c in &corners {
                            let wc = mat.transform_point3(c);
                            wmin = wmin.min(wc);
                            wmax = wmax.max(wc);
                        }
                        if is_tree {
                            let cap = crate::extract_trunk_capsule_collider_host(
                                wmin.x as f64, wmin.y as f64, wmin.z as f64,
                                wmax.x as f64, wmax.y as f64, wmax.z as f64,
                            );
                            solid_colliders.push(SolidCollider {
                                center: Vec3::new(cap.center_x as f32, cap.center_y as f32, cap.center_z as f32),
                                half_extents: Vec3::new(cap.half_extent_x as f32, cap.half_extent_y as f32, cap.half_extent_z as f32),
                                is_rock: false,
                            });
                        } else {
                            let he = (wmax - wmin) * 0.42;
                            if he.x.max(he.y).max(he.z) >= 0.14 {
                                solid_colliders.push(SolidCollider {
                                    center: (wmin + wmax) * 0.5,
                                    half_extents: he,
                                    is_rock: is_rock || is_wood,
                                });
                            }
                        }
                    }
                }
            }
            let raw_instances: Vec<InstanceRaw> = entries.iter().map(|e| e.0).collect();
            let buf_size = (raw_instances.len() * std::mem::size_of::<InstanceRaw>()) as u64;
            let mk_buf = |lbl: &str| {
                let b = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(lbl), size: buf_size, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
                });
                queue.write_buffer(&b, 0, bytemuck::cast_slice(&raw_instances));
                b
            };
            for primitive_index in start..end {
                let prim = &asset.primitives[primitive_index];
                let (mut cx, mut cy, mut cz, mut rad) = (
                    Vec::with_capacity(entries.len()), Vec::with_capacity(entries.len()),
                    Vec::with_capacity(entries.len()), Vec::with_capacity(entries.len()),
                );
                for (_, cols) in entries {
                    let sp = crate::compute_world_bounding_sphere(
                        prim.min_bounds.x as f64, prim.min_bounds.y as f64, prim.min_bounds.z as f64,
                        prim.max_bounds.x as f64, prim.max_bounds.y as f64, prim.max_bounds.z as f64, cols,
                    );
                    cx.push(sp[0]); cy.push(sp[1]); cz.push(sp[2]); rad.push(sp[3]);
                }
                let n = cx.len().max(1) as f64;
                let batch_center = Vec3::new((cx.iter().sum::<f64>() / n) as f32, (cy.iter().sum::<f64>() / n) as f32, (cz.iter().sum::<f64>() / n) as f32);
                batches.push(DrawBatch {
                    asset_index, primitive_index, instance_buffer: mk_buf("world.inst.main"), shadow_c0_buffer: mk_buf("world.inst.c0"), shadow_c1_buffer: mk_buf("world.inst.c1"),
                    instance_count: raw_instances.len() as u32, instances: raw_instances.clone(), batch_center, sphere_cx: cx, sphere_cy: cy, sphere_cz: cz, sphere_r: rad,
                });
            }
        }

        // Pure-Fate 256x512 RGBA32F creek bathymetry + rock obstacle mask for 2D SWE compute simulator
        let creek_boxes: Vec<crate::SolidBoxCollider> = solid_colliders.iter().filter(|c| {
            c.is_rock && c.center.z >= -32.0 && c.center.z <= 20.0 && (c.center.x - manifest.creek_center_x(c.center.z)).abs() <= 4.2
        }).map(|c| crate::SolidBoxCollider {
            center_x: c.center.x as f64, center_y: c.center.y as f64, center_z: c.center.z as f64,
            half_extent_x: c.half_extents.x as f64, half_extent_y: c.half_extents.y as f64, half_extent_z: c.half_extents.z as f64,
        }).collect();
        let bed_f32: Vec<f32> = crate::build_water_bathymetry_rgba(WATER_SIM_W as i64, WATER_SIM_H as i64, &fate_terrain, &fate_hydrology, &creek_boxes)
            .to_vec_copy().into_iter().map(|v| v as f32).collect();
        let water_bed_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("world.water_bed_rgba32f"),
            size: wgpu::Extent3d { width: WATER_SIM_W, height: WATER_SIM_H, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &water_bed_texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            bytemuck::cast_slice(&bed_f32),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(WATER_SIM_W * 16), rows_per_image: Some(WATER_SIM_H) },
            wgpu::Extent3d { width: WATER_SIM_W, height: WATER_SIM_H, depth_or_array_layers: 1 },
        );
        let water_bed_view = water_bed_texture.create_view(&wgpu::TextureViewDescriptor::default());

        // Metal-3 hardware RT shadow BLAS + TLAS from pure-Fate `build_rt_shadow_proxy_positions`
        let (rt_shadow_blas, rt_shadow_tlas, rt_shadow_vertex_buf, rt_shadow_tri_count) =
            if device.features().contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY) {
                let col_boxes: Vec<crate::SolidBoxCollider> = solid_colliders.iter().map(|c| crate::SolidBoxCollider {
                    center_x: c.center.x as f64, center_y: c.center.y as f64, center_z: c.center.z as f64,
                    half_extent_x: c.half_extents.x as f64, half_extent_y: c.half_extents.y as f64, half_extent_z: c.half_extents.z as f64,
                }).collect();
                let col_rock: Vec<bool> = solid_colliders.iter().map(|c| c.is_rock).collect();
                let rt_flat: Vec<f32> = crate::build_rt_shadow_proxy_positions(&fate_terrain, &fate_hydrology, &col_boxes, &col_rock)
                    .to_vec_copy().into_iter().map(|v| v as f32).collect();
                let vert_count = (rt_flat.len() / 3) as u32;
                let tri_count = vert_count / 3;
                let vertex_bytes: &[u8] = bytemuck::cast_slice(&rt_flat);
                let vertex_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("world.rt_shadow_vertices"), size: vertex_bytes.len().max(36) as u64,
                    usage: wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
                });
                queue.write_buffer(&vertex_buf, 0, vertex_bytes);
                let size_desc = wgpu::BlasTriangleGeometrySizeDescriptor {
                    vertex_format: wgpu::VertexFormat::Float32x3, vertex_count: vert_count, index_format: None, index_count: None,
                    flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
                };
                let blas = device.create_blas(
                    &wgpu::CreateBlasDescriptor { label: Some("world.rt_shadow_blas"), flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE, update_mode: wgpu::AccelerationStructureUpdateMode::Build },
                    wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![size_desc.clone()] },
                );
                let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
                    label: Some("world.rt_shadow_tlas"), max_instances: 1, flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE, update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                });
                tlas[0] = Some(wgpu::TlasInstance::new(&blas, [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], 0, 0xFF));
                let blas_entry = wgpu::BlasBuildEntry {
                    blas: &blas,
                    geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                        size: &size_desc, vertex_buffer: &vertex_buf, first_vertex: 0, vertex_stride: 12,
                        index_buffer: None, first_index: None, transform_buffer: None, transform_buffer_offset: None,
                    }]),
                };
                let mut rt_enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("world.rt_shadow_as_build") });
                rt_enc.build_acceleration_structures(&[blas_entry], &[]);
                queue.submit(Some(rt_enc.finish()));
                let mut tlas_enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("world.rt_shadow_tlas_build") });
                tlas_enc.build_acceleration_structures(&[], std::iter::once(&tlas));
                queue.submit(Some(tlas_enc.finish()));
                (Some(blas), Some(tlas), Some(vertex_buf), tri_count)
            } else { (None, None, None, 0) };

        let botanical_foliage_tint = [
            0.94_f32,
            (0.98 + prospect_t_green * 0.12).clamp(0.94, 1.06),
            0.90_f32,
            prospect_t_green.clamp(0.05, 0.45),
        ];
        let botanical_summary = format!(
            "{} {}x{} bark(luma={:.3}, rough={:.3}) + PROSPECT-D foliage(T_green={:.3}, rough={:.3}) | Live Procedural Trees: {} | MetalRT shadow TLAS={} tris",
            bark_maps.species_name, bw, bh, bark_maps.mean_albedo_luma, bark_maps.mean_roughness,
            foliage_maps.prospect_transmittance_green, foliage_maps.mean_roughness,
            proc_tree_infos.join(", "), rt_shadow_tri_count,
        );
        println!("Botanical & Wave 3 RT scene init: {botanical_summary}");

        Ok(Self {
            lighting: manifest.lighting.clone(), campfire: manifest.campfire.clone(), campfire_world_pos,
            asset_cast_far_shadow, assets, terrain_primitive, terrain_material, terrain_instance_buffer,
            valley_skirt_primitive, valley_skirt_material,
            water_primitive, water_material, water_bed_texture, water_bed_view, solid_colliders,
            massif_primitive, massif_material,
            massif_dem_texture, massif_dem_view, massif_dem_dims, massif_dem_grid, massif_params, terrain_params,
            campfire_primitive, campfire_material, batches,
            rt_shadow_blas, rt_shadow_tlas, _rt_shadow_vertex_buf: rt_shadow_vertex_buf, rt_shadow_tri_count,
            botanical_bark_albedo,
            botanical_bark_normal,
            botanical_bark_roughness_ao,
            botanical_foliage_albedo,
            botanical_foliage_normal,
            botanical_foliage_roughness_ao,
            botanical_foliage_tint,
            botanical_summary,
        })
    }

    /// Solid sphere-vs-world collision resolver delegated to pure-Fate `resolve_world_camera_collision`.
    /// Samples a 5-point footprint around `(x, z)` so coarse outer valley triangles and steep Mount Shasta
    /// DEM slopes can never drop the camera underground, and keeps `(x, z)` inside valid world bounds.
    pub fn resolve_camera_collision(&self, manifest: &WorldManifest, pos: Vec3) -> Vec3 {
        let cx = pos.x.clamp(-4200.0, 4200.0);
        let cz = pos.z.clamp(-4200.0, 4200.0);
        let outer = cx.abs() > 110.0 || cz.abs() > 110.0;
        let pad = if outer { 1.6 } else { 0.35 };
        let h0 = self.surface_height(manifest, cx, cz);
        let h1 = self.surface_height(manifest, cx + pad, cz);
        let h2 = self.surface_height(manifest, cx - pad, cz);
        let h3 = self.surface_height(manifest, cx, cz + pad);
        let h4 = self.surface_height(manifest, cx, cz - pad);
        let ground_y = h0.max(h1).max(h2).max(h3).max(h4) as f64 + if outer { 0.85 } else { 0.0 };
        let boxes: Vec<crate::SolidBoxCollider> = self.solid_colliders.iter().map(|c| crate::SolidBoxCollider {
            center_x: c.center.x as f64, center_y: c.center.y as f64, center_z: c.center.z as f64,
            half_extent_x: c.half_extents.x as f64, half_extent_y: c.half_extents.y as f64, half_extent_z: c.half_extents.z as f64,
        }).collect();
        let resolved = crate::resolve_world_camera_collision(cx as f64, pos.y as f64, cz as f64, 0.18, ground_y, &boxes);
        Vec3::new(resolved.x as f32, resolved.y as f32, resolved.z as f32)
    }

    /// Exact ground elevation across the clearing, 9 km valley skirt, and USGS 3DEP Mount Shasta DEM
    /// delegated to pure-Fate `evaluate_massif_dem_surface_height`.
    pub fn surface_height(&self, manifest: &WorldManifest, x: f32, z: f32) -> f32 {
        let base_y = manifest.terrain_height(x, z) as f64;
        let (dw, dh) = (self.massif_dem_dims.0 as i64, self.massif_dem_dims.1 as i64);
        let [cx, cz, sx, sz, mb, relief] = self.massif_params;
        let samples: Vec<f64> = self.massif_dem_grid.iter().map(|&v| v as f64).collect();
        crate::evaluate_massif_dem_surface_height(
            x as f64, z as f64, base_y,
            cx as f64, cz as f64, sx as f64, sz as f64, mb as f64, relief as f64,
            dw, dh, &samples,
        ) as f32
    }
}
