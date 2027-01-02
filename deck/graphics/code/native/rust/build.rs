use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fnv1a_files(root: &Path, rels: &[&str]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for rel in rels {
        for &b in rel.as_bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
        h ^= 0xff; h = h.wrapping_mul(0x100000001b3);
        if let Ok(bytes) = fs::read(root.join(rel)) {
            for &b in &bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
        }
    }
    format!("{h:016x}")
}

fn locate_slangc() -> PathBuf {
    if let Ok(explicit) = env::var("SLANGC") {
        let candidate = PathBuf::from(explicit);
        if candidate.is_file() { return candidate; }
    }
    if let Ok(home) = env::var("HOME") {
        let local_candidate = PathBuf::from(home).join(".local/slang/bin/slangc");
        if local_candidate.is_file() { return local_candidate; }
    }
    PathBuf::from("slangc")
}

fn locate_fate_binary() -> PathBuf {
    if let Ok(explicit) = env::var("FATE_BIN").or_else(|_| env::var("TERM_BIN")) {
        let candidate = PathBuf::from(explicit);
        if candidate.is_file() { return candidate; }
    }
    if let Ok(home) = env::var("HOME") {
        let local_fate = PathBuf::from(&home).join(".base/@fate/code/call/fate");
        if local_fate.is_file() { return local_fate; }
    }
    let brew = PathBuf::from("/opt/homebrew/bin/fate");
    if brew.is_file() { return brew; }
    PathBuf::from("fate")
}

fn ensure_deck_links(graphics_deck_root: &Path) {
    if let Some(tool_root) = graphics_deck_root.parent().and_then(|p| p.parent()) {
        let local_link = graphics_deck_root.join("link");
        let root_link = tool_root.join("link");
        if root_link.is_dir() {
            let _ = fs::create_dir_all(&local_link);
            for scope in ["@fate", "@term"] {
                let (dst, src) = (local_link.join(scope), root_link.join(scope));
                #[cfg(unix)]
                if !dst.exists() && src.exists() { let _ = std::os::unix::fs::symlink(&src, &dst); }
            }
        }
        let tool_scope = local_link.join("@fate");
        if !tool_scope.join("grammar").exists() {
            let _ = fs::create_dir_all(&tool_scope);
            for sibling in ["base", "grammar", "display", "storage", "machine"] {
                let (src, dst) = (tool_root.join("deck").join(sibling), tool_scope.join(sibling));
                #[cfg(unix)]
                if src.is_dir() && !dst.exists() { let _ = std::os::unix::fs::symlink(&src, &dst); }
            }
        }
    }
}

fn newest_mtime(root: &Path, rels: &[&str]) -> Option<std::time::SystemTime> {
    rels.iter().filter_map(|r| fs::metadata(root.join(r)).ok()?.modified().ok()).max()
}

