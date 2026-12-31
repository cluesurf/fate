use std::cell::RefCell;
use std::rc::Rc;

const PMTILES_V3_HEADER_LEN: usize = 127;

fn decode_pmtiles_directory(bytes: &[u8], compression_code: i64) -> Vec<crate::PmtilesDirectoryEntry> {
    let raw = Rc::new(RefCell::new(bytes.iter().map(|&b| b as i64).collect()));
    let dec = crate::decode_pmtiles_directory_compressed_host(raw, compression_code).expect("decode pmtiles dir");
    assert!(dec.is_valid, "{}", dec.error_message);
    dec.entries
}

#[test]
fn pmtiles_v3_header_127_byte_round_trip() {
    let h = crate::PmtilesHeader {
        is_valid: true, error_message: String::new(), specification_version: 3, root_directory_offset: 127, root_directory_length: 4096,
        json_metadata_offset: 4223, json_metadata_length: 512, leaf_directories_offset: 4735, leaf_directories_length: 8192,
        tile_data_offset: 12927, tile_data_length: 1_048_576, addressed_tiles_count: 1024, tile_entries_count: 900, tile_contents_count: 850,
        is_clustered: true, internal_compression_code: 2, tile_compression_code: 1, tile_type_code: 4, minimum_zoom: 13, maximum_zoom: 17,
        minimum_longitude: -123.75, minimum_latitude: 40.9798981, maximum_longitude: -118.125, maximum_latitude: 45.0890356,
        center_zoom: 14, center_longitude: -122.1949, center_latitude: 41.4092,
    };
    let raw: Vec<i64> = crate::encode_pmtiles_header_bytes(&h).borrow().clone();
    assert_eq!(raw.len(), PMTILES_V3_HEADER_LEN);
    let p = crate::parse_pmtiles_header_bytes(&raw);
    assert!(p.is_valid && p.tile_data_offset == 12927 && p.tile_type_code == 4 && (p.center_latitude - 41.4092).abs() < 1e-6);
}

#[test]
fn pmtiles_directory_varint_decoding_and_hilbert_lookup() {
    let es = vec![
        crate::PmtilesDirectoryEntry { tile_identifier: 0, byte_offset: 0, byte_length: 512, run_length: 1 },
        crate::PmtilesDirectoryEntry { tile_identifier: 1, byte_offset: 512, byte_length: 1024, run_length: 2 },
        crate::PmtilesDirectoryEntry { tile_identifier: 5, byte_offset: 4096, byte_length: 768, run_length: 1 },
        crate::PmtilesDirectoryEntry { tile_identifier: 21, byte_offset: 0, byte_length: 256, run_length: 0 },
    ];
    let enc: Vec<u8> = crate::encode_pmtiles_directory_bytes(&es).borrow().iter().map(|&b| b as u8).collect();
    let dec = decode_pmtiles_directory(&enc, 1);
    assert_eq!(dec.len(), es.len());
    for (a, b) in dec.iter().zip(es.iter()) {
        assert_eq!((a.tile_identifier, a.byte_offset, a.byte_length, a.run_length), (b.tile_identifier, b.byte_offset, b.byte_length, b.run_length));
    }
    let found = crate::find_pmtiles_tile_entry(&dec, 42);
    assert!(found.is_found && found.entry.run_length == 0);
}

#[test]
fn hilbert_curve_bijection_and_adjacency() {
    assert_eq!((crate::mapterhorn_hilbert_tile_identifier(0, 0, 0), crate::mapterhorn_hilbert_tile_identifier(1, 0, 0), crate::mapterhorn_hilbert_tile_identifier(1, 1, 0)), (0, 1, 4));
    let mut coords = vec![(0i64, 0i64); 16];
    for x in 0..4 {
        for y in 0..4 {
            let id = crate::mapterhorn_hilbert_tile_identifier(2, x, y);
            let c = crate::mapterhorn_tile_id_to_zxy(id);
            assert_eq!((c.zoom, c.tile_x, c.tile_y), (2, x, y));
            coords[(id - 5) as usize] = (x, y);
        }
    }
    for i in 1..16 { assert_eq!((coords[i].0 - coords[i - 1].0).abs() + (coords[i].1 - coords[i - 1].1).abs(), 1); }
}

#[test]
fn mount_shasta_z14_routing_terrarium_seam_and_attribution() {
    let t = crate::mapterhorn_coordinates_to_tile(41.4092, -122.1949, 14);
    assert_eq!((t.tile_x, t.tile_y), (2630, 6118));
    assert_eq!(crate::mapterhorn_route_terrain_tile(14, t.tile_x, t.tile_y).archive_name, "6-10-23");
    let c = crate::mapterhorn_encode_terrarium_rgb(4322.125);
    assert!((crate::mapterhorn_decode_terrarium_rgb(c.red, c.green, c.blue) - 4322.125).abs() < 0.004);
    let s = crate::mapterhorn_viewport_attribution_summary(41.4092, -122.1949, 14);
    assert!(s.contains("USGS 3DEP 1m") && s.contains("Copernicus WorldDEM-30"));
}

