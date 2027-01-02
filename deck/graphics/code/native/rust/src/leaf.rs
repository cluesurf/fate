//! Single consolidated bottom-leaf FFI bridge for the pure-`.fate` unified
//! graphics engine (`gpu_leaf`, `host_leaf`, `asset_leaf`, `vello_leaf`,
//! `oidn_leaf`). Zero engine, scene, shader, or rendering logic lives here.

use std::cell::RefCell;
use std::rc::Rc;

pub trait AsI64 {
    fn to_i64_vec(&self) -> Vec<i64>;
    fn with_i64_slice<R>(&self, f: impl FnOnce(&[i64]) -> R) -> R { f(&self.to_i64_vec()) }
}
impl AsI64 for Vec<i64> {
    fn to_i64_vec(&self) -> Vec<i64> { self.clone() }
    fn with_i64_slice<R>(&self, f: impl FnOnce(&[i64]) -> R) -> R { f(self.as_slice()) }
}
impl AsI64 for [i64] {
    fn to_i64_vec(&self) -> Vec<i64> { self.to_vec() }
    fn with_i64_slice<R>(&self, f: impl FnOnce(&[i64]) -> R) -> R { f(self) }
}
impl AsI64 for Rc<RefCell<Vec<i64>>> {
    fn to_i64_vec(&self) -> Vec<i64> { self.borrow().clone() }
    fn with_i64_slice<R>(&self, f: impl FnOnce(&[i64]) -> R) -> R { f(self.borrow().as_slice()) }
}
impl<T: AsI64 + ?Sized> AsI64 for &T {
    fn to_i64_vec(&self) -> Vec<i64> { (*self).to_i64_vec() }
    fn with_i64_slice<R>(&self, f: impl FnOnce(&[i64]) -> R) -> R { (*self).with_i64_slice(f) }
}

pub trait AsF64 {
    fn to_f64_vec(&self) -> Vec<f64>;
    fn with_f64_slice<R>(&self, f: impl FnOnce(&[f64]) -> R) -> R { f(&self.to_f64_vec()) }
}
impl AsF64 for Vec<f64> {
    fn to_f64_vec(&self) -> Vec<f64> { self.clone() }
    fn with_f64_slice<R>(&self, f: impl FnOnce(&[f64]) -> R) -> R { f(self.as_slice()) }
}
impl AsF64 for [f64] {
    fn to_f64_vec(&self) -> Vec<f64> { self.to_vec() }
    fn with_f64_slice<R>(&self, f: impl FnOnce(&[f64]) -> R) -> R { f(self) }
}
impl AsF64 for Rc<RefCell<Vec<f64>>> {
    fn to_f64_vec(&self) -> Vec<f64> { self.borrow().clone() }
    fn with_f64_slice<R>(&self, f: impl FnOnce(&[f64]) -> R) -> R { f(self.borrow().as_slice()) }
}
impl<T: AsF64 + ?Sized> AsF64 for &T {
    fn to_f64_vec(&self) -> Vec<f64> { (*self).to_f64_vec() }
    fn with_f64_slice<R>(&self, f: impl FnOnce(&[f64]) -> R) -> R { (*self).with_f64_slice(f) }
}

pub trait AsStrVec { fn to_str_vec(&self) -> Vec<String>; }
impl AsStrVec for Vec<String> { fn to_str_vec(&self) -> Vec<String> { self.clone() } }
impl AsStrVec for Rc<RefCell<Vec<String>>> { fn to_str_vec(&self) -> Vec<String> { self.borrow().clone() } }
impl<T: AsStrVec + ?Sized> AsStrVec for &T { fn to_str_vec(&self) -> Vec<String> { (*self).to_str_vec() } }

pub struct SlotTable<T> { slots: Vec<Option<T>>, free: Vec<usize> }
impl<T> Default for SlotTable<T> { fn default() -> Self { Self { slots: Vec::new(), free: Vec::new() } } }
impl<T> SlotTable<T> {
    pub fn push(&mut self, val: T) -> i64 {
        if let Some(i) = self.free.pop() { self.slots[i] = Some(val); i as i64 }
        else { let i = self.slots.len(); self.slots.push(Some(val)); i as i64 }
    }
    pub fn get(&self, id: i64) -> Option<&T> { usize::try_from(id).ok().and_then(|i| self.slots.get(i))?.as_ref() }
    pub fn get_mut(&mut self, id: i64) -> Option<&mut T> { usize::try_from(id).ok().and_then(|i| self.slots.get_mut(i))?.as_mut() }
    pub fn take(&mut self, id: i64) -> Option<T> {
        let i = usize::try_from(id).ok()?;
        let val = self.slots.get_mut(i)?.take()?;
        self.free.push(i);
        Some(val)
    }
    pub fn take_in_place(&mut self, id: i64) -> Option<T> { usize::try_from(id).ok().and_then(|i| self.slots.get_mut(i))?.take() }
    pub fn set(&mut self, id: i64, val: T) { if let Ok(i) = usize::try_from(id) { if let Some(slot) = self.slots.get_mut(i) { *slot = Some(val); } } }
}

pub mod gpu_leaf {
    use super::{AsF64, AsI64, SlotTable};
    use std::cell::RefCell;
    use std::sync::{Mutex, OnceLock};

    struct DevSlot { device: wgpu::Device, queue: Option<wgpu::Queue>, has_ts: bool, ts_period: f32 }
    struct EncProfile {
        query_set: wgpu::QuerySet,
        resolve_buf: wgpu::Buffer,
        staging_buf: wgpu::Buffer,
        passes: Vec<(String, u32, u32)>,
        next_slot: u32,
    }
    struct EncSlot { encoder: wgpu::CommandEncoder, profile: Option<EncProfile> }
    fn gpu_profile_enabled() -> bool {
        static E: OnceLock<bool> = OnceLock::new();
        *E.get_or_init(|| std::env::var("CLUESURF_GPU_PROFILE").map(|v| v == "1" || v == "true").unwrap_or(false))
    }
    thread_local! { static SCOPES: RefCell<Vec<wgpu::ErrorScopeGuard>> = const { RefCell::new(Vec::new()) }; }

    #[derive(Default)]
    struct Store {
        devices: SlotTable<DevSlot>,
        buffers: SlotTable<wgpu::Buffer>,
        textures: SlotTable<wgpu::Texture>,
        views: SlotTable<wgpu::TextureView>,
        samplers: SlotTable<wgpu::Sampler>,
        shaders: SlotTable<wgpu::ShaderModule>,
        bgls: SlotTable<wgpu::BindGroupLayout>,
        bgs: SlotTable<wgpu::BindGroup>,
        cpipes: SlotTable<wgpu::ComputePipeline>,
        rpipes: SlotTable<wgpu::RenderPipeline>,
        encoders: SlotTable<EncSlot>,
        blases: SlotTable<wgpu::Blas>,
        tlases: SlotTable<wgpu::Tlas>,
    }
    fn store() -> &'static Mutex<Store> { static S: OnceLock<Mutex<Store>> = OnceLock::new(); S.get_or_init(|| Mutex::new(Store::default())) }

    fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: 48, step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x3 },
                wgpu::VertexAttribute { offset: 12, shader_location: 1, format: wgpu::VertexFormat::Float32x3 },
                wgpu::VertexAttribute { offset: 24, shader_location: 2, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 40, shader_location: 3, format: wgpu::VertexFormat::Float32x2 },
            ],
        }
    }
    fn instance_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: 80, step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute { offset: 0, shader_location: 4, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 16, shader_location: 5, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 32, shader_location: 6, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 48, shader_location: 7, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 64, shader_location: 8, format: wgpu::VertexFormat::Float32x4 },
            ],
        }
    }
    fn fmt_from(c: i64) -> wgpu::TextureFormat {
        match c {
            0 => wgpu::TextureFormat::Rgba8UnormSrgb, 1 => wgpu::TextureFormat::Rgba8Unorm,
            2 => wgpu::TextureFormat::Bgra8Unorm, 3 => wgpu::TextureFormat::Rgba16Float,
            4 => wgpu::TextureFormat::Rgba32Float, 5 => wgpu::TextureFormat::R32Float,
            6 => wgpu::TextureFormat::Rg32Float, 7 => wgpu::TextureFormat::Rg32Uint,
            _ => wgpu::TextureFormat::Depth32Float,
        }
    }
    pub fn format_code(f: wgpu::TextureFormat) -> i64 {
        match f {
            wgpu::TextureFormat::Rgba8UnormSrgb => 0, wgpu::TextureFormat::Rgba8Unorm => 1,
            wgpu::TextureFormat::Bgra8Unorm => 2, wgpu::TextureFormat::Rgba16Float => 3,
            wgpu::TextureFormat::Rgba32Float => 4, wgpu::TextureFormat::R32Float => 5,
            wgpu::TextureFormat::Rg32Float => 6, wgpu::TextureFormat::Rg32Uint => 7,
            _ => 1,
        }
    }
    fn dim_from(c: i64) -> wgpu::TextureDimension { if c == 2 { wgpu::TextureDimension::D3 } else { wgpu::TextureDimension::D2 } }
    fn vdim_from(c: i64) -> wgpu::TextureViewDimension { match c { 1 => wgpu::TextureViewDimension::D2Array, 2 => wgpu::TextureViewDimension::D3, _ => wgpu::TextureViewDimension::D2 } }
    fn vis_from(b: i64) -> wgpu::ShaderStages {
        let mut s = wgpu::ShaderStages::empty();
        if (b & 1) != 0 { s |= wgpu::ShaderStages::VERTEX; }
        if (b & 2) != 0 { s |= wgpu::ShaderStages::FRAGMENT; }
        if (b & 4) != 0 { s |= wgpu::ShaderStages::COMPUTE; }
        s
    }

    pub fn request_device_for_adapter(adapter: &wgpu::Adapter, label: &str) -> anyhow::Result<(wgpu::Device, wgpu::Queue)> {
        let lim = adapter.limits();
        let has_rt = adapter.features().contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY);
        let has_ts = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let mut req_features = wgpu::Features::empty();
        if has_rt { req_features |= wgpu::Features::EXPERIMENTAL_RAY_QUERY; }
        if has_ts { req_features |= wgpu::Features::TIMESTAMP_QUERY; }
        let mut req_lim = wgpu::Limits {
            max_storage_buffer_binding_size: lim.max_storage_buffer_binding_size, max_buffer_size: lim.max_buffer_size,
            max_texture_dimension_2d: lim.max_texture_dimension_2d, max_texture_array_layers: lim.max_texture_array_layers,
            ..wgpu::Limits::default()
        };
        if has_rt { req_lim = req_lim.using_acceleration_structure_values(lim); }
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some(label), required_features: req_features,
            required_limits: req_lim, experimental_features: if has_rt { unsafe { wgpu::ExperimentalFeatures::enabled() } } else { wgpu::ExperimentalFeatures::disabled() },
            memory_hints: wgpu::MemoryHints::Performance, trace: wgpu::Trace::Off,
        })).map_err(|e| anyhow::anyhow!("Creating wgpu device: {e}"))
    }

    pub fn register_device_queue(device: wgpu::Device, queue: wgpu::Queue) -> i64 {
        let has_ts = device.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let ts_period = queue.get_timestamp_period();
        store().lock().unwrap().devices.push(DevSlot { device, queue: Some(queue), has_ts, ts_period })
    }
    pub fn register_texture_view(view: wgpu::TextureView) -> i64 { store().lock().unwrap().views.push(view) }
    pub fn clone_device_queue_view(dev: i64, view: i64) -> Option<(wgpu::Device, wgpu::Queue, wgpu::TextureView)> {
        let s = store().lock().unwrap();
        let ds = s.devices.get(dev)?;
        Some((ds.device.clone(), ds.queue.as_ref()?.clone(), s.views.get(view)?.clone()))
    }
    pub fn with_device<R>(dev: i64, f: impl FnOnce(&wgpu::Device) -> R) -> Option<R> {
        let s = store().lock().unwrap();
        Some(f(&s.devices.get(dev)?.device))
    }

    pub fn create_headless_device() -> i64 {
        let inst = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance, compatible_surface: None, force_fallback_adapter: false, apply_limit_buckets: false,
        })).expect("GPU adapter");
        let (d, q) = request_device_for_adapter(&adapter, "fate.gpu_leaf").expect("wgpu device");
        register_device_queue(d, q)
    }
    pub fn device_has_ray_query(dev: i64) -> bool { store().lock().unwrap().devices.get(dev).map(|s| s.device.features().contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)).unwrap_or(false) }
    pub fn wgsl(name: String) -> String { crate::embedded_wgsl_source(&name) }
    pub fn push_error_scope(dev: i64) { if let Some(d) = store().lock().unwrap().devices.get(dev) { SCOPES.with(|sc| sc.borrow_mut().push(d.device.push_error_scope(wgpu::ErrorFilter::Validation))); } }
    pub fn pop_error_scope(_dev: i64) -> String { SCOPES.with(|sc| sc.borrow_mut().pop()).and_then(|g| pollster::block_on(g.pop())).map(|e| format!("{e}")).unwrap_or_default() }

    pub fn create_buffer(dev: i64, label: String, byte_size: i64, bits: i64) -> i64 {
        let mut u = wgpu::BufferUsages::empty();
        for (bit, f) in [(1, wgpu::BufferUsages::VERTEX), (2, wgpu::BufferUsages::INDEX), (4, wgpu::BufferUsages::UNIFORM), (8, wgpu::BufferUsages::STORAGE), (16, wgpu::BufferUsages::INDIRECT), (32, wgpu::BufferUsages::COPY_SRC), (64, wgpu::BufferUsages::COPY_DST), (128, wgpu::BufferUsages::MAP_READ), (256, wgpu::BufferUsages::BLAS_INPUT)] { if (bits & bit) != 0 { u |= f; } }
        let mut s = store().lock().unwrap();
        let Some(ds) = s.devices.get(dev) else { return -1; };
        let b = ds.device.create_buffer(&wgpu::BufferDescriptor { label: Some(&label), size: byte_size.max(4) as u64, usage: u, mapped_at_creation: false });
        s.buffers.push(b)
    }
    pub fn write_buffer_f32<S: AsF64>(dev: i64, buf: i64, off: i64, vals: S) {
        let raw: Vec<f32> = vals.with_f64_slice(|sl| sl.iter().map(|&v| v as f32).collect());
        let s = store().lock().unwrap();
        if let (Some(q), Some(b)) = (s.devices.get(dev).and_then(|d| d.queue.as_ref()), s.buffers.get(buf)) { q.write_buffer(b, off.max(0) as u64, bytemuck::cast_slice(&raw)); }
    }
    pub fn write_buffer_u32<S: AsI64>(dev: i64, buf: i64, off: i64, vals: S) {
        let raw: Vec<u32> = vals.with_i64_slice(|sl| sl.iter().map(|&v| v as u32).collect());
        let s = store().lock().unwrap();
        if let (Some(q), Some(b)) = (s.devices.get(dev).and_then(|d| d.queue.as_ref()), s.buffers.get(buf)) { q.write_buffer(b, off.max(0) as u64, bytemuck::cast_slice(&raw)); }
    }
    pub fn write_buffer_mixed<K: AsI64, F: AsF64, U: AsI64>(dev: i64, buf: i64, off: i64, kinds: K, fvals: F, uvals: U) {
        let bytes = kinds.with_i64_slice(|ks| {
            fvals.with_f64_slice(|fs| {
                uvals.with_i64_slice(|us| {
                    let (mut fi, mut ui, mut bytes) = (0usize, 0usize, Vec::with_capacity(ks.len() * 4));
                    for &k in ks {
                        if k == 0 { bytes.extend_from_slice(&(fs.get(fi).copied().unwrap_or(0.0) as f32).to_le_bytes()); fi += 1; }
                        else { bytes.extend_from_slice(&(us.get(ui).copied().unwrap_or(0) as u32).to_le_bytes()); ui += 1; }
                    }
                    bytes
                })
            })
        });
        let s = store().lock().unwrap();
        if let (Some(q), Some(b)) = (s.devices.get(dev).and_then(|d| d.queue.as_ref()), s.buffers.get(buf)) { q.write_buffer(b, off.max(0) as u64, &bytes); }
    }
    pub fn create_texture(dev: i64, label: String, w: i64, h: i64, layers: i64, mips: i64, dim: i64, fmt: i64, bits: i64) -> i64 {
        let mut u = wgpu::TextureUsages::empty();
        for (bit, f) in [(1, wgpu::TextureUsages::COPY_SRC), (2, wgpu::TextureUsages::COPY_DST), (4, wgpu::TextureUsages::TEXTURE_BINDING), (8, wgpu::TextureUsages::STORAGE_BINDING), (16, wgpu::TextureUsages::RENDER_ATTACHMENT)] { if (bits & bit) != 0 { u |= f; } }
        let mut s = store().lock().unwrap();
        let Some(ds) = s.devices.get(dev) else { return -1; };
        let t = ds.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&label), size: wgpu::Extent3d { width: w.max(1) as u32, height: h.max(1) as u32, depth_or_array_layers: layers.max(1) as u32 },
            mip_level_count: mips.max(1) as u32, sample_count: 1, dimension: dim_from(dim), format: fmt_from(fmt), usage: u, view_formats: &[],
        });
        s.textures.push(t)
    }
    pub fn create_view(tex: i64, dim: i64, aspect: i64, base_mip: i64, mip_cnt: i64, base_layer: i64, layer_cnt: i64) -> i64 {
        let mut s = store().lock().unwrap();
        let Some(t) = s.textures.get(tex) else { return -1; };
        let v = t.create_view(&wgpu::TextureViewDescriptor {
            dimension: if dim < 0 { None } else { Some(vdim_from(dim)) },
            aspect: if aspect == 1 { wgpu::TextureAspect::DepthOnly } else { wgpu::TextureAspect::All },
            base_mip_level: base_mip.max(0) as u32, mip_level_count: (mip_cnt > 0).then_some(mip_cnt as u32),
            base_array_layer: base_layer.max(0) as u32, array_layer_count: (layer_cnt > 0).then_some(layer_cnt as u32), ..Default::default()
        });
        s.views.push(v)
    }
    pub fn write_texture_u8<S: AsI64>(dev: i64, tex: i64, w: i64, h: i64, bpp: i64, mip: i64, layer: i64, data: S) {
        let raw: Vec<u8> = data.to_i64_vec().into_iter().map(|v| v.clamp(0, 255) as u8).collect();
        let s = store().lock().unwrap();
        if let (Some(q), Some(t)) = (s.devices.get(dev).and_then(|d| d.queue.as_ref()), s.textures.get(tex)) {
            q.write_texture(wgpu::TexelCopyTextureInfo { texture: t, mip_level: mip.max(0) as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: layer.max(0) as u32 }, aspect: wgpu::TextureAspect::All }, &raw, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((w * bpp) as u32), rows_per_image: Some(h as u32) }, wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 });
        }
    }
    pub fn write_texture_from_image(dev: i64, tex: i64, mip: i64, layer: i64, img_id: i64) -> bool {
        super::asset_leaf::with_image_rgba(img_id, |w, h, raw| {
            let s = store().lock().unwrap();
            if let (Some(q), Some(t)) = (s.devices.get(dev).and_then(|d| d.queue.as_ref()), s.textures.get(tex)) {
                q.write_texture(wgpu::TexelCopyTextureInfo { texture: t, mip_level: mip.max(0) as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: layer.max(0) as u32 }, aspect: wgpu::TextureAspect::All }, raw, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) }, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
                true
            } else { false }
        }).unwrap_or(false)
    }
    pub fn write_texture_from_gltf_image(dev: i64, tex: i64, mip: i64, layer: i64, gltf_id: i64, img_idx: i64) -> bool {
        super::asset_leaf::with_gltf_image_rgba(gltf_id, img_idx, |w, h, raw| {
            let s = store().lock().unwrap();
            if let (Some(q), Some(t)) = (s.devices.get(dev).and_then(|d| d.queue.as_ref()), s.textures.get(tex)) {
                q.write_texture(wgpu::TexelCopyTextureInfo { texture: t, mip_level: mip.max(0) as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: layer.max(0) as u32 }, aspect: wgpu::TextureAspect::All }, raw, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) }, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
                true
            } else { false }
        }).unwrap_or(false)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn upload_gltf_primitive(dev: i64, gltf_id: i64, mi: i64, pi: i64, needs_tangents: bool, lod1_d: i64, lod2_d: i64, lod3_d: i64) -> Vec<f64> {
        let Some(packed) = super::asset_leaf::pack_gltf_primitive(gltf_id, mi, pi, needs_tangents, lod1_d, lod2_d, lod3_d) else { return Vec::new(); };
        let mut s = store().lock().unwrap();
        let Some(ds) = s.devices.get(dev) else { return Vec::new(); };
        let vb_bytes: &[u8] = bytemuck::cast_slice(&packed.verts);
        let ib_bytes: &[u8] = bytemuck::cast_slice(&packed.indices);
        let vb_size = ((vb_bytes.len() as u64).max(4) + 3) & !3;
        let ib_size = ((ib_bytes.len() as u64).max(4) + 3) & !3;
        let vb = ds.device.create_buffer(&wgpu::BufferDescriptor { label: Some("mesh.vertices"), size: vb_size, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: true });
        if !vb_bytes.is_empty() {
            if let Ok(mut view) = vb.slice(..vb_bytes.len() as u64).get_mapped_range_mut() {
                view.copy_from_slice(vb_bytes);
            }
        }
        vb.unmap();
        let ib = ds.device.create_buffer(&wgpu::BufferDescriptor { label: Some("mesh.indices"), size: ib_size, usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: true });
        if !ib_bytes.is_empty() {
            if let Ok(mut view) = ib.slice(..ib_bytes.len() as u64).get_mapped_range_mut() {
                view.copy_from_slice(ib_bytes);
            }
        }
        ib.unmap();
        let vb_id = s.buffers.push(vb);
        let ib_id = s.buffers.push(ib);
        vec![
            vb_id as f64, ib_id as f64, packed.lod0_count as f64,
            packed.lod_offsets[1] as f64, packed.lod_counts[1] as f64,
            packed.lod_offsets[2] as f64, packed.lod_counts[2] as f64,
            packed.lod_offsets[3] as f64, packed.lod_counts[3] as f64,
            packed.min[0] as f64, packed.min[1] as f64, packed.min[2] as f64,
            packed.max[0] as f64, packed.max[1] as f64, packed.max[2] as f64,
        ]
    }
    pub fn write_texture_u16<S: AsI64>(dev: i64, tex: i64, w: i64, h: i64, bpp: i64, mip: i64, layer: i64, data: S) {
        let raw: Vec<u16> = data.to_i64_vec().into_iter().map(|v| v as u16).collect();
        let s = store().lock().unwrap();
        if let (Some(q), Some(t)) = (s.devices.get(dev).and_then(|d| d.queue.as_ref()), s.textures.get(tex)) {
            q.write_texture(wgpu::TexelCopyTextureInfo { texture: t, mip_level: mip.max(0) as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: layer.max(0) as u32 }, aspect: wgpu::TextureAspect::All }, bytemuck::cast_slice(&raw), wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((w * bpp) as u32), rows_per_image: Some(h as u32) }, wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 });
        }
    }
    pub fn write_texture_f32<S: AsF64>(dev: i64, tex: i64, w: i64, h: i64, bpp: i64, mip: i64, layer: i64, data: S) {
        let raw: Vec<f32> = data.to_f64_vec().into_iter().map(|v| v as f32).collect();
        let s = store().lock().unwrap();
        if let (Some(q), Some(t)) = (s.devices.get(dev).and_then(|d| d.queue.as_ref()), s.textures.get(tex)) {
            q.write_texture(wgpu::TexelCopyTextureInfo { texture: t, mip_level: mip.max(0) as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: layer.max(0) as u32 }, aspect: wgpu::TextureAspect::All }, bytemuck::cast_slice(&raw), wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((w * bpp) as u32), rows_per_image: Some(h as u32) }, wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 });
        }
    }
    pub fn create_sampler(dev: i64, label: String, filt: i64, au: i64, av: i64, cmp: i64, aniso: i64) -> i64 {
        let (f, mf) = if filt == 0 { (wgpu::FilterMode::Nearest, wgpu::MipmapFilterMode::Nearest) } else { (wgpu::FilterMode::Linear, wgpu::MipmapFilterMode::Linear) };
        let am = |c: i64| if c == 1 { wgpu::AddressMode::Repeat } else { wgpu::AddressMode::ClampToEdge };
        let mut s = store().lock().unwrap();
        let Some(ds) = s.devices.get(dev) else { return -1; };
        let sm = ds.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some(&label), address_mode_u: am(au), address_mode_v: am(av), address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: f, min_filter: f, mipmap_filter: mf, compare: (cmp == 1).then_some(wgpu::CompareFunction::LessEqual),
            anisotropy_clamp: aniso.clamp(1, 16) as u16, ..Default::default()
        });
        s.samplers.push(sm)
    }
    pub fn create_shader(dev: i64, label: String, wgsl_src: String) -> i64 {
        let mut s = store().lock().unwrap();
        let Some(ds) = s.devices.get(dev) else { return -1; };
        let m = ds.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(&label), source: wgpu::ShaderSource::Wgsl(wgsl_src.into()) });
        s.shaders.push(m)
    }
    pub fn create_bgl<S: AsI64>(dev: i64, label: String, packed: S) -> i64 {
        let raw = packed.to_i64_vec();
        let entries: Vec<wgpu::BindGroupLayoutEntry> = raw.chunks_exact(6).map(|c| {
            let ty = match c[2] {
                0 => wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                1 => wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: c[3] != 0 }, has_dynamic_offset: false, min_binding_size: None },
                2 => wgpu::BindingType::Texture { sample_type: match c[3] { 1 => wgpu::TextureSampleType::Float { filterable: false }, 2 => wgpu::TextureSampleType::Depth, 3 => wgpu::TextureSampleType::Uint, _ => wgpu::TextureSampleType::Float { filterable: true } }, view_dimension: vdim_from(c[4]), multisampled: false },
                3 => wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: fmt_from(c[3]), view_dimension: vdim_from(c[4]) },
                4 => wgpu::BindingType::Sampler(match c[3] { 1 => wgpu::SamplerBindingType::Comparison, 2 => wgpu::SamplerBindingType::NonFiltering, _ => wgpu::SamplerBindingType::Filtering }),
                _ => wgpu::BindingType::AccelerationStructure { vertex_return: false },
            };
            wgpu::BindGroupLayoutEntry { binding: c[0] as u32, visibility: vis_from(c[1]), ty, count: None }
        }).collect();
        let mut s = store().lock().unwrap();
        let Some(ds) = s.devices.get(dev) else { return -1; };
        let bgl = ds.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(&label), entries: &entries });
        s.bgls.push(bgl)
    }
    pub fn create_bind_group<S: AsI64>(dev: i64, label: String, bgl: i64, packed: S) -> i64 {
        let raw = packed.to_i64_vec();
        let mut s = store().lock().unwrap();
        let bg = {
            let Some(ds) = s.devices.get(dev) else { return -1; };
            let Some(layout) = s.bgls.get(bgl) else { return -1; };
            let mut entries = Vec::with_capacity(raw.len() / 5);
            for c in raw.chunks_exact(5) {
                let res = match c[1] {
                    0 => {
                        let Some(b) = s.buffers.get(c[2]) else { return -1; };
                        if c[4] > 0 { wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: b, offset: c[3].max(0) as u64, size: std::num::NonZeroU64::new(c[4] as u64) }) } else { b.as_entire_binding() }
                    }
                    1 => { let Some(v) = s.views.get(c[2]) else { return -1; }; wgpu::BindingResource::TextureView(v) }
                    2 => { let Some(sm) = s.samplers.get(c[2]) else { return -1; }; wgpu::BindingResource::Sampler(sm) }
                    _ => { let Some(tl) = s.tlases.get(c[2]) else { return -1; }; tl.as_binding() }
                };
                entries.push(wgpu::BindGroupEntry { binding: c[0] as u32, resource: res });
            }
            ds.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(&label), layout, entries: &entries })
        };
        s.bgs.push(bg)
    }
    pub fn create_compute_pipeline<S: AsI64>(dev: i64, label: String, bgls: S, shader: i64, entry: String) -> i64 {
        let ids = bgls.to_i64_vec();
        let mut s = store().lock().unwrap();
        let p = {
            let Some(ds) = s.devices.get(dev) else { return -1; };
            let Some(sh) = s.shaders.get(shader) else { return -1; };
            let refs: Vec<Option<&wgpu::BindGroupLayout>> = ids.iter().map(|&id| s.bgls.get(id)).collect();
            let pl = ds.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(&label), bind_group_layouts: &refs, immediate_size: 0 });
            ds.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(&label), layout: Some(&pl), module: sh, entry_point: Some(&entry), compilation_options: Default::default(), cache: None })
        };
        s.cpipes.push(p)
    }
    pub fn create_render_pipeline<L: AsI64, C: AsI64>(dev: i64, label: String, bgls: L, shader: i64, vs: String, fs: String, cfg: C) -> i64 {
        let (ids, c) = (bgls.to_i64_vec(), cfg.to_i64_vec());
        let (vlayout, cull, depth_mode, color_fmt, blend_mode) = (c.first().copied().unwrap_or(0), c.get(1).copied().unwrap_or(0), c.get(2).copied().unwrap_or(0), c.get(3).copied().unwrap_or(-1), c.get(4).copied().unwrap_or(0));
        let mut s = store().lock().unwrap();
        let rp = {
            let Some(ds) = s.devices.get(dev) else { return -1; };
            let Some(sh) = s.shaders.get(shader) else { return -1; };
            let refs: Vec<Option<&wgpu::BindGroupLayout>> = ids.iter().map(|&id| s.bgls.get(id)).collect();
            let pl = ds.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(&label), bind_group_layouts: &refs, immediate_size: 0 });
            let imp_attrs = &[
                wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 16, shader_location: 1, format: wgpu::VertexFormat::Float32x4 },
            ];
            let imp_vbl_32 = wgpu::VertexBufferLayout { array_stride: 32, step_mode: wgpu::VertexStepMode::Instance, attributes: imp_attrs };
            let imp_vbl_80 = wgpu::VertexBufferLayout { array_stride: 80, step_mode: wgpu::VertexStepMode::Instance, attributes: imp_attrs };
            let vbufs: Vec<Option<wgpu::VertexBufferLayout<'static>>> = match vlayout {
                1 => vec![Some(vertex_layout()), Some(instance_layout())],
                2 => vec![Some(imp_vbl_32)],
                3 => vec![Some(vertex_layout())],
                4 => vec![Some(imp_vbl_80)],
                _ => vec![],
            };
            let make_target = |fmt: i64| Some(wgpu::ColorTargetState { format: fmt_from(fmt), blend: match blend_mode { 1 => Some(wgpu::BlendState::ALPHA_BLENDING), 2 => Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), _ => None }, write_mask: if blend_mode == 3 { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::ALL } });
            let targets: Vec<Option<wgpu::ColorTargetState>> = if color_fmt >= 100 { vec![make_target(color_fmt - 100), make_target(color_fmt - 100)] } else if color_fmt >= 0 { vec![make_target(color_fmt)] } else { vec![] };
            ds.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&label), layout: Some(&pl),
                vertex: wgpu::VertexState { module: sh, entry_point: Some(&vs), buffers: &vbufs, compilation_options: Default::default() },
                fragment: (!fs.is_empty()).then(|| wgpu::FragmentState { module: sh, entry_point: Some(&fs), targets: &targets, compilation_options: Default::default() }),
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: match cull { 1 => Some(wgpu::Face::Back), 2 => Some(wgpu::Face::Front), _ => None }, ..Default::default() },
                depth_stencil: (depth_mode > 0).then(|| wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(depth_mode != 3 && depth_mode != 7 && depth_mode != 8 && depth_mode != 9), depth_compare: Some(match depth_mode { 2 | 3 => wgpu::CompareFunction::LessEqual, 5 => wgpu::CompareFunction::Greater, 6 | 7 => wgpu::CompareFunction::GreaterEqual, 8 => wgpu::CompareFunction::Always, 9 => wgpu::CompareFunction::Equal, _ => wgpu::CompareFunction::Less }), stencil: Default::default(), bias: if depth_mode == 4 { wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 } } else { Default::default() } }),
                multisample: Default::default(), multiview_mask: None, cache: None,
            })
        };
        s.rpipes.push(rp)
    }
    pub fn begin_encoder(dev: i64, label: String) -> i64 {
        let mut s = store().lock().unwrap();
        let Some(ds) = s.devices.get(dev) else { return -1; };
        let encoder = ds.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(&label) });
        let profile = if gpu_profile_enabled() && ds.has_ts {
            let max_slots = 64u32;
            let bytes = (max_slots as u64) * 8;
            let query_set = ds.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("gpu.ts_queries"), ty: wgpu::QueryType::Timestamp, count: max_slots,
            });
            let resolve_buf = ds.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("gpu.ts_resolve"), size: bytes,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
            });
            let staging_buf = ds.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("gpu.ts_staging"), size: bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
            });
            Some(EncProfile { query_set, resolve_buf, staging_buf, passes: Vec::new(), next_slot: 0 })
        } else { None };
        s.encoders.push(EncSlot { encoder, profile })
    }
    pub fn run_compute_pass<S: AsI64>(enc: i64, label: String, ops_in: S) {
        ops_in.with_i64_slice(|ops| {
            let mut s = store().lock().unwrap();
            let Some(mut slot) = s.encoders.take_in_place(enc) else { return; };
            let ts_writes = slot.profile.as_mut().and_then(|p| {
                if p.next_slot + 2 <= 64 {
                    let b = p.next_slot;
                    p.next_slot += 2;
                    p.passes.push((label.clone(), b, b + 1));
                    Some(wgpu::ComputePassTimestampWrites {
                        query_set: &p.query_set,
                        beginning_of_pass_write_index: Some(b),
                        end_of_pass_write_index: Some(b + 1),
                    })
                } else { None }
            });
            {
                let mut cp = slot.encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(&label), timestamp_writes: ts_writes });
                let mut i = 0;
                while i < ops.len() {
                    match ops[i] {
                        1 if i + 1 < ops.len() => { if let Some(p) = s.cpipes.get(ops[i + 1]) { cp.set_pipeline(p); } i += 2; }
                        2 if i + 2 < ops.len() => { if let Some(bg) = s.bgs.get(ops[i + 2]) { cp.set_bind_group(ops[i + 1] as u32, bg, &[]); } i += 3; }
                        3 if i + 3 < ops.len() => { cp.dispatch_workgroups(ops[i + 1] as u32, ops[i + 2] as u32, ops[i + 3] as u32); i += 4; }
                        _ => break,
                    }
                }
            }
            s.encoders.set(enc, slot);
        });
    }
    pub fn run_render_pass<C: AsI64, D: AsI64, F: AsF64, O: AsI64>(enc: i64, label: String, color_in: C, depth_in: D, clear_in: F, ops_in: O) {
        color_in.with_i64_slice(|cs| depth_in.with_i64_slice(|ds| clear_in.with_f64_slice(|clr| ops_in.with_i64_slice(|ops| {
            let mut s = store().lock().unwrap();
            let Some(mut slot) = s.encoders.take_in_place(enc) else { return; };
            let ts_writes = slot.profile.as_mut().and_then(|p| {
                if p.next_slot + 2 <= 64 {
                    let b = p.next_slot;
                    p.next_slot += 2;
                    p.passes.push((label.clone(), b, b + 1));
                    Some(wgpu::RenderPassTimestampWrites {
                        query_set: &p.query_set,
                        beginning_of_pass_write_index: Some(b),
                        end_of_pass_write_index: Some(b + 1),
                    })
                } else { None }
            });
            {
                let color_atts: Vec<Option<wgpu::RenderPassColorAttachment>> = cs.chunks_exact(2).enumerate().map(|(idx, c)| {
                    let b = if clr.len() >= (idx + 1) * 4 { idx * 4 } else { 0 };
                    s.views.get(c[0]).map(|view| wgpu::RenderPassColorAttachment {
                        view, depth_slice: None, resolve_target: None,
                        ops: wgpu::Operations { load: if c[1] == 1 { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color { r: clr.get(b).copied().unwrap_or(0.0), g: clr.get(b + 1).copied().unwrap_or(0.0), b: clr.get(b + 2).copied().unwrap_or(0.0), a: clr.get(b + 3).copied().unwrap_or(1.0) }) }, store: wgpu::StoreOp::Store },
                    })
                }).collect();
                let depth_att = if ds.len() >= 3 && ds[0] >= 0 {
                    s.views.get(ds[0]).map(|view| wgpu::RenderPassDepthStencilAttachment {
                        view,
                        depth_ops: Some(wgpu::Operations { load: match ds[1] { 1 => wgpu::LoadOp::Load, 2 => wgpu::LoadOp::Clear(0.0), _ => wgpu::LoadOp::Clear(1.0) }, store: if ds[2] == 1 { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store } }), stencil_ops: None,
                    })
                } else { None };
                let mut rp = slot.encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some(&label), color_attachments: &color_atts, depth_stencil_attachment: depth_att, timestamp_writes: ts_writes, occlusion_query_set: None, multiview_mask: None });
                let mut i = 0;
                while i < ops.len() {
                    match ops[i] {
                        1 if i + 1 < ops.len() => { if let Some(p) = s.rpipes.get(ops[i + 1]) { rp.set_pipeline(p); } i += 2; }
                        2 if i + 2 < ops.len() => { if let Some(bg) = s.bgs.get(ops[i + 2]) { rp.set_bind_group(ops[i + 1] as u32, bg, &[]); } i += 3; }
                        3 if i + 2 < ops.len() => { if let Some(b) = s.buffers.get(ops[i + 2]) { rp.set_vertex_buffer(ops[i + 1] as u32, b.slice(..)); } i += 3; }
                        4 if i + 4 < ops.len() => { if let Some(b) = s.buffers.get(ops[i + 2]) { rp.set_vertex_buffer(ops[i + 1] as u32, b.slice(ops[i + 3].max(0) as u64..ops[i + 4].max(0) as u64)); } i += 5; }
                        5 if i + 1 < ops.len() => { if let Some(b) = s.buffers.get(ops[i + 1]) { rp.set_index_buffer(b.slice(..), wgpu::IndexFormat::Uint32); } i += 2; }
                        6 if i + 4 < ops.len() => { rp.draw(ops[i + 1] as u32..ops[i + 2] as u32, ops[i + 3] as u32..ops[i + 4] as u32); i += 5; }
                        7 if i + 5 < ops.len() => { rp.draw_indexed(ops[i + 1] as u32..ops[i + 2] as u32, ops[i + 3] as i32, ops[i + 4] as u32..ops[i + 5] as u32); i += 6; }
                        8 if i + 2 < ops.len() => { if let Some(b) = s.buffers.get(ops[i + 1]) { rp.draw_indirect(b, ops[i + 2].max(0) as u64); } i += 3; }
                        9 if i + 2 < ops.len() => { if let Some(b) = s.buffers.get(ops[i + 1]) { rp.draw_indexed_indirect(b, ops[i + 2].max(0) as u64); } i += 3; }
                        10 if i + 4 < ops.len() => { rp.set_viewport(ops[i + 1] as f32, ops[i + 2] as f32, ops[i + 3] as f32, ops[i + 4] as f32, 0.0, 1.0); rp.set_scissor_rect(ops[i + 1] as u32, ops[i + 2] as u32, ops[i + 3] as u32, ops[i + 4] as u32); i += 5; }
                        _ => break,
                    }
                }
            }
            s.encoders.set(enc, slot);
        }))));
    }
    pub fn copy_texture(enc: i64, src: i64, dst: i64, w: i64, h: i64) {
        let mut s = store().lock().unwrap();
        let Some(mut slot) = s.encoders.take_in_place(enc) else { return; };
        if let (Some(st), Some(dt)) = (s.textures.get(src), s.textures.get(dst)) {
            slot.encoder.copy_texture_to_texture(st.as_image_copy(), dt.as_image_copy(), wgpu::Extent3d { width: w.max(0) as u32, height: h.max(0) as u32, depth_or_array_layers: 1 });
        }
        s.encoders.set(enc, slot);
    }
    pub fn copy_buffer(enc: i64, src: i64, soff: i64, dst: i64, doff: i64, size: i64) {
        let mut s = store().lock().unwrap();
        let Some(mut slot) = s.encoders.take_in_place(enc) else { return; };
        if let (Some(sb), Some(db)) = (s.buffers.get(src), s.buffers.get(dst)) {
            slot.encoder.copy_buffer_to_buffer(sb, soff.max(0) as u64, db, doff.max(0) as u64, size.max(0) as u64);
        }
        s.encoders.set(enc, slot);
    }
    pub fn clear_buffer(enc: i64, buf: i64, off: i64, size: i64) {
        let mut s = store().lock().unwrap();
        let Some(mut slot) = s.encoders.take_in_place(enc) else { return; };
        if let Some(b) = s.buffers.get(buf) { slot.encoder.clear_buffer(b, off.max(0) as u64, (size > 0).then_some(size as u64)); }
        s.encoders.set(enc, slot);
    }
    pub fn build_rt_as<S: AsF64>(dev: i64, verts: S) -> Vec<i64> {
        let raw: Vec<f32> = verts.to_f64_vec().into_iter().map(|v| v as f32).collect();
        let vc = (raw.len() / 3) as u32;
        let (d, q) = {
            let s = store().lock().unwrap();
            let Some(ds) = s.devices.get(dev) else { return vec![-1, -1, -1, 0]; };
            let Some(q) = ds.queue.clone() else { return vec![-1, -1, -1, 0]; };
            (ds.device.clone(), q)
        };
        let bytes: &[u8] = bytemuck::cast_slice(&raw);
        let vb = d.create_buffer(&wgpu::BufferDescriptor { label: Some("gpu.rt_verts"), size: bytes.len().max(36) as u64, usage: wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        q.write_buffer(&vb, 0, bytes);
        let sd = wgpu::BlasTriangleGeometrySizeDescriptor { vertex_format: wgpu::VertexFormat::Float32x3, vertex_count: vc, index_format: None, index_count: None, flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE };
        let b = d.create_blas(&wgpu::CreateBlasDescriptor { label: Some("gpu.blas"), flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE, update_mode: wgpu::AccelerationStructureUpdateMode::Build }, wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![sd.clone()] });
        let mut t = d.create_tlas(&wgpu::CreateTlasDescriptor { label: Some("gpu.tlas"), max_instances: 1, flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE, update_mode: wgpu::AccelerationStructureUpdateMode::Build });
        t[0] = Some(wgpu::TlasInstance::new(&b, [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], 0, 0xFF));
        let mut e1 = d.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("gpu.blas_build") });
        e1.build_acceleration_structures(&[wgpu::BlasBuildEntry { blas: &b, geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry { size: &sd, vertex_buffer: &vb, first_vertex: 0, vertex_stride: 12, index_buffer: None, first_index: None, transform_buffer: None, transform_buffer_offset: None }]) }], &[]);
        q.submit(Some(e1.finish()));
        let mut e2 = d.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("gpu.tlas_build") });
        e2.build_acceleration_structures(&[], std::iter::once(&t));
        q.submit(Some(e2.finish()));
        let mut s = store().lock().unwrap();
        let (bi, ti, vi) = (s.blases.push(b), s.tlases.push(t), s.buffers.push(vb));
        vec![bi, ti, vi, (vc / 3) as i64]
    }
    pub fn submit_encoder(dev: i64, enc: i64, wait: bool) {
        let (mut slot, d, q, ts_period) = {
            let mut s = store().lock().unwrap();
            let Some(slot) = s.encoders.take(enc) else { return; };
            let Some(ds) = s.devices.get(dev) else { return; };
            (slot, ds.device.clone(), ds.queue.clone(), ds.ts_period)
        };
        let profile = if wait {
            if let Some(p) = slot.profile.take() {
                if p.next_slot > 0 {
                    slot.encoder.resolve_query_set(&p.query_set, 0..p.next_slot, &p.resolve_buf, 0);
                    slot.encoder.copy_buffer_to_buffer(&p.resolve_buf, 0, &p.staging_buf, 0, (p.next_slot as u64) * 8);
                    Some(p)
                } else { None }
            } else { None }
        } else { None };
        if let Some(q) = q { q.submit(Some(slot.encoder.finish())); }
        if wait { let _ = d.poll(wgpu::PollType::wait_indefinitely()); }
        if let Some(p) = profile {
            let byte_len = (p.next_slot as u64) * 8;
            let sl = p.staging_buf.slice(..byte_len);
            let (tx, rx) = std::sync::mpsc::channel();
            sl.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
            let _ = d.poll(wgpu::PollType::wait_indefinitely());
            if matches!(rx.recv().ok(), Some(Ok(()))) {
                if let Ok(data) = sl.get_mapped_range() {
                    let ticks: &[u64] = bytemuck::cast_slice(&data);
                    let mut total_ms = 0.0f64;
                    let mut parts = Vec::with_capacity(p.passes.len());
                    for (name, b, e) in &p.passes {
                        let t0 = ticks.get(*b as usize).copied().unwrap_or(0);
                        let t1 = ticks.get(*e as usize).copied().unwrap_or(0);
                        let ms = (t1.saturating_sub(t0) as f64) * (ts_period as f64) * 1e-6;
                        total_ms += ms;
                        if ms >= 0.05 { parts.push(format!("{name}={ms:.2}ms")); }
                    }
                    if total_ms >= 0.5 {
                        println!("[gpu-profile] total={total_ms:.2}ms | {}", parts.join(" "));
                    }
                }
                p.staging_buf.unmap();
            }
        }
    }
    pub fn readback_texture_rgba8(dev: i64, tex: i64, w: i64, h: i64) -> Vec<i64> {
        if w <= 0 || h <= 0 { return Vec::new(); }
        let (Ok(wu), Ok(hu)) = (u32::try_from(w), u32::try_from(h)) else { return Vec::new(); };
        let Some(unpad) = wu.checked_mul(4) else { return Vec::new(); };
        let Some(pad) = unpad.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT).checked_mul(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) else { return Vec::new(); };
        let Some(buf_size) = (pad as u64).checked_mul(hu as u64) else { return Vec::new(); };
        let Some(out_cap) = (unpad as usize).checked_mul(hu as usize) else { return Vec::new(); };
        let (d, q, t) = {
            let s = store().lock().unwrap();
            let Some(ds) = s.devices.get(dev) else { return Vec::new(); };
            let Some(q) = ds.queue.clone() else { return Vec::new(); };
            let Some(t) = s.textures.get(tex).cloned() else { return Vec::new(); };
            (ds.device.clone(), q, t)
        };
        let st = d.create_buffer(&wgpu::BufferDescriptor { label: Some("gpu.rb"), size: buf_size, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut e = d.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("gpu.rb_enc") });
        e.copy_texture_to_buffer(wgpu::TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All }, wgpu::TexelCopyBufferInfo { buffer: &st, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pad), rows_per_image: Some(hu) } }, wgpu::Extent3d { width: wu, height: hu, depth_or_array_layers: 1 });
        q.submit(Some(e.finish()));
        let sl = st.slice(..); let (tx, rx) = std::sync::mpsc::channel();
        sl.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
        let _ = d.poll(wgpu::PollType::wait_indefinitely());
        if !matches!(rx.recv().ok(), Some(Ok(()))) { return Vec::new(); }
        let Ok(data) = sl.get_mapped_range() else { return Vec::new(); };
        let mut out = Vec::with_capacity(out_cap);
        for row in 0..(hu as usize) { for &b in &data[row * (pad as usize)..row * (pad as usize) + (unpad as usize)] { out.push(b as i64); } }
        drop(data); st.unmap(); out
    }
    pub fn readback_buffer_f32(dev: i64, buf: i64, count: i64) -> Vec<f64> {
        if count <= 0 { return Vec::new(); }
        let Some(bytes) = u64::try_from(count).ok().and_then(|c| c.checked_mul(4)) else { return Vec::new(); };
        let (d, q, b) = {
            let s = store().lock().unwrap();
            let Some(ds) = s.devices.get(dev) else { return Vec::new(); };
            let Some(q) = ds.queue.clone() else { return Vec::new(); };
            let Some(b) = s.buffers.get(buf).cloned() else { return Vec::new(); };
            (ds.device.clone(), q, b)
        };
        let st = d.create_buffer(&wgpu::BufferDescriptor { label: Some("gpu.rbf"), size: bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut e = d.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("gpu.rbf_enc") });
        e.copy_buffer_to_buffer(&b, 0, &st, 0, bytes);
        q.submit(Some(e.finish()));
        let sl = st.slice(..); let (tx, rx) = std::sync::mpsc::channel();
        sl.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
        let _ = d.poll(wgpu::PollType::wait_indefinitely());
        if !matches!(rx.recv().ok(), Some(Ok(()))) { return Vec::new(); }
        let Ok(data) = sl.get_mapped_range() else { return Vec::new(); };
        let floats: &[f32] = bytemuck::cast_slice(&data);
        let out = floats.iter().map(|&v| v as f64).collect();
        drop(data); st.unmap(); out
    }
    pub fn destroy_handle(kind: i64, id: i64) {
        let mut s = store().lock().unwrap();
        match kind {
            0 => { s.buffers.take(id); }
            1 => { s.textures.take(id); }
            2 => { s.views.take(id); }
            3 => { s.bgs.take(id); }
            4 => { s.samplers.take(id); }
            5 => { s.shaders.take(id); }
            6 => { s.bgls.take(id); }
            7 => { s.cpipes.take(id); }
            8 => { s.rpipes.take(id); }
            9 => { s.encoders.take(id); }
            10 => { s.devices.take(id); }
            11 => { s.blases.take(id); }
            12 => { s.tlases.take(id); }
            _ => {}
        }
    }
}

