//! Thin Rust FFI shell for PMTiles v3 archive I/O and Mapterhorn DEM streaming.
//!
//! All PMTiles v3 binary header/directory codecs, Hilbert curve forward/inverse
//! transforms, archive routing, Terrarium RGB elevation math, zoom quantization,
//! DEM seam feathering, commercial-clean license firewall, and dynamic legal
//! attribution summaries live in pure `.fate` (`deck/graphics/code/render/mapterhorn-host-bridge.fate`)
//! and are invoked directly via `crate::*`. This module retains only thin OS I/O:
//! file seek/read, system `gzip -dc` decompression, `image` PNG/WebP decoding,
//! and optional opt-in `curl` HTTP Range streaming (`CLUESURF_MAPTERHORN_ONLINE=1`).

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const PMTILES_V3_HEADER_LEN: usize = 127;
pub const PMTILES_V3_MAGIC: &[u8; 7] = b"PMTiles";
pub const MAPTERHORN_TERRAIN_BASE_URL: &str = "https://download.mapterhorn.com";
pub const MAPTERHORN_IMAGERY_BASE_URL: &str = "https://download.mapterhorn.com/imagery";
pub const MAPTERHORN_DEFAULT_SEAM_OVERLAP_METERS: f32 = 150.0;
pub const MAPTERHORN_CACHE_SUBDIR: &str = ".base/@fate/code/land/mapterhorn";
pub const WEB_MERCATOR_MAX_LAT_DEG: f64 = 85.05112878;
const MAX_INFLATED_DIRECTORY_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum PmTilesCompression { Unknown = 0, None = 1, Gzip = 2, Brotli = 3, Zstd = 4 }