#[test]
fn gzip_stored_block_and_local_pmtiles_archive_read_end_to_end() {
    let c = crate::mapterhorn_encode_terrarium_rgb(4322.0);
    let rgb = vec![c.red, c.green, c.blue, c.red, c.green, c.blue, c.red, c.green, c.blue, c.red, c.green, c.blue];
    let png: Vec<u8> = crate::asset_leaf::encode_png_rgb8(2, 2, rgb).into_iter().map(|b| b as u8).collect();
    let tid = crate::mapterhorn_hilbert_tile_identifier(14, 2630, 6118);
    let dir: Vec<i64> = crate::encode_pmtiles_directory_bytes(&[crate::PmtilesDirectoryEntry { tile_identifier: tid, byte_offset: 0, byte_length: png.len() as i64, run_length: 1 }]).borrow().clone();
    let gz: Vec<u8> = crate::host_leaf::gzip_deflate(dir).into_iter().map(|b| b as u8).collect();
    let root_off = PMTILES_V3_HEADER_LEN as i64;
    let tile_off = root_off + gz.len() as i64;
    let h = crate::PmtilesHeader {
        is_valid: true, error_message: String::new(), specification_version: 3, root_directory_offset: root_off, root_directory_length: gz.len() as i64,
        json_metadata_offset: tile_off, json_metadata_length: 0, leaf_directories_offset: tile_off, leaf_directories_length: 0,
        tile_data_offset: tile_off, tile_data_length: png.len() as i64, addressed_tiles_count: 1, tile_entries_count: 1, tile_contents_count: 1,
        is_clustered: true, internal_compression_code: 2, tile_compression_code: 1, tile_type_code: 2, minimum_zoom: 14, maximum_zoom: 14,
        minimum_longitude: -123.75, minimum_latitude: 40.97, maximum_longitude: -118.125, maximum_latitude: 45.08,
        center_zoom: 14, center_longitude: -122.1949, center_latitude: 41.4092,
    };
    let mut arch: Vec<u8> = crate::encode_pmtiles_header_bytes(&h).borrow().iter().map(|&b| b as u8).collect();
    arch.extend_from_slice(&gz); arch.extend_from_slice(&png);
    let tmp = std::env::temp_dir().join(format!("cluesurf-pmtiles-test-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(tmp.join("6-10-23.pmtiles"), &arch).unwrap();
    let blended = crate::sample_mapterhorn_blended_elevation_host(tmp.to_string_lossy().into_owned(), false, 41.4092, -122.1949, 14, 1400.0, 150.0).unwrap();
    assert!((blended - 4322.0).abs() < 0.01, "expected 4322.0 m, got {blended}");
}

#[test]
fn gzip_dynamic_huffman_directory_round_trip() {
    let mut es = Vec::new();
    let mut off = 0i64;
    for i in 0..96i64 {
        let l = 512 + ((i * 73) % 4096);
        es.push(crate::PmtilesDirectoryEntry { tile_identifier: 21 + i * 3, byte_offset: off, byte_length: l, run_length: if i % 7 == 0 { 2 } else { 1 } });
        off += l;
    }
    let enc: Vec<i64> = crate::encode_pmtiles_directory_bytes(&es).borrow().clone();
    let gz: Vec<u8> = crate::host_leaf::gzip_deflate(enc).into_iter().map(|b| b as u8).collect();
    let dec = decode_pmtiles_directory(&gz, 2);
    assert_eq!(dec.len(), es.len());
    for (a, b) in dec.iter().zip(es.iter()) {
        assert_eq!((a.tile_identifier, a.byte_offset, a.byte_length, a.run_length), (b.tile_identifier, b.byte_offset, b.byte_length, b.run_length));
    }
}

#[test]
fn metal3_wgpu_compiles_all_four_human_compute_pipelines() {
    let dev_id = crate::gpu_leaf::create_headless_device();
    let res = crate::verify_human_shaders_on_gpu_device(dev_id).expect("verify human shaders");
    crate::gpu_leaf::destroy_handle(10, dev_id);
    assert!(res.error_message.is_empty(), "{}", res.error_message);
    assert_eq!(res.validated_count, 4);
}

#[test]
fn metal3_all_seven_environment_compute_kernels_dispatch_and_produce_finite_outputs() {
    let dev_id = crate::gpu_leaf::create_headless_device();
    let err = crate::verify_environment_kernels_on_gpu_device(dev_id).expect("env kernels verify");
    crate::gpu_leaf::destroy_handle(10, dev_id);
    assert!(err.is_empty(), "{err}");
}