pub mod host_leaf {
    use super::{AsI64, SlotTable};
    use serde_json::Value;
    use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};
    use std::fs::File;
    use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
    use std::path::Path;
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    #[repr(C)]
    struct ZStream { next_in: *const u8, avail_in: c_uint, total_in: c_ulong, next_out: *mut u8, avail_out: c_uint, total_out: c_ulong, msg: *const c_char, state: *mut c_void, zalloc: *const c_void, zfree: *const c_void, opaque: *mut c_void, data_type: c_int, adler: c_ulong, reserved: c_ulong }
    #[link(name = "z")]
    unsafe extern "C" {
        fn zlibVersion() -> *const c_char;
        fn inflateInit2_(s: *mut ZStream, wb: c_int, v: *const c_char, sz: c_int) -> c_int;
        fn inflate(s: *mut ZStream, flush: c_int) -> c_int;
        fn inflateEnd(s: *mut ZStream) -> c_int;
        fn deflateInit2_(s: *mut ZStream, lv: c_int, m: c_int, wb: c_int, ml: c_int, st: c_int, v: *const c_char, sz: c_int) -> c_int;
        fn deflate(s: *mut ZStream, flush: c_int) -> c_int;
        fn deflateEnd(s: *mut ZStream) -> c_int;
    }

    fn epoch() -> &'static Instant { static E: OnceLock<Instant> = OnceLock::new(); E.get_or_init(Instant::now) }
    fn jsons() -> &'static Mutex<SlotTable<Value>> { static J: OnceLock<Mutex<SlotTable<Value>>> = OnceLock::new(); J.get_or_init(|| Mutex::new(SlotTable::default())) }

    pub fn cli_args() -> Vec<String> { std::env::args().skip(1).collect() }
    pub fn env_var(name: String) -> String { std::env::var(&name).unwrap_or_default() }
    pub fn now_ms() -> f64 { epoch().elapsed().as_secs_f64() * 1000.0 }
    pub fn print_line(msg: String) { println!("{msg}"); }
    pub fn read_text(p: String) -> String { std::fs::read_to_string(&p).unwrap_or_default() }
    pub fn write_text(p: String, s: String) -> bool { std::fs::write(&p, s).is_ok() }
    pub fn read_bytes(p: String) -> Vec<i64> { std::fs::read(&p).unwrap_or_default().into_iter().map(|b| b as i64).collect() }
    pub fn write_bytes<S: AsI64>(p: String, d: S) -> bool { let b: Vec<u8> = d.to_i64_vec().into_iter().map(|v| v as u8).collect(); std::fs::write(&p, b).is_ok() }
    pub fn read_file_range(p: String, off: i64, len: i64) -> Vec<i64> {
        if off < 0 || len <= 0 || len > 256 * 1024 * 1024 { return Vec::new(); }
        let Ok(mut f) = File::open(&p) else { return Vec::new(); };
        if f.seek(SeekFrom::Start(off as u64)).is_err() { return Vec::new(); }
        let mut buf = vec![0u8; len as usize];
        if f.read_exact(&mut buf).is_err() { return Vec::new(); }
        buf.into_iter().map(|b| b as i64).collect()
    }
    pub fn path_exists(p: String) -> bool { Path::new(&p).exists() }
    pub fn is_file(p: String) -> bool { Path::new(&p).is_file() }
    pub fn mkdir_all(p: String) -> bool { std::fs::create_dir_all(&p).is_ok() }
    pub fn stdin_read_line() -> String { let mut l = String::new(); if io::stdin().lock().read_line(&mut l).unwrap_or(0) == 0 { String::new() } else { l } }
    pub fn stdout_write_line(s: String) { let mut o = io::stdout(); let _ = writeln!(o, "{s}"); let _ = o.flush(); }
    pub fn gzip_inflate<S: AsI64>(data: S) -> Vec<i64> {
        let raw: Vec<u8> = data.to_i64_vec().into_iter().map(|v| v as u8).collect();
        let mut s: ZStream = unsafe { std::mem::zeroed() };
        s.next_in = raw.as_ptr(); s.avail_in = raw.len() as c_uint;
        if unsafe { inflateInit2_(&mut s, 31, zlibVersion(), std::mem::size_of::<ZStream>() as c_int) } != 0 { return Vec::new(); }
        let (mut out, mut chunk) = (Vec::new(), vec![0u8; 65536]);
        loop {
            s.next_out = chunk.as_mut_ptr(); s.avail_out = chunk.len() as c_uint;
            let rc = unsafe { inflate(&mut s, 0) };
            out.extend_from_slice(&chunk[..chunk.len() - s.avail_out as usize]);
            if rc == 1 { break; }
            if rc != 0 || out.len() > 64 * 1024 * 1024 { unsafe { inflateEnd(&mut s); } return Vec::new(); }
        }
        unsafe { inflateEnd(&mut s); }
        out.into_iter().map(|b| b as i64).collect()
    }
    pub fn gzip_deflate<S: AsI64>(data: S) -> Vec<i64> {
        let raw: Vec<u8> = data.to_i64_vec().into_iter().map(|v| v as u8).collect();
        let mut s: ZStream = unsafe { std::mem::zeroed() };
        s.next_in = raw.as_ptr(); s.avail_in = raw.len() as c_uint;
        if unsafe { deflateInit2_(&mut s, 6, 8, 31, 8, 0, zlibVersion(), std::mem::size_of::<ZStream>() as c_int) } != 0 { return Vec::new(); }
        let (mut out, mut chunk) = (Vec::new(), vec![0u8; 65536]);
        loop {
            s.next_out = chunk.as_mut_ptr(); s.avail_out = chunk.len() as c_uint;
            let rc = unsafe { deflate(&mut s, 4) };
            out.extend_from_slice(&chunk[..chunk.len() - s.avail_out as usize]);
            if rc == 1 { break; }
            if rc != 0 { unsafe { deflateEnd(&mut s); } return Vec::new(); }
        }
        unsafe { deflateEnd(&mut s); }
        out.into_iter().map(|b| b as i64).collect()
    }
    pub fn curl_http_range(_url: String, _start: i64, _end_inc: i64) -> Vec<i64> { Vec::new() }
    pub fn json_parse(raw: String) -> i64 { let Ok(v) = serde_json::from_str::<Value>(&raw) else { return -1; }; jsons().lock().unwrap().push(v) }
    pub fn json_drop(id: i64) { jsons().lock().unwrap().take(id); }
    pub fn json_has(id: i64, k: String) -> bool { jsons().lock().unwrap().get(id).and_then(|v| v.get(&k)).is_some() }
    pub fn json_text(id: i64, k: String, fb: String) -> String { jsons().lock().unwrap().get(id).and_then(|v| if k.is_empty() { v.as_str() } else { v.get(&k).and_then(|x| x.as_str()) }).map(|s| s.to_string()).unwrap_or(fb) }
    pub fn json_float(id: i64, k: String, fb: f64) -> f64 { jsons().lock().unwrap().get(id).and_then(|v| if k.is_empty() { v.as_f64() } else { v.get(&k).and_then(|x| x.as_f64()) }).unwrap_or(fb) }
    pub fn json_int(id: i64, k: String, fb: i64) -> i64 { jsons().lock().unwrap().get(id).and_then(|v| if k.is_empty() { v.as_i64() } else { v.get(&k).and_then(|x| x.as_i64()) }).unwrap_or(fb) }
    pub fn json_bool(id: i64, k: String, fb: bool) -> bool { jsons().lock().unwrap().get(id).and_then(|v| if k.is_empty() { v.as_bool() } else { v.get(&k).and_then(|x| x.as_bool()) }).unwrap_or(fb) }
    pub fn json_len(id: i64) -> i64 { jsons().lock().unwrap().get(id).and_then(|v| v.as_array()).map(|a| a.len() as i64).unwrap_or(0) }
    pub fn json_child(id: i64, k: String) -> i64 { let mut s = jsons().lock().unwrap(); let Some(c) = s.get(id).and_then(|v| v.get(&k)).cloned() else { return -1; }; s.push(c) }
    pub fn json_item(id: i64, idx: i64) -> i64 { let Ok(idx_u) = usize::try_from(idx) else { return -1; }; let mut s = jsons().lock().unwrap(); let Some(c) = s.get(id).and_then(|v| v.as_array()).and_then(|a| a.get(idx_u)).cloned() else { return -1; }; s.push(c) }
    pub fn json_floats(id: i64, k: String) -> Vec<f64> { let s = jsons().lock().unwrap(); s.get(id).and_then(|v| if k.is_empty() { Some(v) } else { v.get(&k) }).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default() }
    pub fn json_ints(id: i64, k: String) -> Vec<i64> { let s = jsons().lock().unwrap(); s.get(id).and_then(|v| if k.is_empty() { Some(v) } else { v.get(&k) }).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default() }
}

