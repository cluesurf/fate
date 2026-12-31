use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

fn locate_term_binary() -> Option<PathBuf> {
    if let Ok(explicit) = env::var("FATE_BIN").or_else(|_| env::var("TERM_BIN")) {
        let candidate = PathBuf::from(explicit);
        if candidate.is_file() { return Some(candidate); }
    }
    if let Ok(home) = env::var("HOME") {
        let local_fate = PathBuf::from(&home).join(".base/@fate/code/call/fate");
        if local_fate.is_file() { return Some(local_fate); }
        let local_candidate = PathBuf::from(home).join(".base/@term/code/call/term");
        if local_candidate.is_file() { return Some(local_candidate); }
    }
    None
}

fn emit_slang_from_pure_term(graphics_deck_root: &Path, slang_out_directory: &Path, rust_out_path: &Path) {
    fs::create_dir_all(slang_out_directory).expect("Create generated slang directory");

    let term_line_js = env::var("FATE_LINE_JS").or_else(|_| env::var("TERM_LINE_JS"))
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| {
            let candidates = [
                graphics_deck_root.join("../../host/line.js"),
                graphics_deck_root.join("../../../fate/host/line.js"),
                graphics_deck_root.join("../../../../fate/host/line.js"),
                graphics_deck_root.join("../../../deck/fate/host/line.js"),
                graphics_deck_root.join("../../../../deck/fate/host/line.js"),
            ];
            candidates.into_iter().find_map(|p| p.canonicalize().ok())
        });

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

    let (run_dir, emit_target) = (graphics_deck_root.to_path_buf(), "code/shader/engine/emit.fate");

    let trusted_decks = "untrusted:@fate/base,@fate/base,untrusted:@fate/graphics,@fate/graphics";
    let output = if let Some(ref line_js) = term_line_js {
        Command::new("node")
            .arg(line_js)
            .arg("run")
            .arg(emit_target)
            .current_dir(&run_dir)
            .env("SHADER_OUTPUT_DIRECTORY", slang_out_directory)
            .env("FATE_RUST_OUTPUT", rust_out_path)
            .env("FATE_TRUSTED_FOREIGN_DECKS", trusted_decks)
            .env("FATE_STRICT_FOREIGN_GATE", "0")
            .output()
            .expect("Execute pure-Term shader emitter via host/line.js")
    } else {
        let term_bin = locate_term_binary().unwrap_or_else(|| PathBuf::from("fate"));
        Command::new(&term_bin)
            .arg("run")
            .arg("--environment")
            .arg("node")
            .arg(emit_target)
            .current_dir(&run_dir)
            .env("SHADER_OUTPUT_DIRECTORY", slang_out_directory)
            .env("FATE_RUST_OUTPUT", rust_out_path)
            .env("FATE_TRUSTED_FOREIGN_DECKS", trusted_decks)
            .env("FATE_STRICT_FOREIGN_GATE", "0")
            .output()
            .unwrap_or_else(|error| panic!("Execute pure-Fate emitter via {}: {error}", term_bin.display()))
    };

    if !output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        panic!("Pure-Term shader emission failed:\n{stdout}\n{stderr}");
    }
}

fn compile_slang_to_wgsl(
    slangc: &Path,
    slang_directory: &Path,
    output_directory: &Path,
    stem: &str,
) {
    let source_path = slang_directory.join(format!("{stem}.slang"));
    let output_path = output_directory.join(format!("{stem}.wgsl"));

    let output = Command::new(slangc)
        .arg(&source_path)
        .arg("-I")
        .arg(slang_directory)
        .arg("-target")
        .arg("wgsl")
        .arg("-matrix-layout-column-major")
        .arg("-o")
        .arg(&output_path)
        .output()
        .unwrap_or_else(|error| panic!("Failed to execute Khronos slangc at {}: {error}", slangc.display()));

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        panic!("Khronos slangc failed compiling Term-generated {}:\n{}\n{}", source_path.display(), stdout, stderr);
    }
}