fn emit_shaders_if_dirty(graphics_deck_root: &Path, slang_out_directory: &Path, output_directory: &Path, shader_files: &[&str]) {
    fs::create_dir_all(slang_out_directory).expect("Create generated slang directory");
    let fp_path = output_directory.join("shader_sources.fp");
    let current_fp = fnv1a_files(graphics_deck_root, shader_files);
    let sentinel = slang_out_directory.join("texture_mipgen.wgsl");
    let scene_sentinel = slang_out_directory.join("scene.slang");
    if sentinel.is_file() && scene_sentinel.is_file() {
        if fs::read_to_string(&fp_path).ok().as_deref() == Some(current_fp.as_str()) {
            return;
        }
        if let (Some(src_t), Ok(s_t), Ok(m_t)) = (
            newest_mtime(graphics_deck_root, shader_files),
            fs::metadata(&scene_sentinel).and_then(|m| m.modified()),
            fs::metadata(&sentinel).and_then(|m| m.modified()),
        ) {
            if s_t >= src_t && m_t >= src_t {
                let _ = fs::write(&fp_path, &current_fp);
                return;
            }
        }
    }

    let trusted_decks = "untrusted:@fate/base,@fate/base,untrusted:@fate/graphics,@fate/graphics";
    let fate_bin = locate_fate_binary();
    let emit_mts = output_directory.join("emit_shaders.mts");
    let build_out = Command::new(&fate_bin)
        .args(["build", "--emit", "node", "code/shader/engine/emit.fate", "--output"])
        .arg(&emit_mts)
        .args(["--color", "never", "--no-progress"])
        .current_dir(graphics_deck_root)
        .env("FATE_TRUSTED_FOREIGN_DECKS", trusted_decks)
        .env("FATE_STRICT_FOREIGN_GATE", "0")
        .output()
        .unwrap_or_else(|e| panic!("Compile pure-Fate shader emitter via {}: {e}", fate_bin.display()));
    if !build_out.status.success() {
        panic!("Pure-Fate shader emitter build failed:\n{}\n{}", String::from_utf8_lossy(&build_out.stdout), String::from_utf8_lossy(&build_out.stderr));
    }

    let output = Command::new("node")
        .args(["-e", "import(process.env.FATE_EMIT_MTS).then(m => m.run())"])
        .current_dir(graphics_deck_root)
        .env("FATE_EMIT_MTS", &emit_mts)
        .env("SHADER_OUTPUT_DIRECTORY", slang_out_directory)
        .env_remove("FATE_RUST_OUTPUT")
        .output()
        .expect("Run emitted shader emitter via node");

    if !output.status.success() {
        panic!("Pure-Fate shader emission failed:\n{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    }
    let _ = fs::write(&fp_path, &current_fp);
}

fn patch_fate_046_map_compat(rust_out_path: &Path) {
    if let Ok(src) = fs::read_to_string(rust_out_path) {
        if src.contains("pub struct FateMap") && !src.contains("pub struct OrderedMap") && src.matches("as OrderedMap;").count() != 1 {
            let _ = fs::write(rust_out_path, format!("{}\npub use FateMap as OrderedMap;\npub use FateHash as KeyHash;\n", src.replace("\npub use FateMap as OrderedMap;\npub use FateHash as KeyHash;\n", "")));
        }
    }
}

fn emit_rust_engine_if_dirty(graphics_deck_root: &Path, output_directory: &Path, engine_files: &[&str]) {
    let rust_out_path = output_directory.join("fate_world_engine.rs");
    let fp_path = output_directory.join("engine_sources.fp");
    let current_fp = fnv1a_files(graphics_deck_root, engine_files);
    if rust_out_path.is_file() {
        if fs::read_to_string(&fp_path).ok().as_deref() == Some(current_fp.as_str()) { patch_fate_046_map_compat(&rust_out_path); return; }
        if let (Some(src_t), Ok(out_t)) = (newest_mtime(graphics_deck_root, engine_files), fs::metadata(&rust_out_path).and_then(|m| m.modified())) {
            if out_t >= src_t { patch_fate_046_map_compat(&rust_out_path); let _ = fs::write(&fp_path, &current_fp); return; }
        }
    }
    let trusted_decks = "untrusted:@fate/base,@fate/base,untrusted:@fate/graphics,@fate/graphics";
    let fate_bin = locate_fate_binary();
    let entry_path = graphics_deck_root.join("code/render/world-engine-export.fate");
    let output = Command::new(&fate_bin)
        .args(["build", "--emit", "rust"]).arg(&entry_path).args(["--output"]).arg(&rust_out_path).args(["--color", "never", "--no-progress"])
        .env("FATE_TRUSTED_FOREIGN_DECKS", trusted_decks).env("FATE_STRICT_FOREIGN_GATE", "0")
        .output().unwrap_or_else(|e| panic!("Execute pure-Fate Rust emitter via {}: {e}", fate_bin.display()));
    if !output.status.success() { panic!("Pure-Fate Rust emission failed:\n{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)); }
    patch_fate_046_map_compat(&rust_out_path);
    let _ = fs::write(&fp_path, &current_fp);
}

fn compile_slang_to_wgsl(slangc: &Path, slang_directory: &Path, output_directory: &Path, stem: &str) {
    let source_path = slang_directory.join(format!("{stem}.slang"));
    let output_path = output_directory.join(format!("{stem}.wgsl"));
    let cache_path = output_directory.join(format!("{stem}.slang.cached"));
    let mut src_bytes = fs::read(&source_path).unwrap_or_else(|e| panic!("Read {}: {e}", source_path.display()));
    for inc in ["common.slang", "openpbr.slang", "shadows.slang"] { if let Ok(b) = fs::read(slang_directory.join(inc)) { src_bytes.extend_from_slice(&b); } }
    if output_path.is_file() && fs::read(&cache_path).ok().as_deref() == Some(src_bytes.as_slice()) { return; }

    let output = Command::new(slangc)
        .arg(&source_path)
        .arg("-I")
        .arg(slang_directory)
        .args(["-target", "wgsl", "-matrix-layout-column-major", "-o"])
        .arg(&output_path)
        .output()
        .unwrap_or_else(|e| panic!("Failed to execute Khronos slangc at {}: {e}", slangc.display()));

    if !output.status.success() {
        panic!("Khronos slangc failed compiling {}:\n{}\n{}", source_path.display(), String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    }
    let _ = fs::write(&cache_path, &src_bytes);
}

fn main() {
    let manifest_directory = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let graphics_deck_root = manifest_directory.join("../../..").canonicalize().expect("Resolve deck/graphics root");
    let output_directory = PathBuf::from(env::var("OUT_DIR").unwrap());
    let slang_directory = output_directory.join("generated-slang");
    let slangc = locate_slangc();

    println!("cargo:rerun-if-env-changed=SLANGC");
    println!("cargo:rerun-if-env-changed=FATE_BIN");

    let shader_files: &[&str] = &[
        "code/shader/engine/ast.fate", "code/shader/engine/common.fate", "code/shader/engine/openpbr.fate", "code/shader/engine/shadows.fate",
        "code/shader/engine/ibl-bake.fate", "code/shader/engine/sky.fate", "code/shader/engine/scene.fate", "code/shader/engine/composite.fate",
        "code/shader/engine/reference-path-tracer-types.fate", "code/shader/engine/reference-path-tracer.fate",
        "code/shader/engine/world-path-tracer-types.fate", "code/shader/engine/world-path-tracer-media.fate", "code/shader/engine/world-path-tracer.fate",
        "code/shader/engine/hybrid-gbuffer.fate", "code/shader/engine/hybrid-restir.fate", "code/shader/engine/hybrid-svgf.fate", "code/shader/engine/meshlet-cull.fate", "code/shader/engine/visibility-buffer.fate", "code/shader/engine/temporal-upscaler.fate", "code/shader/engine/restir-pt.fate", "code/shader/engine/volumetric-fog.fate", "code/shader/engine/camera-post.fate", "code/shader/engine/tree64-agg.fate", "code/shader/engine/horizon-shadow.fate", "code/shader/engine/pick-probe.fate", "code/shader/engine/visibility-id.fate", "code/shader/engine/impostor.fate", "code/shader/engine/impostor-bake.fate", "code/shader/engine/atlas-mipgen.fate", "code/shader/engine/texture-mipgen.fate", "code/shader/engine/water-sim.fate", "code/shader/engine/hiz-pyramid.fate", "code/shader/engine/carried-foam.fate", "code/shader/engine/whitewater-particles.fate", "code/shader/engine/ember-particles.fate", "code/shader/engine/meadow-grass.fate", "code/shader/engine/duff-scatter.fate", "code/shader/engine/understory-scatter.fate", "code/shader/engine/wind-debris.fate", "code/shader/engine/wind-sim.fate", "code/shader/engine/forest-generate.fate", "code/shader/engine/forest-cull.fate", "code/shader/engine/cloud-atlas-bake.fate", "code/shader/engine/forest-shadow-grid.fate", "code/shader/engine/forest-far-points.fate", "code/shader/engine/light-points.fate", "code/shader/engine/cloud-temporal.fate", "code/shader/engine/taa-resolve.fate", "code/shader/engine/contact-shadows.fate", "code/shader/engine/probe-gi-field.fate", "code/shader/engine/ray-shadows-adaptive-rt.fate", "code/shader/engine/ray-shadows-adaptive.fate", "code/shader/engine/sparse-volume-hdda.fate", "code/shader/engine/reactive-ground-bed.fate", "code/shader/engine/alpine-snow-pack.fate", "code/shader/engine/pbd-fluid-rigid.fate", "code/shader/engine/wave-atlas-and-ice.fate", "code/shader/engine/froxel-moss-campfire.fate", "code/shader/engine/heightfield-pyramid-and-hexplane.fate", "code/shader/engine/human-skin-spectral.fate", "code/shader/engine/human-eye-cornea.fate", "code/shader/engine/human-hair-compute.fate", "code/shader/engine/human-vbd-solve.fate", "code/shader/engine/hardware-rt-query.fate", "code/shader/engine/hardware-rt-pathtrace.fate", "code/shader/engine/hardware-rt-shadow-query.fate", "code/shader/engine/hardware-rt-reflection-query.fate", "code/shader/engine/light-tree-sample.fate", "code/shader/engine/path-guiding-sd-tree.fate", "code/shader/engine/subsurface-random-walk.fate", "code/shader/engine/hair-marschner.fate", "code/shader/engine/water-caustics.fate", "code/shader/engine/cloud-volumetric.fate", "code/shader/engine/atmosphere-lut.fate", "code/shader/engine/wind-skeletal-deform.fate", "code/shader/engine/combustion-advect.fate", "code/shader/engine/virtual-texture-feedback.fate", "code/shader/engine/stochastic-foliage-alpha.fate", "code/shader/engine/motion-vector-deform.fate", "code/shader/engine/spectral-dispersion.fate", "code/shader/engine/lens-optical-bokeh.fate", "code/shader/engine/emit.fate",
    ];
    let engine_files: &[&str] = &[
        "code/engine/asset-resolver.fate", "code/engine/camera-controller.fate", "code/engine/engine-cli.fate", "code/engine/live-daemon-core.fate", "code/engine/shot-planner.fate", "code/engine/cinema-planner.fate", "code/render/world-lights.fate", "code/render/world-terrain.fate", "code/render/camera-math.fate", "code/render/shasta-massif.fate", "code/render/mesh-tangents.fate", "code/render/visual-metrics.fate", "code/render/scene-protocol.fate", "code/render/pipeline-governor.fate", "code/render/temporal-upscale-plan.fate", "code/render/world-manifest-math.fate", "code/render/world-mesh-builders.fate", "code/render/asset-processor.fate", "code/render/ibl-prefilter.fate", "code/render/hud-layout.fate", "code/render/bvh-pack.fate", "code/render/pathtrace-driver.fate", "code/render/renderer-3d-plan.fate", "code/render/hybrid-driver.fate", "code/render/temporal-denoise.fate", "code/render/exr-writer.fate", "code/render/unified-physics-step.fate", "code/render/agx-ocio.fate", "code/render/oidn-policy.fate", "code/render/scene-telemetry.fate", "code/render/struct-parity-gate.fate", "code/render/octahedral-impostor.fate", "code/render/hardware-rt-bridge.fate", "code/render/indirect-draw-plan.fate", "code/render/light-tree-bvh.fate", "code/render/wavefront-queue-scheduler.fate", "code/render/ray-differential-mip.fate",
        "code/render/texture-pack.fate", "code/render/hdr-denoise.fate", "code/render/world-bvh.fate", "code/render/world-culling.fate", "code/render/meshlet-builder.fate", "code/render/tree64-baker.fate", "code/render/clearing-film-driver.fate", "code/render/pbr-displacement-sampler.fate", "code/render/horizon-map.fate", "code/render/rtin-meshlet.fate", "code/render/object-weathering-bake.fate", "code/render/metal-rt-plan.fate", "code/render/sobol-blue-noise.fate", "code/render/impostor-bake-plan.fate", "code/render/wave2-pass-plan.fate", "code/render/wave3-lighting-plan.fate", "code/render/botanical-texture-bridge.fate", "code/render/audit-shot-plan.fate", "code/render/mapterhorn-host-bridge.fate", "code/render/world-collision-plan.fate", "code/render/render-graph-plan.fate", "code/render/color-science-aces2.fate", "code/render/flip-perceptual-metric.fate", "code/render/perceptual-video-qa.fate", "code/render/virtual-shadow-map.fate", "code/render/cluster-lod-dag.fate", "code/render/radiance-cascades-3d.fate", "code/render/aspheric-lens-psf.fate", "code/render/spectral-caustics-bsdf.fate", "code/render/character-motion-ik.fate", "code/render/planetary-big-space.fate", "code/render/multiscale-matter-coupler.fate", "code/render/spatial-acoustics-bvh.fate", "code/render/environment-kernels-plan.fate", "code/render/reactive-ground-plan.fate", "code/render/procedural-tree-mesh.fate", "code/render/procedural-crag-mesh.fate", "code/render/wind-skeleton-physics.fate", "code/render/world-scene-builder.fate", "code/render/gpu-leaf.fate", "code/render/host-leaf.fate", "code/render/asset-leaf.fate", "code/render/vello-leaf.fate", "code/render/asset-path-host.fate", "code/render/human-verify-host.fate", "code/render/oidn-host.fate", "code/render/video-capture-host.fate", "code/render/audit-runner-host.fate", "code/render/metal-rt-host.fate", "code/render/render-graph-host.fate", "code/render/world-host.fate", "code/render/renderer-2d-host.fate", "code/render/ibl-host.fate", "code/render/pmtiles-host.fate", "code/render/bvh-host.fate", "code/render/reference-lab-host.fate", "code/render/assets-host.fate", "code/render/environment-kernels-host.fate", "code/render/hybrid-realtime-host.fate", "code/render/physical-scene-loader-host.fate", "code/render/path-tracer-host.fate", "code/render/world-pathtrace-host.fate", "code/render/live-daemon-host.fate", "code/render/renderer-3d-host.fate", "code/render/engine-main-host.fate", "code/render/world-engine-export.fate", "code/lab/lab-normals.fate", "code/lab/lab-volume.fate", "code/lab/lab-registry.fate", "code/lab/multiscale-zoom-lab.fate", "code/lab/biome-savanna-lab.fate", "code/lab/biome-cathedral-lab.fate", "code/lab/biome-coastal-lab.fate", "code/lab/biome-canyon-lab.fate", "code/lab/biome-tundra-lab.fate", "code/lab/biome-rainforest-lab.fate", "code/lab/biome-desert-erg-lab.fate", "code/lab/biome-interior-studio-lab.fate", "code/lab/hero-forest-floor-1m.fate", "code/lab/hero-ponderosa-tree.fate", "code/lab/hero-volcanic-boulder.fate", "code/lab/physical-surfaces-showcase.fate",
    ];
    for rel in shader_files.iter().chain(engine_files.iter()) {
        println!("cargo:rerun-if-changed={}", graphics_deck_root.join(rel).display());
    }

    ensure_deck_links(&graphics_deck_root);

    std::thread::scope(|s| {
        s.spawn(|| emit_shaders_if_dirty(&graphics_deck_root, &slang_directory, &output_directory, shader_files));
        s.spawn(|| emit_rust_engine_if_dirty(&graphics_deck_root, &output_directory, engine_files));
    });

    let wgsl_direct = [
        "hardware_rt_query", "hardware_rt_pathtrace", "hardware_rt_shadow_query", "hardware_rt_reflection_query",
        "impostor_bake", "atlas_mipgen", "texture_mipgen", "water_sim", "hiz_pyramid", "carried_foam", "whitewater_particles", "ember_particles", "meadow_grass", "duff_scatter", "understory_scatter", "wind_debris", "wind_sim", "forest_generate", "forest_cull",
        "cloud_atlas_bake", "forest_shadow_grid", "forest_far_points", "light_points", "cloud_temporal",
        "taa_resolve", "contact_shadows", "probe_gi_field", "ray_shadows_adaptive_rt", "sparse_volume_hdda",
        "reactive_ground_bed", "alpine_snow_pack", "pbd_fluid_rigid", "wave_atlas_and_ice",
        "froxel_moss_campfire", "heightfield_pyramid_and_hexplane",
    ];
    for stem in wgsl_direct {
        let f = format!("{stem}.wgsl");
        let src = slang_directory.join(&f);
        let dst = output_directory.join(&f);
        if let Ok(bytes) = fs::read(&src) {
            if fs::read(&dst).ok().as_deref() != Some(bytes.as_slice()) {
                fs::write(&dst, &bytes).unwrap_or_else(|e| panic!("Write pure-Fate {f} into OUT_DIR: {e}"));
            }
        }
    }

    let slang_stems = [
        "ibl_bake", "sky", "scene", "composite", "reference_path_tracer", "world_path_tracer",
        "hybrid_gbuffer", "hybrid_restir", "hybrid_svgf_temporal", "hybrid_svgf_atrous",
        "meshlet_cull", "visibility_buffer", "temporal_upscaler", "restir_pt", "volumetric_fog",
        "camera_post", "tree64_agg", "horizon_shadow", "pick_probe", "visibility_id", "impostor",
        "light_tree_sample", "path_guiding_sd_tree", "subsurface_random_walk", "hair_marschner",
        "water_caustics", "cloud_volumetric", "atmosphere_lut", "wind_skeletal_deform",
        "combustion_advect", "virtual_texture_feedback", "stochastic_foliage_alpha",
        "motion_vector_deform", "spectral_dispersion", "lens_optical_bokeh",
        "human_skin_spectral", "human_eye_cornea", "human_hair_compute", "human_vbd_solve", "ray_shadows_adaptive",
    ];
    std::thread::scope(|s| {
        for stem in slang_stems {
            let (slangc_ref, slang_dir_ref, out_dir_ref) = (&slangc, &slang_directory, &output_directory);
            s.spawn(move || compile_slang_to_wgsl(slangc_ref, slang_dir_ref, out_dir_ref, stem));
        }
    });

    let mut table = String::from("pub fn embedded_wgsl_source(name: &str) -> String {\n    match name {\n");
    for stem in wgsl_direct.iter().chain(slang_stems.iter()) {
        table.push_str(&format!("        \"{stem}\" => include_str!(concat!(env!(\"OUT_DIR\"), \"/{stem}.wgsl\")).to_string(),\n"));
    }
    table.push_str("        _ => String::new(),\n    }\n}\n");
    let emb_path = output_directory.join("embedded_wgsl.rs");
    if fs::read_to_string(&emb_path).ok().as_deref() != Some(table.as_str()) {
        fs::write(&emb_path, table).expect("Write embedded_wgsl.rs");
    }
}