pub mod asset_leaf {
    use super::{AsF64, AsI64, AsStrVec, SlotTable};
    use image::codecs::hdr::HdrDecoder;
    use image::{ImageBuffer, ImageDecoder, ImageFormat, Rgb, Rgb32FImage, RgbImage, Rgba};
    use std::collections::{HashMap, HashSet};
    use std::fs::File;
    use std::io::{BufReader, Cursor};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    struct PrepackedPrim {
        verts: Arc<Vec<f32>>,
        base_indices: Vec<u32>,
        min: [f32; 3],
        max: [f32; 3],
        has_tangents: bool,
    }
    struct GltfDoc {
        doc: gltf::Document,
        bufs: Vec<gltf::buffer::Data>,
        imgs: Vec<gltf::image::Data>,
        prepacked: HashMap<(usize, usize), PrepackedPrim>,
    }
    fn gltfs() -> &'static Mutex<SlotTable<Arc<GltfDoc>>> { static S: OnceLock<Mutex<SlotTable<Arc<GltfDoc>>>> = OnceLock::new(); S.get_or_init(|| Mutex::new(SlotTable::default())) }
    fn gltf_prefetch_cache() -> &'static Mutex<HashMap<String, Arc<GltfDoc>>> { static S: OnceLock<Mutex<HashMap<String, Arc<GltfDoc>>>> = OnceLock::new(); S.get_or_init(|| Mutex::new(HashMap::new())) }
    fn image_prefetch_cache() -> &'static Mutex<HashMap<String, image::RgbaImage>> { static S: OnceLock<Mutex<HashMap<String, image::RgbaImage>>> = OnceLock::new(); S.get_or_init(|| Mutex::new(HashMap::new())) }
    fn decoded_images() -> &'static Mutex<SlotTable<image::RgbaImage>> { static S: OnceLock<Mutex<SlotTable<image::RgbaImage>>> = OnceLock::new(); S.get_or_init(|| Mutex::new(SlotTable::default())) }