fn main() {
    let manifest_directory = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let graphics_deck_root = manifest_directory.join("../../..").canonicalize().expect("Resolve deck/graphics root");
    let output_directory = PathBuf::from(env::var("OUT_DIR").unwrap());
    let slang_directory = output_directory.join("generated-slang");
    let slangc = locate_slangc();

    println!("cargo:rerun-if-env-changed=SLANGC");
    println!("cargo:rerun-if-env-changed=FATE_BIN");
    for rel in [
        "code/shader/engine/ast.fate", "code/shader/engine/common.fate", "code/shader/engine/openpbr.fate", "code/shader/engine/shadows.fate",
        "code/shader/engine/ibl-bake.fate", "code/shader/engine/sky.fate", "code/shader/engine/scene.fate", "code/shader/engine/composite.fate",
        "code/shader/engine/reference-path-tracer-types.fate", "code/shader/engine/reference-path-tracer.fate",
        "code/shader/engine/world-path-tracer-types.fate", "code/shader/engine/world-path-tracer-media.fate", "code/shader/engine/world-path-tracer.fate",
        "code/shader/engine/hybrid-gbuffer.fate", "code/shader/engine/hybrid-restir.fate", "code/shader/engine/hybrid-svgf.fate", "code/shader/engine/meshlet-cull.fate", "code/shader/engine/visibility-buffer.fate", "code/shader/engine/temporal-upscaler.fate", "code/shader/engine/restir-pt.fate", "code/shader/engine/volumetric-fog.fate", "code/shader/engine/camera-post.fate", "code/shader/engine/tree64-agg.fate", "code/shader/engine/horizon-shadow.fate", "code/shader/engine/pick-probe.fate", "code/shader/engine/visibility-id.fate", "code/shader/engine/impostor.fate", "code/shader/engine/impostor-bake.fate", "code/shader/engine/atlas-mipgen.fate", "code/shader/engine/water-sim.fate", "code/shader/engine/wind-sim.fate", "code/shader/engine/forest-generate.fate", "code/shader/engine/forest-cull.fate", "code/shader/engine/cloud-atlas-bake.fate", "code/shader/engine/forest-shadow-grid.fate", "code/shader/engine/forest-far-points.fate", "code/shader/engine/light-points.fate", "code/shader/engine/cloud-temporal.fate", "code/shader/engine/taa-resolve.fate", "code/shader/engine/contact-shadows.fate", "code/shader/engine/probe-gi-field.fate", "code/shader/engine/ray-shadows-adaptive-rt.fate", "code/shader/engine/ray-shadows-adaptive.fate", "code/shader/engine/sparse-volume-hdda.fate", "code/shader/engine/reactive-ground-bed.fate", "code/shader/engine/alpine-snow-pack.fate", "code/shader/engine/pbd-fluid-rigid.fate", "code/shader/engine/wave-atlas-and-ice.fate", "code/shader/engine/froxel-moss-campfire.fate", "code/shader/engine/heightfield-pyramid-and-hexplane.fate", "code/shader/engine/human-skin-spectral.fate", "code/shader/engine/human-eye-cornea.fate", "code/shader/engine/human-hair-compute.fate", "code/shader/engine/human-vbd-solve.fate", "code/shader/engine/hardware-rt-query.fate", "code/shader/engine/hardware-rt-pathtrace.fate", "code/shader/engine/hardware-rt-shadow-query.fate", "code/shader/engine/hardware-rt-reflection-query.fate", "code/shader/engine/light-tree-sample.fate", "code/shader/engine/path-guiding-sd-tree.fate", "code/shader/engine/subsurface-random-walk.fate", "code/shader/engine/hair-marschner.fate", "code/shader/engine/water-caustics.fate", "code/shader/engine/cloud-volumetric.fate", "code/shader/engine/atmosphere-lut.fate", "code/shader/engine/wind-skeletal-deform.fate", "code/shader/engine/combustion-advect.fate", "code/shader/engine/virtual-texture-feedback.fate", "code/shader/engine/stochastic-foliage-alpha.fate", "code/shader/engine/motion-vector-deform.fate", "code/shader/engine/spectral-dispersion.fate", "code/shader/engine/lens-optical-bokeh.fate", "code/shader/engine/emit.fate",
        "code/engine/asset-resolver.fate", "code/engine/camera-controller.fate", "code/engine/engine-cli.fate", "code/engine/live-daemon-core.fate", "code/engine/shot-planner.fate", "code/engine/cinema-planner.fate", "code/render/world-lights.fate", "code/render/world-terrain.fate", "code/render/camera-math.fate", "code/render/shasta-massif.fate", "code/render/mesh-tangents.fate", "code/render/visual-metrics.fate", "code/render/scene-protocol.fate", "code/render/pipeline-governor.fate", "code/render/temporal-upscale-plan.fate", "code/render/world-manifest-math.fate", "code/render/world-mesh-builders.fate", "code/render/asset-processor.fate", "code/render/ibl-prefilter.fate", "code/render/hud-layout.fate", "code/render/bvh-pack.fate", "code/render/pathtrace-driver.fate", "code/render/renderer-3d-plan.fate", "code/render/hybrid-driver.fate", "code/render/temporal-denoise.fate", "code/render/exr-writer.fate", "code/render/unified-physics-step.fate", "code/render/agx-ocio.fate", "code/render/oidn-policy.fate", "code/render/scene-telemetry.fate", "code/render/struct-parity-gate.fate", "code/render/octahedral-impostor.fate", "code/render/hardware-rt-bridge.fate", "code/render/indirect-draw-plan.fate", "code/render/light-tree-bvh.fate", "code/render/wavefront-queue-scheduler.fate", "code/render/ray-differential-mip.fate",
        "code/render/texture-pack.fate", "code/render/hdr-denoise.fate", "code/render/world-bvh.fate", "code/render/world-culling.fate", "code/render/meshlet-builder.fate", "code/render/tree64-baker.fate", "code/render/clearing-film-driver.fate", "code/render/pbr-displacement-sampler.fate", "code/render/horizon-map.fate", "code/render/rtin-meshlet.fate", "code/render/object-weathering-bake.fate", "code/render/metal-rt-plan.fate", "code/render/sobol-blue-noise.fate", "code/render/impostor-bake-plan.fate", "code/render/wave2-pass-plan.fate", "code/render/wave3-lighting-plan.fate", "code/render/botanical-texture-bridge.fate", "code/render/audit-shot-plan.fate", "code/render/mapterhorn-host-bridge.fate", "code/render/world-collision-plan.fate", "code/render/render-graph-plan.fate", "code/render/color-science-aces2.fate", "code/render/flip-perceptual-metric.fate", "code/render/perceptual-video-qa.fate", "code/render/virtual-shadow-map.fate", "code/render/cluster-lod-dag.fate", "code/render/radiance-cascades-3d.fate", "code/render/aspheric-lens-psf.fate", "code/render/spectral-caustics-bsdf.fate", "code/render/character-motion-ik.fate", "code/render/planetary-big-space.fate", "code/render/multiscale-matter-coupler.fate", "code/render/spatial-acoustics-bvh.fate", "code/render/environment-kernels-plan.fate", "code/render/reactive-ground-plan.fate", "code/render/procedural-tree-mesh.fate", "code/render/wind-skeleton-physics.fate", "code/render/world-scene-builder.fate", "code/render/gpu-leaf.fate", "code/render/host-leaf.fate", "code/render/asset-leaf.fate", "code/render/vello-leaf.fate", "code/render/asset-path-host.fate", "code/render/human-verify-host.fate", "code/render/oidn-host.fate", "code/render/video-capture-host.fate", "code/render/audit-runner-host.fate", "code/render/metal-rt-host.fate", "code/render/render-graph-host.fate", "code/render/world-host.fate", "code/render/renderer-2d-host.fate", "code/render/ibl-host.fate", "code/render/pmtiles-host.fate", "code/render/bvh-host.fate", "code/render/reference-lab-host.fate", "code/render/assets-host.fate", "code/render/environment-kernels-host.fate", "code/render/hybrid-realtime-host.fate", "code/render/physical-scene-loader-host.fate", "code/render/path-tracer-host.fate", "code/render/world-pathtrace-host.fate", "code/render/live-daemon-host.fate", "code/render/renderer-3d-host.fate", "code/render/engine-main-host.fate", "code/render/world-engine-export.fate", "code/lab/lab-normals.fate", "code/lab/lab-volume.fate", "code/lab/lab-registry.fate", "code/lab/multiscale-zoom-lab.fate", "code/lab/biome-savanna-lab.fate", "code/lab/biome-cathedral-lab.fate", "code/lab/biome-coastal-lab.fate", "code/lab/biome-canyon-lab.fate", "code/lab/biome-tundra-lab.fate", "code/lab/biome-rainforest-lab.fate", "code/lab/biome-desert-erg-lab.fate", "code/lab/biome-interior-studio-lab.fate", "code/lab/hero-forest-floor-1m.fate", "code/lab/hero-ponderosa-tree.fate", "code/lab/hero-volcanic-boulder.fate", "code/lab/physical-surfaces-showcase.fate",
    ] {
        println!("cargo:rerun-if-changed={}", graphics_deck_root.join(rel).display());
    }

    emit_slang_from_pure_term(&graphics_deck_root, &slang_directory, &output_directory.join("fate_world_engine.rs"));

    let wgsl_direct = [
        "hardware_rt_query", "hardware_rt_pathtrace", "hardware_rt_shadow_query", "hardware_rt_reflection_query",
        "impostor_bake", "atlas_mipgen", "water_sim", "wind_sim", "forest_generate", "forest_cull",
        "cloud_atlas_bake", "forest_shadow_grid", "forest_far_points", "light_points", "cloud_temporal",
        "taa_resolve", "contact_shadows", "probe_gi_field", "ray_shadows_adaptive_rt", "sparse_volume_hdda",
        "reactive_ground_bed", "alpine_snow_pack", "pbd_fluid_rigid", "wave_atlas_and_ice",
        "froxel_moss_campfire", "heightfield_pyramid_and_hexplane",
    ];
    for stem in wgsl_direct {
        let f = format!("{stem}.wgsl");
        fs::copy(slang_directory.join(&f), output_directory.join(&f))
            .unwrap_or_else(|e| panic!("Copy pure-Fate {f} into OUT_DIR: {e}"));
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
    for stem in slang_stems {
        compile_slang_to_wgsl(&slangc, &slang_directory, &output_directory, stem);
    }

    let mut table = String::from("pub fn embedded_wgsl_source(name: &str) -> String {\n    match name {\n");
    for stem in wgsl_direct.iter().chain(slang_stems.iter()) {
        table.push_str(&format!("        \"{stem}\" => include_str!(concat!(env!(\"OUT_DIR\"), \"/{stem}.wgsl\")).to_string(),\n"));
    }
    table.push_str("        _ => String::new(),\n    }\n}\n");
    fs::write(output_directory.join("embedded_wgsl.rs"), table).expect("Write embedded_wgsl.rs");
}
