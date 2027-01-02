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