    pub fn image_prefetch<S: AsStrVec>(paths: S) -> i64 {
        let mut seen = HashSet::new();
        let unique: Vec<String> = paths.to_str_vec().into_iter().filter(|p| !p.is_empty() && seen.insert(p.clone())).collect();
        if unique.is_empty() { return 0; }
        let n_workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(unique.len()).clamp(1, 12);
        let cursor = AtomicUsize::new(0);
        let results: Mutex<Vec<(String, image::RgbaImage)>> = Mutex::new(Vec::with_capacity(unique.len()));
        std::thread::scope(|sc| {
            for _ in 0..n_workers {
                let unique_ref = &unique;
                let cursor_ref = &cursor;
                let results_ref = &results;
                sc.spawn(move || {
                    loop {
                        let idx = cursor_ref.fetch_add(1, Ordering::Relaxed);
                        if idx >= unique_ref.len() { break; }
                        let p = &unique_ref[idx];
                        if let Ok(img) = image::open(p) {
                            results_ref.lock().unwrap().push((p.clone(), img.to_rgba8()));
                        }
                    }
                });
            }
        });
        let loaded = results.into_inner().unwrap();
        let count = loaded.len() as i64;
        let mut cache = image_prefetch_cache().lock().unwrap();
        for (k, v) in loaded { cache.insert(k, v); }
        count
    }
    pub fn image_clear_prefetch() { image_prefetch_cache().lock().unwrap().clear(); }
    pub fn open_image_handle(path: String) -> Vec<i64> {
        let rgba = if let Some(cached) = image_prefetch_cache().lock().unwrap().remove(&path) {
            cached
        } else {
            let Ok(img) = image::open(&path) else { return vec![-1, 0, 0]; };
            img.to_rgba8()
        };
        let (w, h) = (rgba.width() as i64, rgba.height() as i64);
        let id = decoded_images().lock().unwrap().push(rgba);
        vec![id, w, h]
    }
    pub fn drop_image_handle(id: i64) { decoded_images().lock().unwrap().take(id); }
    pub(crate) fn with_image_rgba<R>(id: i64, f: impl FnOnce(u32, u32, &[u8]) -> R) -> Option<R> {
        let s = decoded_images().lock().unwrap();
        let img = s.get(id)?;
        Some(f(img.width(), img.height(), img.as_raw()))
    }
    pub fn gltf_image_size(id: i64, ii: i64) -> Vec<i64> {
        let Ok(ii_u) = usize::try_from(ii) else { return vec![0, 0]; };
        gltfs().lock().unwrap().get(id).and_then(|d| d.imgs.get(ii_u)).map(|img| vec![img.width as i64, img.height as i64]).unwrap_or_else(|| vec![0, 0])
    }
    pub(crate) fn with_gltf_image_rgba<R>(id: i64, ii: i64, f: impl FnOnce(u32, u32, &[u8]) -> R) -> Option<R> {
        let ii_u = usize::try_from(ii).ok()?;
        let s = gltfs().lock().unwrap();
        let img = s.get(id)?.imgs.get(ii_u)?;
        if matches!(img.format, gltf::image::Format::R8G8B8A8) {
            Some(f(img.width, img.height, &img.pixels))
        } else {
            let rgba = gltf_image_to_rgba(img);
            Some(f(img.width, img.height, &rgba))
        }
    }

