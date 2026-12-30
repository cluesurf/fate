use bytemuck::{Pod, Zeroable};

pub const MSAA_SAMPLE_COUNT: u32 = 1;
pub const SHADOW_MAP_SIZE: u32 = 2048;
pub const SHADOW_CASCADE_COUNT: u32 = 2;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct FrameUniform {
    pub view_projection: [[f32; 4]; 4],
    pub inverse_view_projection: [[f32; 4]; 4],
    pub light_view_projection_0: [[f32; 4]; 4],
    pub light_view_projection_1: [[f32; 4]; 4],
    pub camera_position: [f32; 4],
    pub sun_direction: [f32; 4],
    pub sun_color: [f32; 4],
    pub fog_color: [f32; 4],
    pub render_params: [f32; 4],
    pub viewport_size: [f32; 4],
    pub campfire_position: [f32; 4],
    pub campfire_color: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct MaterialUniform {
    pub base_color_factor: [f32; 4],
    pub pbr_factors: [f32; 4],
    pub foliage_params: [f32; 4],
    pub emissive_factor: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct ShadowCascadeUniform {
    pub light_view_projection: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct CompositeUniform {
    pub exposure: f32,
    pub hud_enabled: f32,
    pub vignette_strength: f32,
    pub padding: f32,
}

/// Explicit Render Dependency Graph targets for unified 3D HDR + 2D Vello composition.
#[allow(dead_code)]
pub struct RenderGraphTargets {
    pub width: u32,
    pub height: u32,
    pub render_width: u32,
    pub render_height: u32,
    pub hdr_resolve_texture: wgpu::Texture,
    pub hdr_resolve_view: wgpu::TextureView,
    pub depth_texture: wgpu::Texture,
    pub depth_view: wgpu::TextureView,
    pub scene_color_copy_texture: wgpu::Texture,
    pub scene_color_copy_view: wgpu::TextureView,
    pub scene_depth_copy_texture: wgpu::Texture,
    pub scene_depth_copy_view: wgpu::TextureView,
    pub shadow_texture: wgpu::Texture,
    pub shadow_array_view: wgpu::TextureView,
    pub shadow_cascade_views: [wgpu::TextureView; 2],
    pub overlay_2d_texture: wgpu::Texture,
    pub overlay_2d_view: wgpu::TextureView,
    // Wave 2 GPU targets: quarter-res Halton clouds, 8-byte far-forest micro-splats,
    // 4x4 dual-surface Light Points, and ping-pong Halton TAA history.
    pub cloud_quarter_texture: wgpu::Texture,
    pub cloud_quarter_view: wgpu::TextureView,
    pub cloud_resolved_textures: [wgpu::Texture; 2],
    pub cloud_resolved_views: [wgpu::TextureView; 2],
    pub far_forest_color_texture: wgpu::Texture,
    pub far_forest_color_view: wgpu::TextureView,
    pub far_forest_depth_buf: wgpu::Buffer,
    pub far_forest_winner_buf: wgpu::Buffer,
    pub light_points_records_buf: wgpu::Buffer,
    pub light_points_texture: wgpu::Texture,
    pub light_points_view: wgpu::TextureView,
    pub taa_history_textures: [wgpu::Texture; 2],
    pub taa_history_views: [wgpu::TextureView; 2],
    // Wave 3 GPU targets: Bend Studio contact shadows, 4-cascade world-locked
    // 16x16 octahedral Probe GI field + packed GI/shadow resolve, and Metal-3
    // hardware `wgpu_ray_query` adaptive sun shadow ping-pong textures.
    pub contact_shadow_texture: wgpu::Texture,
    pub contact_shadow_view: wgpu::TextureView,
    pub probe_gi_records_buf: wgpu::Buffer,
    pub gi_shadow_texture: wgpu::Texture,
    pub gi_shadow_view: wgpu::TextureView,
    pub rt_shadow_textures: [wgpu::Texture; 2],
    pub rt_shadow_views: [wgpu::TextureView; 2],
}

impl RenderGraphTargets {
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let rdg_plan = crate::build_render_graph_target_plan(width as i64, height as i64, 0.67);
        let (render_width, render_height) = ((rdg_plan.render_width as u32).max(1), (rdg_plan.render_height as u32).max(1));

        let hdr_resolve_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rdg.hdr_resolved_color"),
            size: wgpu::Extent3d { width: render_width, height: render_height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: MSAA_SAMPLE_COUNT, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
        });
        let hdr_resolve_view = hdr_resolve_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let depth_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rdg.depth_main"),
            size: wgpu::Extent3d { width: render_width, height: render_height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: MSAA_SAMPLE_COUNT, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
        });
        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let scene_color_copy_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rdg.scene_color_copy"),
            size: wgpu::Extent3d { width: render_width, height: render_height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        });
        let scene_color_copy_view = scene_color_copy_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let scene_depth_copy_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rdg.scene_depth_copy"),
            size: wgpu::Extent3d { width: render_width, height: render_height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        });
        let scene_depth_copy_view = scene_depth_copy_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("rdg.scene_depth_copy_view"), aspect: wgpu::TextureAspect::DepthOnly, ..Default::default()
        });

        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rdg.shadow_cascades"),
            size: wgpu::Extent3d { width: SHADOW_MAP_SIZE, height: SHADOW_MAP_SIZE, depth_or_array_layers: SHADOW_CASCADE_COUNT },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        });
        let shadow_array_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("rdg.shadow_array_view"), dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default()
        });
        let shadow_cascade_0 = shadow_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("rdg.shadow_cascade_0"), dimension: Some(wgpu::TextureViewDimension::D2),
            base_array_layer: 0, array_layer_count: Some(1), ..Default::default()
        });
        let shadow_cascade_1 = shadow_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("rdg.shadow_cascade_1"), dimension: Some(wgpu::TextureViewDimension::D2),
            base_array_layer: 1, array_layer_count: Some(1), ..Default::default()
        });

        let overlay_2d_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rdg.vello_2d_overlay"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        });
        let overlay_2d_view = overlay_2d_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let mk_rgba16_rw = |lbl: &str, w: u32, h: u32| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(lbl),
                size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (tex, view)
        };
        let quarter_w = render_width.max(1);
        let quarter_h = render_height.max(1);
        let (cloud_quarter_texture, cloud_quarter_view) = mk_rgba16_rw("rdg.cloud_quarter", quarter_w, quarter_h);
        let (cloud_res_0, cloud_res_v0) = mk_rgba16_rw("rdg.cloud_resolved.0", render_width, render_height);
        let (cloud_res_1, cloud_res_v1) = mk_rgba16_rw("rdg.cloud_resolved.1", render_width, render_height);
        let (far_forest_color_texture, far_forest_color_view) = mk_rgba16_rw("rdg.far_forest_color", render_width, render_height);
        let pixel_count = (render_width as u64) * (render_height as u64);
        let far_forest_depth_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rdg.far_forest_depth"),
            size: (pixel_count * 4).max(16),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let far_forest_winner_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rdg.far_forest_winner"),
            size: (pixel_count * 4).max(16),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lp_plan = crate::plan_light_points_frame(render_width as i64, render_height as i64);
        let light_points_records_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rdg.light_points_records"),
            size: ((lp_plan.record_count.max(1) as u64) * 48).max(48),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let (light_points_texture, light_points_view) = mk_rgba16_rw("rdg.light_points_ao", render_width, render_height);
        let (taa_0, taa_v0) = mk_rgba16_rw("rdg.taa_history.0", render_width, render_height);
        let (taa_1, taa_v1) = mk_rgba16_rw("rdg.taa_history.1", render_width, render_height);
        let (contact_shadow_texture, contact_shadow_view) = mk_rgba16_rw("rdg.contact_shadows", render_width, render_height);
        let probe_gi_records_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rdg.probe_gi_records"),
            size: 65_536,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let (gi_shadow_texture, gi_shadow_view) = mk_rgba16_rw("rdg.gi_shadow_combined", render_width, render_height);
        let (rt_0, rt_v0) = mk_rgba16_rw("rdg.rt_shadow.0", render_width, render_height);
        let (rt_1, rt_v1) = mk_rgba16_rw("rdg.rt_shadow.1", render_width, render_height);

        Self {
            width, height, render_width, render_height, hdr_resolve_texture, hdr_resolve_view,
            depth_texture, depth_view, scene_color_copy_texture, scene_color_copy_view,
            scene_depth_copy_texture, scene_depth_copy_view, shadow_texture, shadow_array_view,
            shadow_cascade_views: [shadow_cascade_0, shadow_cascade_1], overlay_2d_texture, overlay_2d_view,
            cloud_quarter_texture, cloud_quarter_view,
            cloud_resolved_textures: [cloud_res_0, cloud_res_1],
            cloud_resolved_views: [cloud_res_v0, cloud_res_v1],
            far_forest_color_texture, far_forest_color_view,
            far_forest_depth_buf, far_forest_winner_buf,
            light_points_records_buf, light_points_texture, light_points_view,
            taa_history_textures: [taa_0, taa_1],
            taa_history_views: [taa_v0, taa_v1],
            contact_shadow_texture, contact_shadow_view,
            probe_gi_records_buf, gi_shadow_texture, gi_shadow_view,
            rt_shadow_textures: [rt_0, rt_1],
            rt_shadow_views: [rt_v0, rt_v1],
        }
    }
}

pub struct FrameBudgetGovernor {
    state: crate::FrameGovernorState,
}

impl FrameBudgetGovernor {
    pub fn new() -> Self { Self { state: crate::make_frame_governor(16.6667) } }
    pub fn record_frame_seconds(&mut self, delta_seconds: f32) {
        self.state = crate::record_frame_sample(&self.state, (delta_seconds * 1000.0).clamp(0.5, 250.0) as f64);
    }
    pub fn smoothed_frame_ms(&self) -> f32 { self.state.smoothed_frame_milliseconds as f32 }
    pub fn smoothed_fps(&self) -> f32 { self.state.frames_per_second as f32 }
}