impl PmTilesCompression {
    pub fn from_u8(v: u8) -> Self {
        match v { 1 => Self::None, 2 => Self::Gzip, 3 => Self::Brotli, 4 => Self::Zstd, _ => Self::Unknown }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum PmTilesTileType { Unknown = 0, Mvt = 1, Png = 2, Jpeg = 3, Webp = 4, Avif = 5 }

impl PmTilesTileType {
    pub fn from_u8(v: u8) -> Self {
        match v { 1 => Self::Mvt, 2 => Self::Png, 3 => Self::Jpeg, 4 => Self::Webp, 5 => Self::Avif, _ => Self::Unknown }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PmTilesHeader {
    pub spec_version: u8,
    pub root_dir_offset: u64, pub root_dir_length: u64,
    pub json_metadata_offset: u64, pub json_metadata_length: u64,
    pub leaf_dirs_offset: u64, pub leaf_dirs_length: u64,
    pub tile_data_offset: u64, pub tile_data_length: u64,
    pub addressed_tiles_count: u64, pub tile_entries_count: u64, pub tile_contents_count: u64,
    pub clustered: bool,
    pub internal_compression: PmTilesCompression, pub tile_compression: PmTilesCompression, pub tile_type: PmTilesTileType,
    pub min_zoom: u8, pub max_zoom: u8,
    pub min_lon: f64, pub min_lat: f64, pub max_lon: f64, pub max_lat: f64,
    pub center_zoom: u8, pub center_lon: f64, pub center_lat: f64,
}

impl PmTilesHeader {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let raw_bytes: Vec<i64> = bytes.iter().map(|&b| b as i64).collect();
        let raw = crate::parse_pmtiles_header_bytes(&raw_bytes);
        if !raw.is_valid { bail!("{}", raw.error_message); }
        Ok(Self {
            spec_version: raw.specification_version as u8,
            root_dir_offset: raw.root_directory_offset as u64, root_dir_length: raw.root_directory_length as u64,
            json_metadata_offset: raw.json_metadata_offset as u64, json_metadata_length: raw.json_metadata_length as u64,
            leaf_dirs_offset: raw.leaf_directories_offset as u64, leaf_dirs_length: raw.leaf_directories_length as u64,
            tile_data_offset: raw.tile_data_offset as u64, tile_data_length: raw.tile_data_length as u64,
            addressed_tiles_count: raw.addressed_tiles_count as u64, tile_entries_count: raw.tile_entries_count as u64,
            tile_contents_count: raw.tile_contents_count as u64, clustered: raw.is_clustered,
            internal_compression: PmTilesCompression::from_u8(raw.internal_compression_code as u8),
            tile_compression: PmTilesCompression::from_u8(raw.tile_compression_code as u8),
            tile_type: PmTilesTileType::from_u8(raw.tile_type_code as u8),
            min_zoom: raw.minimum_zoom as u8, max_zoom: raw.maximum_zoom as u8,
            min_lon: raw.minimum_longitude, min_lat: raw.minimum_latitude,
            max_lon: raw.maximum_longitude, max_lat: raw.maximum_latitude,
            center_zoom: raw.center_zoom as u8, center_lon: raw.center_longitude, center_lat: raw.center_latitude,
        })
    }

    pub fn encode(&self) -> [u8; PMTILES_V3_HEADER_LEN] {
        let fate_header = crate::PmtilesHeader {
            is_valid: true, error_message: String::new(),
            specification_version: self.spec_version as i64,
            root_directory_offset: self.root_dir_offset as i64, root_directory_length: self.root_dir_length as i64,
            json_metadata_offset: self.json_metadata_offset as i64, json_metadata_length: self.json_metadata_length as i64,
            leaf_directories_offset: self.leaf_dirs_offset as i64, leaf_directories_length: self.leaf_dirs_length as i64,
            tile_data_offset: self.tile_data_offset as i64, tile_data_length: self.tile_data_length as i64,
            addressed_tiles_count: self.addressed_tiles_count as i64, tile_entries_count: self.tile_entries_count as i64,
            tile_contents_count: self.tile_contents_count as i64, is_clustered: self.clustered,
            internal_compression_code: self.internal_compression as i64,
            tile_compression_code: self.tile_compression as i64, tile_type_code: self.tile_type as i64,
            minimum_zoom: self.min_zoom as i64, maximum_zoom: self.max_zoom as i64,
            minimum_longitude: self.min_lon, minimum_latitude: self.min_lat,
            maximum_longitude: self.max_lon, maximum_latitude: self.max_lat,
            center_zoom: self.center_zoom as i64, center_longitude: self.center_lon, center_latitude: self.center_lat,
        };
        let encoded = crate::encode_pmtiles_header_bytes(&fate_header);
        let mut out = [0u8; PMTILES_V3_HEADER_LEN];
        for (dst, &src) in out.iter_mut().zip(encoded.borrow().iter()) { *dst = src as u8; }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmTilesDirEntry { pub tile_id: u64, pub offset: u64, pub length: u32, pub run_length: u32 }

impl PmTilesDirEntry {
    pub fn is_leaf(&self) -> bool { self.run_length == 0 }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewportAttribution {
    pub source_id: String, pub display_name: String, pub license_code: String, pub credit_notice: String, pub is_3d_safe: bool,
}

#[derive(Clone, Debug)]
pub struct DecodedDemTile {
    pub width: u32, pub height: u32, pub zoom: u8, pub tile_x: u32, pub tile_y: u32, pub elevations_meters: Vec<f32>,
}

impl DecodedDemTile {
    pub fn sample_bilinear(&self, u: f32, v: f32) -> f32 {
        if self.width == 0 || self.height == 0 || self.elevations_meters.is_empty() { return 0.0; }
        let (fx, fy) = (u.clamp(0.0, 1.0) * (self.width - 1) as f32, v.clamp(0.0, 1.0) * (self.height - 1) as f32);
        let (x0, y0) = ((fx.floor() as u32).min(self.width - 1), (fy.floor() as u32).min(self.height - 1));
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let at = |x: u32, y: u32| self.elevations_meters[(y * self.width + x) as usize];
        (at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx) * (1.0 - ty) + (at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx) * ty
    }
}

fn entries_to_fate_vec(entries: &[PmTilesDirEntry]) -> Vec<crate::PmtilesDirectoryEntry> {
    entries.iter().map(|e| crate::PmtilesDirectoryEntry {
        tile_identifier: e.tile_id as i64, byte_offset: e.offset as i64, byte_length: e.length as i64, run_length: e.run_length as i64,
    }).collect()
}

fn entry_from_fate(e: &crate::PmtilesDirectoryEntry) -> PmTilesDirEntry {
    PmTilesDirEntry { tile_id: e.tile_identifier as u64, offset: e.byte_offset as u64, length: e.byte_length as u32, run_length: e.run_length as u32 }
}

pub fn decode_pmtiles_directory(bytes: &[u8]) -> Result<Vec<PmTilesDirEntry>> {
    let raw: Vec<i64> = bytes.iter().map(|&b| b as i64).collect();
    let decoded = crate::decode_pmtiles_directory_bytes(&raw);
    if !decoded.is_valid { bail!("{}", decoded.error_message); }
    Ok(decoded.entries.iter().map(entry_from_fate).collect())
}

pub fn encode_pmtiles_directory(entries: &[PmTilesDirEntry]) -> Vec<u8> {
    let fate_entries = entries_to_fate_vec(entries);
    crate::encode_pmtiles_directory_bytes(&fate_entries).borrow().iter().map(|&b| b as u8).collect()
}

pub fn decode_pmtiles_directory_compressed(bytes: &[u8], compression: PmTilesCompression) -> Result<Vec<PmTilesDirEntry>> {
    match compression {
        PmTilesCompression::None => decode_pmtiles_directory(bytes),
        PmTilesCompression::Gzip => decode_pmtiles_directory(&inflate_gzip(bytes)?),
        other => bail!("Unsupported PMTiles directory compression: {:?}", other),
    }
}

pub fn find_tile_entry(entries: &[PmTilesDirEntry], tile_id: u64) -> Option<PmTilesDirEntry> {
    let fate_entries = entries_to_fate_vec(entries);
    let lookup = crate::find_pmtiles_tile_entry(&fate_entries, tile_id as i64);
    lookup.is_found.then(|| entry_from_fate(&lookup.entry))
}

pub fn zxy_to_tile_id(z: u8, x: u32, y: u32) -> u64 { crate::mapterhorn_hilbert_tile_identifier(z as i64, x as i64, y as i64) as u64 }
pub fn tile_id_to_zxy(tile_id: u64) -> (u8, u32, u32) { let c = crate::mapterhorn_tile_id_to_zxy(tile_id as i64); (c.zoom as u8, c.tile_x as u32, c.tile_y as u32) }
pub fn route_mapterhorn_dem_archive(z: u8, x: u32, y: u32) -> (String, String) { let r = crate::mapterhorn_route_terrain_tile(z as i64, x as i64, y as i64); (r.archive_name, r.archive_url) }
pub fn route_mapterhorn_imagery_archive_2d_only(z: u8, x: u32, y: u32) -> (String, String) { let r = crate::mapterhorn_route_imagery_tile(z as i64, x as i64, y as i64); (r.archive_name, r.archive_url) }
pub fn lat_lon_to_tile(lat_deg: f64, lon_deg: f64, z: u8) -> (u32, u32) { let c = crate::mapterhorn_coordinates_to_tile(lat_deg, lon_deg, z as i64); (c.tile_x as u32, c.tile_y as u32) }
pub fn lat_lon_to_tile_uv(lat_deg: f64, lon_deg: f64, z: u8) -> (u32, u32, f32, f32) { let c = crate::mapterhorn_coordinates_to_tile_uv(lat_deg, lon_deg, z as i64); (c.tile_x as u32, c.tile_y as u32, c.fraction_u as f32, c.fraction_v as f32) }
pub fn decode_terrarium_rgb(r: u8, g: u8, b: u8) -> f32 { crate::mapterhorn_decode_terrarium_rgb(r as i64, g as i64, b as i64) as f32 }
pub fn encode_terrarium_rgb(meters: f32) -> (u8, u8, u8) { let c = crate::mapterhorn_encode_terrarium_rgb(meters as f64); (c.red as u8, c.green as u8, c.blue as u8) }
pub fn zoom_adaptive_elevation_step_meters(z: u8) -> f32 { crate::mapterhorn_zoom_elevation_step(z as i64) as f32 }
pub fn quantize_elevation_for_zoom(meters: f32, z: u8) -> f32 { crate::mapterhorn_quantize_elevation(meters as f64, z as i64) as f32 }
pub fn blend_dem_seam(primary: f32, fallback: f32, dist: f32, overlap: f32) -> f32 { crate::mapterhorn_blend_dem_seam(primary as f64, fallback as f64, dist as f64, overlap as f64) as f32 }
pub fn is_source_commercially_clean(license_code: &str) -> bool { crate::mapterhorn_source_is_commercially_clean(license_code.to_string()) }
pub fn viewport_attribution_summary(lat_deg: f64, lon_deg: f64, zoom: u8) -> String { crate::mapterhorn_viewport_attribution_summary(lat_deg, lon_deg, zoom as i64) }

pub fn resolve_viewport_attributions(min_lat: f64, min_lon: f64, max_lat: f64, max_lon: f64, max_zoom: u8) -> Vec<ViewportAttribution> {
    crate::mapterhorn_resolve_viewport_attributions(min_lat, min_lon, max_lat, max_lon, max_zoom as i64)
        .borrow().iter().map(|e| ViewportAttribution {
            source_id: e.source_identifier.clone(), display_name: e.display_name.clone(),
            license_code: e.license_code.clone(), credit_notice: e.credit_notice.clone(), is_3d_safe: e.is_three_dimensional_safe,
        }).collect()
}

/// Thin OS FFI wrapper invoking system `gzip -dc` with bounded output read.
pub fn inflate_gzip(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut child = Command::new("gzip").arg("-dc").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().context("Spawning system gzip -dc")?;
    let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("Missing gzip stdin pipe"))?;
    let stdout = child.stdout.take().ok_or_else(|| anyhow!("Missing gzip stdout pipe"))?;
    let mut stderr = child.stderr.take().ok_or_else(|| anyhow!("Missing gzip stderr pipe"))?;
    let mut out = Vec::new();
    std::thread::scope(|s| {
        s.spawn(move || { let _ = stdin.write_all(bytes); });
        stdout.take((MAX_INFLATED_DIRECTORY_BYTES + 1) as u64).read_to_end(&mut out)
    }).context("Reading gzip -dc output")?;
    if out.len() > MAX_INFLATED_DIRECTORY_BYTES {
        let _ = child.kill(); let _ = child.wait();
        bail!("Inflated stream exceeds {} byte limit", MAX_INFLATED_DIRECTORY_BYTES);
    }
    if !child.wait().context("Waiting for gzip -dc")?.success() {
        let mut err = String::new(); let _ = stderr.read_to_string(&mut err);
        bail!("gzip -dc failed: {}", err.trim());
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct MapterhornElevationSource { cache_root: PathBuf, online_enabled: bool }

impl MapterhornElevationSource {
    pub fn new(cache_root: impl Into<PathBuf>) -> Self { Self { cache_root: cache_root.into(), online_enabled: false } }

    pub fn from_workspace_default() -> Self {
        let online = std::env::var("CLUESURF_MAPTERHORN_ONLINE").map(|v| v.trim() == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false);
        let root = std::env::var("CLUESURF_MAPTERHORN_CACHE").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(MAPTERHORN_CACHE_SUBDIR));
        Self { cache_root: root, online_enabled: online }
    }

    pub fn with_online_streaming(mut self, enabled: bool) -> Self { self.online_enabled = enabled; self }
    pub fn cache_root(&self) -> &Path { &self.cache_root }
    pub fn is_online_enabled(&self) -> bool { self.online_enabled }
    pub fn cached_archive_path(&self, archive_name: &str) -> PathBuf { self.cache_root.join(format!("{archive_name}.pmtiles")) }
    pub fn cached_tile_path(&self, z: u8, x: u32, y: u32, ext: &str) -> PathBuf { self.cache_root.join("tiles").join(z.to_string()).join(x.to_string()).join(format!("{y}.{ext}")) }

    pub fn read_archive_header(&self, archive_name: &str) -> Result<Option<PmTilesHeader>> {
        let local_path = self.cached_archive_path(archive_name);
        if local_path.is_file() {
            let mut file = File::open(&local_path).with_context(|| format!("Opening local PMTiles archive {}", local_path.display()))?;
            let mut buf = [0u8; PMTILES_V3_HEADER_LEN]; file.read_exact(&mut buf)?;
            return Ok(Some(PmTilesHeader::parse(&buf)?));
        }
        if !self.online_enabled { return Ok(None); }
        let url = format!("{MAPTERHORN_TERRAIN_BASE_URL}/{archive_name}.pmtiles");
        Ok(Some(PmTilesHeader::parse(&fetch_http_range(&url, 0, (PMTILES_V3_HEADER_LEN - 1) as u64)?)?))
    }

    pub fn fetch_tile_bytes(&self, z: u8, x: u32, y: u32) -> Result<Option<Vec<u8>>> {
        for ext in ["png", "webp"] {
            let p = self.cached_tile_path(z, x, y, ext);
            if p.is_file() { return Ok(Some(std::fs::read(&p).with_context(|| format!("Reading cached DEM tile {}", p.display()))?)); }
        }
        let (archive_name, archive_url) = route_mapterhorn_dem_archive(z, x, y);
        let tile_id = zxy_to_tile_id(z, x, y);
        let local_archive = self.cached_archive_path(&archive_name);
        if local_archive.is_file() {
            let mut file = File::open(&local_archive).with_context(|| format!("Opening PMTiles archive {}", local_archive.display()))?;
            let header = PmTilesHeader::parse(&read_exact_at(&mut file, 0, PMTILES_V3_HEADER_LEN)?)?;
            return walk_pmtiles_tile(&header, tile_id, None, |off, len| read_exact_at(&mut file, off, len));
        }
        if !self.online_enabled { return Ok(None); }
        let initial = fetch_http_range(&archive_url, 0, 16_383)?;
        let header = PmTilesHeader::parse(&initial)?;
        walk_pmtiles_tile(&header, tile_id, Some(&initial), |off, len| fetch_http_range(&archive_url, off, off + len as u64 - 1))
    }

    pub fn load_dem_tile(&self, z: u8, x: u32, y: u32) -> Result<Option<DecodedDemTile>> {
        let Some(raw) = self.fetch_tile_bytes(z, x, y)? else { return Ok(None); };
        Ok(Some(decode_terrarium_image_bytes(&raw, z, x, y)?))
    }

    pub fn sample_blended_elevation_meters(&self, lat_deg: f64, lon_deg: f64, zoom: u8, fallback_meters: f32, dist_meters: f32) -> f32 {
        let (tx, ty, u, v) = lat_lon_to_tile_uv(lat_deg, lon_deg, zoom);
        match self.load_dem_tile(zoom, tx, ty) {
            Ok(Some(tile)) => blend_dem_seam(tile.sample_bilinear(u, v), fallback_meters, dist_meters, MAPTERHORN_DEFAULT_SEAM_OVERLAP_METERS),
            _ => fallback_meters,
        }
    }

    pub fn viewport_attributions(&self, lat_deg: f64, lon_deg: f64, zoom: u8) -> Vec<ViewportAttribution> { resolve_viewport_attributions(lat_deg, lon_deg, lat_deg, lon_deg, zoom) }
    pub fn viewport_attribution_summary(&self, lat_deg: f64, lon_deg: f64, zoom: u8) -> String { viewport_attribution_summary(lat_deg, lon_deg, zoom) }
}

pub fn decode_terrarium_image_bytes(bytes: &[u8], zoom: u8, tile_x: u32, tile_y: u32) -> Result<DecodedDemTile> {
    let img = image::load_from_memory(bytes).context("Decoding Terrarium RGB DEM tile image bytes")?.to_rgb8();
    let (width, height) = img.dimensions();
    let elevations_meters = img.pixels().map(|p| decode_terrarium_rgb(p[0], p[1], p[2])).collect();
    Ok(DecodedDemTile { width, height, zoom, tile_x, tile_y, elevations_meters })
}

fn read_exact_at(file: &mut File, offset: u64, length: usize) -> Result<Vec<u8>> {
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; length]; file.read_exact(&mut buf)?; Ok(buf)
}

fn fetch_http_range(url: &str, start: u64, end_inclusive: u64) -> Result<Vec<u8>> {
    let range = format!("{start}-{end_inclusive}");
    let out = Command::new("curl").args(["-fsSL", "--max-time", "15", "-r", &range, url])
        .output().with_context(|| format!("Executing HTTP Range request to {url}"))?;
    if !out.status.success() { bail!("HTTP Range fetch failed for {url} ({range}): {}", String::from_utf8_lossy(&out.stderr).trim()); }
    Ok(out.stdout)
}

fn walk_pmtiles_tile<F: FnMut(u64, usize) -> Result<Vec<u8>>>(
    header: &PmTilesHeader, tile_id: u64, initial_chunk: Option<&[u8]>, mut read_range: F,
) -> Result<Option<Vec<u8>>> {
    let (mut dir_offset, mut dir_length) = (header.root_dir_offset, header.root_dir_length as usize);
    for depth in 0..4 {
        let dir_bytes = match (depth, initial_chunk) {
            (0, Some(buf)) if (dir_offset as usize + dir_length) <= buf.len() => buf[dir_offset as usize..dir_offset as usize + dir_length].to_vec(),
            _ => read_range(dir_offset, dir_length)?,
        };
        let entries = decode_pmtiles_directory_compressed(&dir_bytes, header.internal_compression)?;
        let Some(entry) = find_tile_entry(&entries, tile_id) else { return Ok(None); };
        if entry.run_length > 0 {
            let abs_off = header.tile_data_offset.checked_add(entry.offset).ok_or_else(|| anyhow!("PMTiles tile data offset overflow"))?;
            let raw = read_range(abs_off, entry.length as usize)?;
            return Ok(Some(match header.tile_compression {
                PmTilesCompression::None | PmTilesCompression::Unknown => raw,
                PmTilesCompression::Gzip => inflate_gzip(&raw)?,
                other => bail!("Unsupported PMTiles tile compression {:?}", other),
            }));
        }
        dir_offset = header.leaf_dirs_offset.checked_add(entry.offset).ok_or_else(|| anyhow!("PMTiles leaf directory offset overflow"))?;
        dir_length = entry.length as usize;
    }
    bail!("PMTiles leaf directory depth exceeded maximum (4)")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_crc32_ieee(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &byte in bytes {
            crc ^= byte as u32;
            for _ in 0..8 { crc = (crc >> 1) ^ (0xedb8_8320u32 & (crc & 1).wrapping_neg()); }
        }
        !crc
    }

    fn test_gzip_stored_block(raw: &[u8]) -> Vec<u8> {
        let len = raw.len() as u16;
        let mut gz = vec![0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0x00, 0xff, 0x01];
        gz.extend_from_slice(&len.to_le_bytes()); gz.extend_from_slice(&(!len).to_le_bytes());
        gz.extend_from_slice(raw); gz.extend_from_slice(&test_crc32_ieee(raw).to_le_bytes());
        gz.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        gz
    }

    fn test_gzip_dynamic(raw: &[u8]) -> Vec<u8> {
        let mut child = Command::new("gzip").arg("-c").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("spawn gzip");
        child.stdin.as_mut().unwrap().write_all(raw).expect("write gzip stdin");
        let output = child.wait_with_output().expect("read gzip output");
        assert!(output.status.success());
        output.stdout
    }

    #[test]
    fn pmtiles_v3_header_127_byte_round_trip() {
        let header = PmTilesHeader {
            spec_version: 3, root_dir_offset: 127, root_dir_length: 4096,
            json_metadata_offset: 4223, json_metadata_length: 512, leaf_dirs_offset: 4735, leaf_dirs_length: 8192,
            tile_data_offset: 12927, tile_data_length: 1_048_576, addressed_tiles_count: 1024, tile_entries_count: 900,
            tile_contents_count: 850, clustered: true, internal_compression: PmTilesCompression::Gzip,
            tile_compression: PmTilesCompression::None, tile_type: PmTilesTileType::Webp,
            min_zoom: 13, max_zoom: 17, min_lon: -123.75, min_lat: 40.9798981, max_lon: -118.125, max_lat: 45.0890356,
            center_zoom: 14, center_lon: -122.1949, center_lat: 41.4092,
        };
        let raw = header.encode();
        assert_eq!((raw.len(), &raw[0..7], raw[7]), (PMTILES_V3_HEADER_LEN, b"PMTiles".as_slice(), 3));
        let parsed = PmTilesHeader::parse(&raw).expect("parse 127-byte header");
        assert_eq!((parsed.tile_data_offset, parsed.tile_type, parsed.internal_compression), (12927, PmTilesTileType::Webp, PmTilesCompression::Gzip));
        assert!((parsed.center_lat - 41.4092).abs() < 1e-6 && (parsed.center_lon - (-122.1949)).abs() < 1e-6);
    }

    #[test]
    fn pmtiles_directory_varint_decoding_and_hilbert_lookup() {
        let entries = vec![
            PmTilesDirEntry { tile_id: 0, offset: 0, length: 512, run_length: 1 },
            PmTilesDirEntry { tile_id: 1, offset: 512, length: 1024, run_length: 2 },
            PmTilesDirEntry { tile_id: 5, offset: 4096, length: 768, run_length: 1 },
            PmTilesDirEntry { tile_id: 21, offset: 0, length: 256, run_length: 0 },
        ];
        let decoded = decode_pmtiles_directory(&encode_pmtiles_directory(&entries)).expect("decode directory");
        assert_eq!(decoded, entries);
        assert_eq!((find_tile_entry(&decoded, 0), find_tile_entry(&decoded, 2), find_tile_entry(&decoded, 3), find_tile_entry(&decoded, 5)),
                   (Some(entries[0]), Some(entries[1]), None, Some(entries[2])));
        let leaf = find_tile_entry(&decoded, 42).expect("leaf match");
        assert!(leaf.is_leaf() && leaf.tile_id == 21);
    }

    #[test]
    fn hilbert_curve_bijection_and_adjacency() {
        assert_eq!((zxy_to_tile_id(0, 0, 0), zxy_to_tile_id(1, 0, 0), zxy_to_tile_id(1, 1, 0)), (0, 1, 4));
        let mut coords = vec![(0u32, 0u32); 16];
        for x in 0..4u32 {
            for y in 0..4u32 {
                let id = zxy_to_tile_id(2, x, y);
                assert!((5..=20).contains(&id) && tile_id_to_zxy(id) == (2, x, y));
                coords[(id - 5) as usize] = (x, y);
            }
        }
        for i in 1..coords.len() { assert_eq!(coords[i].0.abs_diff(coords[i - 1].0) + coords[i].1.abs_diff(coords[i - 1].1), 1); }
        assert_eq!(tile_id_to_zxy(zxy_to_tile_id(14, 2630, 6118)), (14, 2630, 6118));
    }

    #[test]
    fn mount_shasta_z14_routing_terrarium_seam_and_attribution() {
        let (x, y) = lat_lon_to_tile(41.4092, -122.1949, 14);
        assert_eq!((x, y), (2630, 6118));
        assert_eq!((route_mapterhorn_dem_archive(14, x, y).0.as_str(), route_mapterhorn_dem_archive(12, x >> 2, y >> 2).0.as_str()), ("6-10-23", "planet"));
        let (mx, my) = lat_lon_to_tile(45.9763, 7.6586, 14);
        assert_eq!(route_mapterhorn_imagery_archive_2d_only(14, mx, my).0, "7-66-45");
        for s in [-86.25f32, 0.0, 1234.567, 4322.125, 8848.86] {
            let (r, g, b) = encode_terrarium_rgb(s);
            assert!((decode_terrarium_rgb(r, g, b) - s).abs() < 0.004);
        }
        assert!((zoom_adaptive_elevation_step_meters(14) - 0.125).abs() < 1e-6);
        assert!((quantize_elevation_for_zoom(4322.37, 14) - 4322.375).abs() < 1e-6);
        assert!((blend_dem_seam(1420.0, 1400.0, 75.0, 150.0) - 1410.0).abs() < 1e-4);
        assert!(!is_source_commercially_clean("CC-BY-NC") && is_source_commercially_clean("PUBLIC-DOMAIN"));
        let summary = viewport_attribution_summary(41.4092, -122.1949, 14);
        assert!(summary.contains("USGS 3DEP 1m") && summary.contains("Copernicus WorldDEM-30"));
    }

    #[test]
    fn gzip_stored_block_and_local_pmtiles_archive_read_end_to_end() {
        let mut png_bytes = Vec::new();
        let (r, g, b) = encode_terrarium_rgb(4322.0);
        image::RgbImage::from_pixel(2, 2, image::Rgb([r, g, b]))
            .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png).expect("encode png");
        let dir_bytes = encode_pmtiles_directory(&[PmTilesDirEntry { tile_id: zxy_to_tile_id(14, 2630, 6118), offset: 0, length: png_bytes.len() as u32, run_length: 1 }]);
        let gz_dir = test_gzip_stored_block(&dir_bytes);
        assert_eq!(inflate_gzip(&gz_dir).expect("inflate gzip stored block"), dir_bytes);

        let root_dir_offset = PMTILES_V3_HEADER_LEN as u64;
        let tile_data_offset = root_dir_offset + gz_dir.len() as u64;
        let header = PmTilesHeader {
            spec_version: 3, root_dir_offset, root_dir_length: gz_dir.len() as u64,
            json_metadata_offset: tile_data_offset, json_metadata_length: 0, leaf_dirs_offset: tile_data_offset, leaf_dirs_length: 0,
            tile_data_offset, tile_data_length: png_bytes.len() as u64, addressed_tiles_count: 1, tile_entries_count: 1, tile_contents_count: 1,
            clustered: true, internal_compression: PmTilesCompression::Gzip, tile_compression: PmTilesCompression::None, tile_type: PmTilesTileType::Png,
            min_zoom: 14, max_zoom: 14, min_lon: -123.75, min_lat: 40.97, max_lon: -118.125, max_lat: 45.08, center_zoom: 14, center_lon: -122.1949, center_lat: 41.4092,
        };
        let mut archive_bytes = header.encode().to_vec();
        archive_bytes.extend_from_slice(&gz_dir); archive_bytes.extend_from_slice(&png_bytes);
        let tmp_dir = std::env::temp_dir().join(format!("cluesurf-pmtiles-test-{}", std::process::id()));
        std::fs::create_dir_all(&tmp_dir).expect("create temp test dir");
        let archive_path = tmp_dir.join("6-10-23.pmtiles");
        std::fs::write(&archive_path, &archive_bytes).expect("write test archive");
        let blended = MapterhornElevationSource::new(&tmp_dir).sample_blended_elevation_meters(41.4092, -122.1949, 14, 1400.0, 150.0);
        assert!((blended - 4322.0).abs() < 0.01, "expected 4322.0 m, got {blended}");
        let _ = std::fs::remove_file(&archive_path); let _ = std::fs::remove_dir(&tmp_dir);
    }

    #[test]
    fn gzip_dynamic_huffman_directory_round_trip() {
        let mut entries = Vec::new();
        let mut offset = 0u64;
        for i in 0..96u64 {
            let length = 512 + ((i * 73) % 4096) as u32;
            entries.push(PmTilesDirEntry { tile_id: 21 + i * 3, offset, length, run_length: if i % 7 == 0 { 2 } else { 1 } });
            offset += length as u64;
        }
        let decoded = decode_pmtiles_directory_compressed(&test_gzip_dynamic(&encode_pmtiles_directory(&entries)), PmTilesCompression::Gzip).expect("inflate dynamic gzip");
        assert_eq!(decoded, entries);
    }
}