    fn gltf_image_to_rgba(d: &gltf::image::Data) -> Vec<u8> {
        match d.format {
            gltf::image::Format::R8G8B8A8 => d.pixels.clone(),
            gltf::image::Format::R8G8B8 => d.pixels.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
            gltf::image::Format::R8 => d.pixels.iter().flat_map(|&v| [v, v, v, 255]).collect(),
            gltf::image::Format::R8G8 => d.pixels.chunks_exact(2).flat_map(|c| [c[0], c[1], 0, 255]).collect(),
            _ => vec![255u8; (d.width * d.height * 4) as usize],
        }
    }

    pub fn open_image_rgba8(path: String) -> Vec<i64> {
        let Ok(img) = image::open(&path) else { return Vec::new(); };
        let rgba = img.to_rgba8();
        let mut out = Vec::with_capacity(2 + rgba.len());
        out.push(rgba.width() as i64); out.push(rgba.height() as i64); out.extend(rgba.as_raw().iter().map(|&b| b as i64)); out
    }
    pub fn open_image_luma8(path: String) -> Vec<i64> {
        if let Some(rgba) = image_prefetch_cache().lock().unwrap().remove(&path) {
            let mut out = Vec::with_capacity(2 + (rgba.width() * rgba.height()) as usize);
            out.push(rgba.width() as i64);
            out.push(rgba.height() as i64);
            for px in rgba.as_raw().chunks_exact(4) { out.push(px[0] as i64); }
            return out;
        }
        let Ok(img) = image::open(&path) else { return Vec::new(); };
        let g = img.to_luma8();
        let mut out = Vec::with_capacity(2 + g.len());
        out.push(g.width() as i64); out.push(g.height() as i64); out.extend(g.as_raw().iter().map(|&b| b as i64)); out
    }
    pub fn decode_image_rgb8_bytes<S: AsI64>(bytes: S) -> Vec<i64> {
        let raw: Vec<u8> = bytes.to_i64_vec().into_iter().map(|v| v as u8).collect();
        let Ok(img) = image::load_from_memory(&raw) else { return Vec::new(); };
        let rgb = img.to_rgb8();
        let mut out = Vec::with_capacity(2 + rgb.len());
        out.push(rgb.width() as i64); out.push(rgb.height() as i64); out.extend(rgb.as_raw().iter().map(|&b| b as i64)); out
    }
    pub fn encode_png_rgb8<S: AsI64>(w: i64, h: i64, rgb: S) -> Vec<i64> {
        if w <= 0 || h <= 0 { return Vec::new(); }
        let (Ok(wu), Ok(hu)) = (u32::try_from(w), u32::try_from(h)) else { return Vec::new(); };
        let raw: Vec<u8> = rgb.to_i64_vec().into_iter().map(|v| v as u8).collect();
        let Some(img) = RgbImage::from_raw(wu, hu, raw) else { return Vec::new(); };
        let mut buf = Vec::new();
        if img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png).is_err() { return Vec::new(); }
        buf.into_iter().map(|b| b as i64).collect()
    }
    pub fn save_png_rgba8<S: AsI64>(path: String, w: i64, h: i64, rgba: S) -> bool {
        if w <= 0 || h <= 0 { return false; }
        let (Ok(wu), Ok(hu)) = (u32::try_from(w), u32::try_from(h)) else { return false; };
        let raw: Vec<u8> = rgba.to_i64_vec().into_iter().map(|v| v.clamp(0, 255) as u8).collect();
        ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(wu, hu, raw).map(|img| img.save(&path).is_ok()).unwrap_or(false)
    }
    pub fn save_hdr_rgb32f<S: AsF64>(path: String, w: i64, h: i64, rgb: S) -> bool {
        if w <= 0 || h <= 0 { return false; }
        let (Ok(wu), Ok(hu)) = (u32::try_from(w), u32::try_from(h)) else { return false; };
        let src = rgb.to_f64_vec();
        let mut img = Rgb32FImage::new(wu, hu);
        for (i, p) in img.pixels_mut().enumerate() { let o = i * 3; if o + 2 < src.len() { *p = Rgb([src[o] as f32, src[o + 1] as f32, src[o + 2] as f32]); } }
        img.save_with_format(&path, ImageFormat::Hdr).is_ok()
    }
    pub fn open_hdr_rgb_f32(path: String) -> Vec<f64> {
        let Ok(file) = File::open(&path) else { return Vec::new(); };
        let Ok(dec) = HdrDecoder::new(BufReader::new(file)) else { return Vec::new(); };
        let meta = dec.metadata();
        let Some(byte_len) = (meta.width as usize).checked_mul(meta.height as usize).and_then(|n| n.checked_mul(12)) else { return Vec::new(); };
        let mut bytes = vec![0u8; byte_len];
        if dec.read_image(&mut bytes).is_err() { return Vec::new(); }
        let mut out = Vec::with_capacity(2 + byte_len / 4);
        out.push(meta.width as f64); out.push(meta.height as f64);
        out.extend(bytes.chunks_exact(4).map(|c| f32::from_ne_bytes([c[0], c[1], c[2], c[3]]) as f64));
        out
    }
    pub fn gltf_prefetch<S: AsStrVec>(paths: S) -> i64 {
        let mut seen = HashSet::new();
        let unique: Vec<String> = paths.to_str_vec().into_iter().filter(|p| !p.is_empty() && seen.insert(p.clone())).collect();
        if unique.is_empty() { return 0; }
        let n_workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(unique.len()).clamp(1, 12);
        let cursor = AtomicUsize::new(0);
        let results: Mutex<Vec<(String, Arc<GltfDoc>)>> = Mutex::new(Vec::with_capacity(unique.len()));
        std::thread::scope(|sc| {
            for _ in 0..n_workers {
                let unique_ref = &unique;
                let cursor_ref = &cursor;
                let results_ref = &results;
                sc.spawn(move || {
                    loop {
                        let idx = cursor_ref.fetch_add(1, Ordering::Relaxed);
                        if idx >= unique_ref.len() { break; }
                        let p = &unique_ref[idx];
                        if let Ok((doc, bufs, mut imgs)) = gltf::import(p) {
                            for img in &mut imgs {
                                if !matches!(img.format, gltf::image::Format::R8G8B8A8) {
                                    img.pixels = gltf_image_to_rgba(img);
                                    img.format = gltf::image::Format::R8G8B8A8;
                                }
                            }
                            let mut prepacked = HashMap::new();
                            for (mi, mesh) in doc.meshes().enumerate() {
                                for (pi, pr) in mesh.primitives().enumerate() {
                                    let needs_t = pr.material().normal_texture().is_some();
                                    if let Some(pp) = prepack_gltf_primitive(&bufs, pr, needs_t) {
                                        prepacked.insert((mi, pi), pp);
                                    }
                                }
                            }
                            results_ref.lock().unwrap().push((p.clone(), Arc::new(GltfDoc { doc, bufs, imgs, prepacked })));
                        }
                    }
                });
            }
        });
        let loaded = results.into_inner().unwrap();
        let count = loaded.len() as i64;
        let mut cache = gltf_prefetch_cache().lock().unwrap();
        for (k, v) in loaded { cache.insert(k, v); }
        count
    }
    pub fn gltf_clear_prefetch() { gltf_prefetch_cache().lock().unwrap().clear(); }
    pub fn gltf_open(path: String) -> i64 {
        if let Some(cached) = gltf_prefetch_cache().lock().unwrap().get(&path).cloned() {
            return gltfs().lock().unwrap().push(cached);
        }
        let Ok((doc, bufs, imgs)) = gltf::import(&path) else { return -1; };
        gltfs().lock().unwrap().push(Arc::new(GltfDoc { doc, bufs, imgs, prepacked: HashMap::new() }))
    }
    pub fn gltf_drop(id: i64) { gltfs().lock().unwrap().take(id); }
    pub fn gltf_material_count(id: i64) -> i64 { gltfs().lock().unwrap().get(id).map(|d| d.doc.materials().len() as i64).unwrap_or(0) }
    pub fn gltf_material_name(id: i64, mi: i64) -> String { usize::try_from(mi).ok().and_then(|i| gltfs().lock().unwrap().get(id).and_then(|d| d.doc.materials().nth(i)).and_then(|m| m.name().map(|s| s.to_string()))).unwrap_or_else(|| "unnamed".to_string()) }
    pub fn gltf_material_scalars(id: i64, mi: i64) -> Vec<f64> {
        let Ok(mi_u) = usize::try_from(mi) else { return Vec::new(); };
        let s = gltfs().lock().unwrap();
        let Some(m) = s.get(id).and_then(|d| d.doc.materials().nth(mi_u)) else { return Vec::new(); };
        let p = m.pbr_metallic_roughness(); let (bc, em) = (p.base_color_factor(), m.emissive_factor());
        let ns = m.normal_texture().map(|n| n.scale()).unwrap_or(1.0);
        let oc = m.occlusion_texture().map(|o| o.strength()).unwrap_or(1.0);
        // Full 2D KHR_texture_transform (scaleX, scaleY, offsetX, offsetY, rotation)
        // is baked directly into vertex UVs in `pack_gltf_primitive`, so shader scalar uv_scale = 1.0.
        let uv = 1.0_f32;
        let flags = (if matches!(m.alpha_mode(), gltf::material::AlphaMode::Mask) { 1 } else { 0 }) + (if m.double_sided() || matches!(m.alpha_mode(), gltf::material::AlphaMode::Blend) { 2 } else { 0 });
        vec![bc[0] as f64, bc[1] as f64, bc[2] as f64, bc[3] as f64, p.metallic_factor() as f64, p.roughness_factor() as f64, ns as f64, oc as f64, uv as f64, em[0] as f64, em[1] as f64, em[2] as f64, m.alpha_cutoff().unwrap_or(0.0) as f64, flags as f64]
    }
    pub fn gltf_material_textures(id: i64, mi: i64) -> Vec<i64> {
        let Ok(mi_u) = usize::try_from(mi) else { return vec![-1; 4]; };
        let s = gltfs().lock().unwrap();
        let Some(m) = s.get(id).and_then(|d| d.doc.materials().nth(mi_u)) else { return vec![-1; 4]; };
        let p = m.pbr_metallic_roughness();
        let mr_idx = p.metallic_roughness_texture().map(|t| t.texture().source().index() as i64).unwrap_or(-1);
        // PolyHaven models pack AO in red channel of `*_arm_2k.jpg` without a separate occlusionTexture.
        let ao_idx = m.occlusion_texture().map(|t| t.texture().source().index() as i64).unwrap_or(mr_idx);
        vec![p.base_color_texture().map(|t| t.texture().source().index() as i64).unwrap_or(-1), m.normal_texture().map(|t| t.texture().source().index() as i64).unwrap_or(-1), mr_idx, ao_idx]
    }
    pub fn gltf_image_rgba8(id: i64, ii: i64) -> Vec<i64> {
        let Ok(ii_u) = usize::try_from(ii) else { return Vec::new(); };
        let s = gltfs().lock().unwrap();
        let Some(img) = s.get(id).and_then(|d| d.imgs.get(ii_u)) else { return Vec::new(); };
        let rgba = gltf_image_to_rgba(img);
        let mut out = Vec::with_capacity(2 + rgba.len()); out.push(img.width as i64); out.push(img.height as i64); out.extend(rgba.into_iter().map(|b| b as i64)); out
    }
    pub fn gltf_mesh_count(id: i64) -> i64 { gltfs().lock().unwrap().get(id).map(|d| d.doc.meshes().len() as i64).unwrap_or(0) }
    pub fn gltf_mesh_prim_count(id: i64, mi: i64) -> i64 { usize::try_from(mi).ok().and_then(|i| gltfs().lock().unwrap().get(id).and_then(|d| d.doc.meshes().nth(i)).map(|m| m.primitives().len() as i64)).unwrap_or(0) }
    pub fn gltf_prim_meta(id: i64, mi: i64, pi: i64) -> Vec<i64> {
        let (Ok(mi_u), Ok(pi_u)) = (usize::try_from(mi), usize::try_from(pi)) else { return vec![0, 0, 0]; };
        let s = gltfs().lock().unwrap();
        let Some(d) = s.get(id) else { return vec![0, 0, 0]; };
        let Some(pr) = d.doc.meshes().nth(mi_u).and_then(|m| m.primitives().nth(pi_u)) else { return vec![0, 0, 0]; };
        let r = pr.reader(|b| d.bufs.get(b.index()).map(|v| &v[..]));
        let has_t = if r.read_tangents().is_some() { 1 } else { 0 };
        let ic = pr.indices().map(|a| a.count() as i64).unwrap_or_else(|| pr.get(&gltf::Semantic::Positions).map(|a| a.count() as i64).unwrap_or(0));
        vec![pr.material().index().unwrap_or(0) as i64, has_t, ic]
    }
    pub(crate) struct PackedGltfPrim {
        pub verts: Arc<Vec<f32>>,
        pub indices: Vec<u32>,
        pub lod0_count: usize,
        pub lod_offsets: [usize; 5],
        pub lod_counts: [usize; 5],
        pub min: [f32; 3],
        pub max: [f32; 3],
    }
    fn prepack_gltf_primitive(bufs: &[gltf::buffer::Data], pr: gltf::Primitive<'_>, needs_tangents: bool) -> Option<PrepackedPrim> {
        let r = pr.reader(|b| bufs.get(b.index()).map(|v| &v[..]));
        let pos: Vec<[f32; 3]> = r.read_positions()?.collect();
        let vc = pos.len();
        if vc == 0 { return None; }
        let nrm: Vec<[f32; 3]> = r.read_normals().map(|it| it.collect()).unwrap_or_default();
        let mat = pr.material();
        let pbr = mat.pbr_metallic_roughness();
        let bc_tex = pbr.base_color_texture();
        let tc_set = bc_tex.as_ref().map(|t| t.tex_coord()).unwrap_or(0);
        let (uv_sc, uv_off, uv_rot) = bc_tex
            .as_ref()
            .and_then(|t| t.texture_transform())
            .map(|x| (x.scale(), x.offset(), x.rotation()))
            .unwrap_or(([1.0, 1.0], [0.0, 0.0], 0.0));
        let (cos_r, sin_r) = (uv_rot.cos(), uv_rot.sin());
        let raw_uv: Vec<[f32; 2]> = r.read_tex_coords(tc_set)
            .or_else(|| r.read_tex_coords(0))
            .map(|tc| tc.into_f32().collect())
            .unwrap_or_default();
        let mut eff_sc = uv_sc;
        let is_opaque_bark = !matches!(mat.alpha_mode(), gltf::material::AlphaMode::Mask)
            && mat.name().map(|n| {
                let lo = n.to_ascii_lowercase();
                lo.contains("bark") || lo.contains("trunk") || lo.contains("branch")
            }).unwrap_or(false);
        if is_opaque_bark && !raw_uv.is_empty() && eff_sc[1].abs() < 0.05 {
            let (mut min_v, mut max_v) = (f32::INFINITY, f32::NEG_INFINITY);
            for uv in &raw_uv {
                if uv[1] < min_v { min_v = uv[1]; }
                if uv[1] > max_v { max_v = uv[1]; }
            }
            let raw_v_span = (max_v - min_v).max(0.25);
            if raw_v_span * eff_sc[1].abs() < 0.25 {
                let target_sc = (0.45 / raw_v_span).clamp(0.12, 0.35);
                eff_sc[1] = if eff_sc[1] < 0.0 { -target_sc } else { target_sc };
            }
        }
        let (cx, cz, min_y_uv) = if raw_uv.is_empty() {
            let (mut sx, mut sz, mut my) = (0.0_f64, 0.0_f64, f32::INFINITY);
            for p in &pos {
                sx += p[0] as f64;
                sz += p[2] as f64;
                if p[1] < my { my = p[1]; }
            }
            let inv = 1.0 / (vc as f64);
            ((sx * inv) as f32, (sz * inv) as f32, my)
        } else {
            (0.0, 0.0, 0.0)
        };
        let mut uvs = Vec::with_capacity(vc);
        for i in 0..vc {
            let uv = if raw_uv.is_empty() {
                let p = pos[i];
                let angle = (p[2] - cz).atan2(p[0] - cx);
                let u = (angle.abs() / std::f32::consts::PI) * 2.0;
                let v = (p[1] - min_y_uv) * 0.65;
                [u, v]
            } else {
                raw_uv.get(i).copied().unwrap_or([0.0, 0.0])
            };
            let su = uv[0] * eff_sc[0];
            let sv = uv[1] * eff_sc[1];
            let tu = if uv_rot == 0.0 { su + uv_off[0] } else { su * cos_r + sv * sin_r + uv_off[0] };
            let tv = if uv_rot == 0.0 { sv + uv_off[1] } else { -su * sin_r + sv * cos_r + uv_off[1] };
            uvs.push([tu, tv]);
        }
        let base_indices: Vec<u32> = r.read_indices().map(|ind| ind.into_u32().collect()).unwrap_or_else(|| (0..vc as u32).collect());
        let mut tans: Vec<[f32; 4]> = r.read_tangents().map(|it| it.collect()).unwrap_or_default();
        let has_tangents = tans.len() >= vc || needs_tangents;
        if needs_tangents && tans.len() < vc {
            let mut tan1 = vec![[0.0_f32; 3]; vc];
            let mut tan2 = vec![[0.0_f32; 3]; vc];
            for tri in base_indices.chunks_exact(3) {
                let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                if i0 >= vc || i1 >= vc || i2 >= vc { continue; }
                let (p0, p1, p2) = (pos[i0], pos[i1], pos[i2]);
                let (w0, w1, w2) = (uvs[i0], uvs[i1], uvs[i2]);
                let (x1, y1, z1) = (p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]);
                let (x2, y2, z2) = (p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]);
                let (s1, t1) = (w1[0] - w0[0], w1[1] - w0[1]);
                let (s2, t2) = (w2[0] - w0[0], w2[1] - w0[1]);
                let denom = s1 * t2 - s2 * t1;
                if denom.abs() < 1e-8 { continue; }
                let inv = 1.0 / denom;
                let sdir = [(t2 * x1 - t1 * x2) * inv, (t2 * y1 - t1 * y2) * inv, (t2 * z1 - t1 * z2) * inv];
                let tdir = [(s1 * x2 - s2 * x1) * inv, (s1 * y2 - s2 * y1) * inv, (s1 * z2 - s2 * z1) * inv];
                for &idx in &[i0, i1, i2] {
                    tan1[idx][0] += sdir[0]; tan1[idx][1] += sdir[1]; tan1[idx][2] += sdir[2];
                    tan2[idx][0] += tdir[0]; tan2[idx][1] += tdir[1]; tan2[idx][2] += tdir[2];
                }
            }
            tans.resize(vc, [1.0, 0.0, 0.0, 1.0]);
            for i in 0..vc {
                let n = nrm.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
                let t = tan1[i];
                let dot = n[0] * t[0] + n[1] * t[1] + n[2] * t[2];
                let ox = t[0] - n[0] * dot;
                let oy = t[1] - n[1] * dot;
                let oz = t[2] - n[2] * dot;
                let len = (ox * ox + oy * oy + oz * oz).sqrt();
                if len > 1e-6 {
                    let (tx, ty, tz) = (ox / len, oy / len, oz / len);
                    let cx = n[1] * t[2] - n[2] * t[1];
                    let cy = n[2] * t[0] - n[0] * t[2];
                    let cz = n[0] * t[1] - n[1] * t[0];
                    let w = if cx * tan2[i][0] + cy * tan2[i][1] + cz * tan2[i][2] < 0.0 { -1.0 } else { 1.0 };
                    tans[i] = [tx, ty, tz, w];
                } else {
                    tans[i] = [1.0, 0.0, 0.0, 1.0];
                }
            }
        }
        let mut min = pos[0];
        let mut max = pos[0];
        let mut verts = Vec::with_capacity(vc * 12);
        for i in 0..vc {
            let p = pos[i];
            for k in 0..3 { if p[k] < min[k] { min[k] = p[k]; } if p[k] > max[k] { max[k] = p[k]; } }
            let n = nrm.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
            let t = tans.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]);
            let uv = uvs[i];
            verts.extend_from_slice(&[p[0], p[1], p[2], n[0], n[1], n[2], t[0], t[1], t[2], t[3], uv[0], uv[1]]);
        }
        Some(PrepackedPrim { verts: Arc::new(verts), base_indices, min, max, has_tangents })
    }
    pub(crate) fn pack_gltf_primitive(id: i64, mi: i64, pi: i64, needs_tangents: bool, lod1_d: i64, lod2_d: i64, lod3_d: i64) -> Option<PackedGltfPrim> {
        let (mi_u, pi_u) = (usize::try_from(mi).ok()?, usize::try_from(pi).ok()?);
        let doc_arc = {
            let s = gltfs().lock().unwrap();
            Arc::clone(s.get(id)?)
        };
        let (verts, mut indices, min, max) = if let Some(pp) = doc_arc.prepacked.get(&(mi_u, pi_u)).filter(|p| !needs_tangents || p.has_tangents) {
            (Arc::clone(&pp.verts), pp.base_indices.clone(), pp.min, pp.max)
        } else {
            let pr = doc_arc.doc.meshes().nth(mi_u)?.primitives().nth(pi_u)?;
            let pp = prepack_gltf_primitive(&doc_arc.bufs, pr, needs_tangents)?;
            (pp.verts, pp.base_indices, pp.min, pp.max)
        };
        let lod0_count = indices.len();
        let mut lod_offsets = [0usize; 5];
        let mut lod_counts = [lod0_count; 5];
        if lod0_count > 3000 {
            let tri_count = lod0_count / 3;
            let vc = verts.len() / 12;
            let mut par: Vec<u32> = (0..vc as u32).collect();
            let find = |par: &mut [u32], mut x: u32| -> u32 {
                while par[x as usize] != x { par[x as usize] = par[par[x as usize] as usize]; x = par[x as usize]; }
                x
            };
            for tri in indices[..lod0_count].chunks_exact(3) {
                let (a, b, c) = (tri[0], tri[1], tri[2]);
                if (a as usize) < vc && (b as usize) < vc && (c as usize) < vc {
                    let ra = find(&mut par, a); let rb = find(&mut par, b); let rc = find(&mut par, c);
                    let r = ra.min(rb).min(rc);
                    par[ra as usize] = r; par[rb as usize] = r; par[rc as usize] = r;
                }
            }
            let denoms = [lod1_d.max(1) as u32, lod2_d.max(1) as u32, lod3_d.max(1) as u32];
            for (slot, &denom) in denoms.iter().enumerate() {
                if denom > 1 {
                    let off = indices.len();
                    indices.reserve((tri_count / denom as usize + 64) * 3);
                    for ti in 0..tri_count {
                        let b = ti * 3;
                        let (i0, i1, i2) = (indices[b], indices[b + 1], indices[b + 2]);
                        let r = find(&mut par, i0);
                        if (r.wrapping_mul(2654435761) >> 16) % denom == 0 { indices.extend_from_slice(&[i0, i1, i2]); }
                    }
                    if indices.len() > off { lod_offsets[slot + 1] = off; lod_counts[slot + 1] = indices.len() - off; }
                }
            }
            lod_offsets[4] = lod_offsets[3]; lod_counts[4] = lod_counts[3];
        }
        Some(PackedGltfPrim { verts, indices, lod0_count, lod_offsets, lod_counts, min, max })
    }
    pub fn gltf_prim_positions(id: i64, mi: i64, pi: i64) -> Vec<f64> { let (Ok(mi_u), Ok(pi_u)) = (usize::try_from(mi), usize::try_from(pi)) else { return Vec::new(); }; gltfs().lock().unwrap().get(id).and_then(|d| d.doc.meshes().nth(mi_u).and_then(|m| m.primitives().nth(pi_u)).and_then(|p| p.reader(|b| d.bufs.get(b.index()).map(|v| &v[..])).read_positions()).map(|it| it.flat_map(|v| [v[0] as f64, v[1] as f64, v[2] as f64]).collect())).unwrap_or_default() }
    pub fn gltf_prim_normals(id: i64, mi: i64, pi: i64) -> Vec<f64> { let (Ok(mi_u), Ok(pi_u)) = (usize::try_from(mi), usize::try_from(pi)) else { return Vec::new(); }; gltfs().lock().unwrap().get(id).and_then(|d| d.doc.meshes().nth(mi_u).and_then(|m| m.primitives().nth(pi_u)).and_then(|p| p.reader(|b| d.bufs.get(b.index()).map(|v| &v[..])).read_normals()).map(|it| it.flat_map(|v| [v[0] as f64, v[1] as f64, v[2] as f64]).collect())).unwrap_or_default() }
    pub fn gltf_prim_tangents(id: i64, mi: i64, pi: i64) -> Vec<f64> { let (Ok(mi_u), Ok(pi_u)) = (usize::try_from(mi), usize::try_from(pi)) else { return Vec::new(); }; gltfs().lock().unwrap().get(id).and_then(|d| d.doc.meshes().nth(mi_u).and_then(|m| m.primitives().nth(pi_u)).and_then(|p| p.reader(|b| d.bufs.get(b.index()).map(|v| &v[..])).read_tangents()).map(|it| it.flat_map(|v| [v[0] as f64, v[1] as f64, v[2] as f64, v[3] as f64]).collect())).unwrap_or_default() }
    pub fn gltf_prim_uvs(id: i64, mi: i64, pi: i64) -> Vec<f64> { let (Ok(mi_u), Ok(pi_u)) = (usize::try_from(mi), usize::try_from(pi)) else { return Vec::new(); }; gltfs().lock().unwrap().get(id).and_then(|d| d.doc.meshes().nth(mi_u).and_then(|m| m.primitives().nth(pi_u)).and_then(|p| p.reader(|b| d.bufs.get(b.index()).map(|v| &v[..])).read_tex_coords(0)).map(|tc| tc.into_f32().flat_map(|v| [v[0] as f64, v[1] as f64]).collect())).unwrap_or_default() }
    pub fn gltf_prim_indices(id: i64, mi: i64, pi: i64) -> Vec<i64> { let (Ok(mi_u), Ok(pi_u)) = (usize::try_from(mi), usize::try_from(pi)) else { return Vec::new(); }; gltfs().lock().unwrap().get(id).and_then(|d| d.doc.meshes().nth(mi_u).and_then(|m| m.primitives().nth(pi_u)).and_then(|p| p.reader(|b| d.bufs.get(b.index()).map(|v| &v[..])).read_indices()).map(|ind| ind.into_u32().map(|v| v as i64).collect())).unwrap_or_default() }
}

pub mod vello_leaf {
    use super::{gpu_leaf, AsF64, AsI64, AsStrVec, SlotTable};
    use peniko::kurbo::{Affine, Circle, Line, Point, Rect, RoundedRect, Stroke};
    use peniko::{Blob, Color, Fill, FontData};
    use skrifa::raw::FileRef;
    use skrifa::MetadataProvider;
    use std::sync::{Arc, Mutex, OnceLock};
    use vello::{AaConfig, AaSupport, Glyph, RenderParams, Renderer, RendererOptions, Scene};

    struct Slot { renderer: Renderer, scene: Scene, font: Option<FontData> }
    fn slots() -> &'static Mutex<SlotTable<Slot>> { static S: OnceLock<Mutex<SlotTable<Slot>>> = OnceLock::new(); S.get_or_init(|| Mutex::new(SlotTable::default())) }

    fn draw_text(scene: &mut Scene, font: &Option<FontData>, text: &str, x: f64, y: f64, sz: f32, col: Color) {
        let Some(f) = font else { return; };
        let Ok(fr) = FileRef::new(f.data.as_ref()) else { return; };
        let fref = match fr { FileRef::Font(x) => x, FileRef::Collection(c) => match c.get(f.index) { Ok(x) => x, Err(_) => return } };
        let (cm, gm) = (fref.charmap(), fref.glyph_metrics(skrifa::instance::Size::new(sz), skrifa::instance::LocationRef::default()));
        let (mut cx, mut gs) = (x as f32, Vec::with_capacity(text.len()));
        for ch in text.chars() {
            let gid = cm.map(ch).unwrap_or_default();
            gs.push(Glyph { id: gid.to_u32(), x: cx, y: y as f32 });
            cx += gm.advance_width(gid).unwrap_or(sz * 0.5);
        }
        scene.draw_glyphs(f).font_size(sz).brush(col).draw(Fill::NonZero, gs.into_iter());
    }

    pub fn init_overlay(dev: i64, font_path: String) -> i64 {
        let opt = RendererOptions { use_cpu: false, antialiasing_support: AaSupport::area_only(), num_init_threads: None, pipeline_cache: None };
        let Some(Ok(renderer)) = gpu_leaf::with_device(dev, |d| Renderer::new(d, opt)) else { return -1; };
        let font = std::fs::read(&font_path).ok().map(|b| FontData::new(Blob::new(Arc::new(b)), 0));
        slots().lock().unwrap().push(Slot { renderer, scene: Scene::new(), font })
    }
    pub fn drop_overlay(handle: i64) { slots().lock().unwrap().take(handle); }

    #[allow(clippy::too_many_arguments)]
    pub fn render_hud_primitives<F1: AsF64, I1: AsI64, F2: AsF64, I2: AsI64, F3: AsF64, I3: AsI64, S1: AsStrVec, F4: AsF64, I4: AsI64>(
        dev: i64, handle: i64, view: i64, w: i64, h: i64,
        rf: F1, rc: I1, cf: F2, cc: I2, lf: F3, lc: I3, ts: S1, tf: F4, tc: I4,
    ) -> bool {
        let (rf, rc, cf, cc, lf, lc, ts, tf, tc) = (rf.to_f64_vec(), rc.to_i64_vec(), cf.to_f64_vec(), cc.to_i64_vec(), lf.to_f64_vec(), lc.to_i64_vec(), ts.to_str_vec(), tf.to_f64_vec(), tc.to_i64_vec());
        let Some((d, q, v)) = gpu_leaf::clone_device_queue_view(dev, view) else { return false; };
        let mut s = slots().lock().unwrap();
        let Some(slot) = s.get_mut(handle) else { return false; };
        slot.scene.reset();
        let col = |v: &[i64], o: usize| Color::from_rgba8(v[o] as u8, v[o + 1] as u8, v[o + 2] as u8, v[o + 3] as u8);
        for i in 0..(rf.len() / 6).min(rc.len() / 5) {
            let (f, c) = (&rf[i * 6..], &rc[i * 5..]);
            let rr = RoundedRect::from_rect(Rect::new(f[0], f[1], f[2], f[3]), f[4]);
            if c[0] == 0 { slot.scene.fill(Fill::NonZero, Affine::IDENTITY, col(c, 1), None, &rr); }
            else { slot.scene.stroke(&Stroke::new(f[5]), Affine::IDENTITY, col(c, 1), None, &rr); }
        }
        for i in 0..(cf.len() / 4).min(cc.len() / 5) {
            let (f, c) = (&cf[i * 4..], &cc[i * 5..]);
            let ci = Circle::new((f[0], f[1]), f[2]);
            if c[0] == 0 { slot.scene.fill(Fill::NonZero, Affine::IDENTITY, col(c, 1), None, &ci); }
            else { slot.scene.stroke(&Stroke::new(f[3]), Affine::IDENTITY, col(c, 1), None, &ci); }
        }
        for i in 0..(lf.len() / 5).min(lc.len() / 4) {
            let (f, c) = (&lf[i * 5..], &lc[i * 4..]);
            slot.scene.stroke(&Stroke::new(f[4]), Affine::IDENTITY, col(c, 0), None, &Line::new(Point::new(f[0], f[1]), Point::new(f[2], f[3])));
        }
        for i in 0..ts.len().min(tf.len() / 3).min(tc.len() / 4) {
            draw_text(&mut slot.scene, &slot.font, &ts[i], tf[i * 3], tf[i * 3 + 1], tf[i * 3 + 2] as f32, col(&tc, i * 4));
        }
        let params = RenderParams { base_color: Color::TRANSPARENT, width: w.max(1) as u32, height: h.max(1) as u32, antialiasing_method: AaConfig::Area };
        slot.renderer.render_to_texture(&d, &q, &slot.scene, &v, &params).is_ok()
    }
}

pub mod oidn_leaf {
    use super::AsF64;
    #[cfg(unix)]
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::path::Path;

    #[cfg(unix)]
    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }
    #[cfg(all(unix, target_os = "macos"))] const RTLD: c_int = 0x2 | 0x4;
    #[cfg(all(unix, not(target_os = "macos")))] const RTLD: c_int = 0x2;

    #[cfg(unix)]
    struct Lib(*mut c_void);
    #[cfg(unix)]
    impl Lib {
        fn open(p: &str) -> Option<Self> {
            let c = CString::new(p).ok()?;
            let h = unsafe { dlopen(c.as_ptr(), RTLD) };
            (!h.is_null()).then_some(Self(h))
        }
        unsafe fn sym<T: Copy>(&self, n: &CStr) -> Option<T> {
            assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
            let p = unsafe { dlsym(self.0, n.as_ptr()) };
            (!p.is_null()).then(|| unsafe { std::mem::transmute_copy(&p) })
        }
    }
    #[cfg(unix)]
    impl Drop for Lib { fn drop(&mut self) { if !self.0.is_null() { unsafe { dlclose(self.0) }; } } }

    pub fn is_file(path: String) -> bool { Path::new(&path).is_file() }
    #[cfg(unix)] pub fn can_open(path: String) -> bool { Lib::open(&path).is_some() }
    #[cfg(not(unix))] pub fn can_open(_path: String) -> bool { false }

    #[cfg(unix)]
    pub fn execute_rt<S: AsF64>(lib_path: String, linear_rgb: S, w: i64, h: i64, hdr: bool) -> Vec<f64> {
        let Some(expected) = (w > 0 && h > 0)
            .then(|| usize::try_from(w).ok().and_then(|wu| usize::try_from(h).ok().and_then(|hu| wu.checked_mul(hu)?.checked_mul(3))))
            .flatten()
        else { return Vec::new(); };
        let src = linear_rgb.to_f64_vec();
        if src.len() < expected { return Vec::new(); }
        let Some(lib) = Lib::open(&lib_path) else { return Vec::new(); };
        type NewDev = unsafe extern "C" fn(c_int) -> *mut c_void;
        type Ptr = unsafe extern "C" fn(*mut c_void);
        type NewFlt = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
        type SetImg = unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void, c_int, usize, usize, usize, usize, usize);
        type SetBool = unsafe extern "C" fn(*mut c_void, *const c_char, bool);
        type GetErr = unsafe extern "C" fn(*mut c_void, *mut *const c_char) -> c_int;
        let Some((new_d, com_d, rel_d, new_f, set_i, set_b, com_f, exe_f, rel_f, get_e)) = (|| unsafe {
            Some((lib.sym::<NewDev>(c"oidnNewDevice")?, lib.sym::<Ptr>(c"oidnCommitDevice")?, lib.sym::<Ptr>(c"oidnReleaseDevice")?, lib.sym::<NewFlt>(c"oidnNewFilter")?, lib.sym::<SetImg>(c"oidnSetSharedFilterImage")?, lib.sym::<SetBool>(c"oidnSetFilterBool")?, lib.sym::<Ptr>(c"oidnCommitFilter")?, lib.sym::<Ptr>(c"oidnExecuteFilter")?, lib.sym::<Ptr>(c"oidnReleaseFilter")?, lib.sym::<GetErr>(c"oidnGetDeviceError")?))
        })() else { return Vec::new(); };
        let dev = unsafe { new_d(0) };
        if dev.is_null() { return Vec::new(); }
        unsafe { com_d(dev) };
        if unsafe { get_e(dev, std::ptr::null_mut()) } != 0 { unsafe { rel_d(dev) }; return Vec::new(); }
        let flt = unsafe { new_f(dev, c"RT".as_ptr()) };
        if flt.is_null() { unsafe { rel_d(dev) }; return Vec::new(); }
        let mut c_in: Vec<f32> = src[..expected].iter().map(|&v| if v.is_finite() { v as f32 } else { 0.0 }).collect();
        let mut c_out = vec![0.0_f32; expected];
        unsafe {
            set_i(flt, c"color".as_ptr(), c_in.as_mut_ptr() as *mut c_void, 3, w as usize, h as usize, 0, 0, 0);
            set_i(flt, c"output".as_ptr(), c_out.as_mut_ptr() as *mut c_void, 3, w as usize, h as usize, 0, 0, 0);
            set_b(flt, c"hdr".as_ptr(), hdr);
            com_f(flt); exe_f(flt);
        }
        let err = unsafe { get_e(dev, std::ptr::null_mut()) };
        unsafe { rel_f(flt); rel_d(dev); }
        if err == 0 { c_out.into_iter().map(|v| if v.is_finite() { v as f64 } else { 0.0 }).collect() } else { Vec::new() }
    }
    #[cfg(not(unix))]
    pub fn execute_rt<S: AsF64>(_p: String, _r: S, _w: i64, _h: i64, _hdr: bool) -> Vec<f64> { Vec::new() }
}
