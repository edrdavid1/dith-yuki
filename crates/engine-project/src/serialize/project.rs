//! `.dyproj` save / open orchestration (zip + migrate + remap + pixels + assets).

use crate::document::Document;
use crate::filter::{DitherModeV2, FilterParams};
use crate::layer::LayerNode;
use crate::serialize::assets::{
    content_hash, cube_lut_basename, cube_lut_zip_entry, luts_cache_dir, materialize_cube_lut,
    materialize_threshold_map, parse_cube_basename, parse_threshold_basename,
    threshold_map_basename, threshold_map_zip_entry, threshold_maps_cache_dir,
};
use crate::serialize::document_dto::{DocumentFile, LayerNodeFile};
use crate::serialize::id_remap::remap_document_file;
use crate::serialize::limits::{
    ArchiveLimits, MAX_EXT_TOTAL_BYTES, MAX_FILTERS_PER_LAYER, MAX_LAYERS,
};
use crate::serialize::manifest::{
    check_open_gate, normalize_manifest_value, verify_manifest_files,
};
use crate::serialize::migrate::{migrate_dyproj, ArchiveKind, ProjectError};
use crate::serialize::pixels::{count_raster_layers, decode_png_to_f32, soft_size_warning};
use crate::serialize::sanitize::sanitize_display_string_or;
use crate::serialize::secure_json::{parse_value, MAX_JSON_DEPTH};
use crate::serialize::secure_zip::{ExpectedKind, SecureZipArchive};
use crate::serialize::size_gate::{validate_document_size, DocumentSizeGate};
use crate::types::{DocumentId, LayerId};
use engine_tiles::decompose::decompose_image_to_tiles;
use engine_tiles::TileCache;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Result of saving a project to zip bytes.
#[derive(Debug)]
pub struct SaveProjectResult {
    pub zip_bytes: Vec<u8>,
    /// True when estimated uncompressed raster payload ≥ soft warn threshold.
    pub size_warning: bool,
}

/// Result of opening a project (staging complete — caller swaps into AppState).
#[derive(Debug)]
pub struct OpenProjectResult {
    pub document: Document,
    /// File-local layer id → remapped runtime LayerId (for debugging).
    pub layer_remap: HashMap<LayerId, LayerId>,
    /// True when the format migrate ladder ran at least one step (Phase 2).
    pub migrated: bool,
    /// When set, viewing is allowed but Save / Save As must be refused.
    pub read_only: Option<crate::serialize::manifest::ReadOnlyReason>,
    /// Soft estimate: uncompressed raster payload ≥ soft warn threshold.
    pub size_warning: bool,
}

/// Collect CustomPng user/synthetic paths from a live document and return
/// basename → PNG bytes to embed (deduped by content hash).
pub type CustomPngEmbedMaps = (HashMap<String, Vec<u8>>, HashMap<String, String>);

/// Collect CustomPng embeds for Save / journal (basename → PNG bytes).
pub fn collect_custom_png_embeds(
    doc: &Document,
    read_png: &mut dyn FnMut(&str) -> Result<Vec<u8>, ProjectError>,
) -> Result<CustomPngEmbedMaps, ProjectError> {
    // path_in_doc → basename
    let mut path_to_basename: HashMap<String, String> = HashMap::new();
    let mut embeds: HashMap<String, Vec<u8>> = HashMap::new();

    fn walk(
        nodes: &[LayerNode],
        read_png: &mut dyn FnMut(&str) -> Result<Vec<u8>, ProjectError>,
        path_to_basename: &mut HashMap<String, String>,
        embeds: &mut HashMap<String, Vec<u8>>,
    ) -> Result<(), ProjectError> {
        for node in nodes {
            match node {
                LayerNode::Leaf(layer) => {
                    for filter in &layer.filters {
                        if let FilterParams::DitherV2(p) = &filter.params {
                            if let DitherModeV2::CustomPng { path } = &p.mode {
                                if path_to_basename.contains_key(path) {
                                    continue;
                                }
                                let bytes = read_threshold_png_for_save(path, read_png)?;
                                let basename = threshold_map_basename(&bytes);
                                embeds.insert(basename.clone(), bytes);
                                path_to_basename.insert(path.clone(), basename);
                            }
                        }
                    }
                }
                LayerNode::Group(g) => {
                    walk(&g.children, read_png, path_to_basename, embeds)?;
                }
            }
        }
        Ok(())
    }

    walk(&doc.root, read_png, &mut path_to_basename, &mut embeds)?;
    Ok((embeds, path_to_basename))
}

/// Collect CubeLut embeds for Save (basename → `.cube` bytes).
pub type CubeLutEmbedMaps = (HashMap<String, Vec<u8>>, HashMap<String, String>);

/// Collect CubeLut embeds for Save (basename → cube bytes).
pub fn collect_cube_lut_embeds(
    doc: &Document,
    read_cube: &mut dyn FnMut(&str) -> Result<Vec<u8>, ProjectError>,
) -> Result<CubeLutEmbedMaps, ProjectError> {
    let mut path_to_basename: HashMap<String, String> = HashMap::new();
    let mut embeds: HashMap<String, Vec<u8>> = HashMap::new();

    fn walk(
        nodes: &[LayerNode],
        read_cube: &mut dyn FnMut(&str) -> Result<Vec<u8>, ProjectError>,
        path_to_basename: &mut HashMap<String, String>,
        embeds: &mut HashMap<String, Vec<u8>>,
    ) -> Result<(), ProjectError> {
        for node in nodes {
            match node {
                LayerNode::Leaf(layer) => {
                    for filter in &layer.filters {
                        if let FilterParams::CubeLut { path, .. } = &filter.params {
                            if path.is_empty() || path_to_basename.contains_key(path) {
                                continue;
                            }
                            let bytes = read_cube_file_for_save(path, read_cube)?;
                            let basename = cube_lut_basename(&bytes);
                            embeds.insert(basename.clone(), bytes);
                            path_to_basename.insert(path.clone(), basename);
                        }
                    }
                }
                LayerNode::Group(g) => {
                    walk(&g.children, read_cube, path_to_basename, embeds)?;
                }
            }
        }
        Ok(())
    }

    walk(&doc.root, read_cube, &mut path_to_basename, &mut embeds)?;
    Ok((embeds, path_to_basename))
}

/// Read threshold PNG for save: filesystem path, or content-addressed cache if
/// the document still holds a `{hash}.png` basename.
pub(crate) fn read_threshold_png_for_save(
    path: &str,
    read_png: &mut dyn FnMut(&str) -> Result<Vec<u8>, ProjectError>,
) -> Result<Vec<u8>, ProjectError> {
    match read_png(path) {
        Ok(bytes) => Ok(bytes),
        Err(first_err) => {
            // Basename-only (or missing user file): try shared asset cache.
            if let Ok(stem) = parse_threshold_basename(
                Path::new(path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(path),
            ) {
                if let Ok(cache_dir) = threshold_maps_cache_dir() {
                    let cached = cache_dir.join(format!("{stem}.png"));
                    if cached.exists() {
                        return fs::read(&cached).map_err(|e| ProjectError::Io(e.to_string()));
                    }
                }
            }
            Err(first_err)
        }
    }
}

/// Read cube LUT for save: filesystem path, or content-addressed cache if the
/// document still holds a `{hash}.cube` basename.
pub(crate) fn read_cube_file_for_save(
    path: &str,
    read_cube: &mut dyn FnMut(&str) -> Result<Vec<u8>, ProjectError>,
) -> Result<Vec<u8>, ProjectError> {
    match read_cube(path) {
        Ok(bytes) => Ok(bytes),
        Err(first_err) => {
            if let Ok(stem) = parse_cube_basename(
                Path::new(path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(path),
            ) {
                if let Ok(cache_dir) = luts_cache_dir() {
                    let cached = cache_dir.join(format!("{stem}.cube"));
                    if cached.exists() {
                        return fs::read(&cached).map_err(|e| ProjectError::Io(e.to_string()));
                    }
                }
            }
            Err(first_err)
        }
    }
}

pub(crate) fn rewrite_custom_png_paths(
    nodes: &mut [LayerNode],
    path_to_basename: &HashMap<String, String>,
) {
    for node in nodes {
        match node {
            LayerNode::Leaf(layer) => {
                for filter in &mut layer.filters {
                    if let FilterParams::DitherV2(p) = &mut filter.params {
                        if let DitherModeV2::CustomPng { path } = &mut p.mode {
                            if let Some(b) = path_to_basename.get(path) {
                                *path = b.clone();
                            }
                        }
                    }
                }
            }
            LayerNode::Group(g) => rewrite_custom_png_paths(&mut g.children, path_to_basename),
        }
    }
}

pub(crate) fn rewrite_cube_lut_paths(
    nodes: &mut [LayerNode],
    path_to_basename: &HashMap<String, String>,
) {
    for node in nodes {
        match node {
            LayerNode::Leaf(layer) => {
                for filter in &mut layer.filters {
                    if let FilterParams::CubeLut { path, .. } = &mut filter.params {
                        if let Some(b) = path_to_basename.get(path) {
                            *path = b.clone();
                        }
                    }
                }
            }
            LayerNode::Group(g) => rewrite_cube_lut_paths(&mut g.children, path_to_basename),
        }
    }
}

fn rewrite_custom_png_to_synthetic(
    nodes: &mut [LayerNode],
    basename_to_path: &HashMap<String, PathBuf>,
) -> Result<(), ProjectError> {
    for node in nodes {
        match node {
            LayerNode::Leaf(layer) => {
                for filter in &mut layer.filters {
                    if let FilterParams::DitherV2(p) = &mut filter.params {
                        if let DitherModeV2::CustomPng { path } = &mut p.mode {
                            let key = Path::new(path.as_str())
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| path.clone());
                            let Some(synth) = basename_to_path.get(&key) else {
                                return Err(ProjectError::UnresolvedCustomPng(path.clone()));
                            };
                            *path = synth.to_string_lossy().into_owned();
                        }
                    }
                }
            }
            LayerNode::Group(g) => {
                rewrite_custom_png_to_synthetic(&mut g.children, basename_to_path)?;
            }
        }
    }
    Ok(())
}

fn rewrite_cube_lut_to_synthetic(
    nodes: &mut [LayerNode],
    basename_to_path: &HashMap<String, PathBuf>,
) -> Result<(), ProjectError> {
    for node in nodes {
        match node {
            LayerNode::Leaf(layer) => {
                for filter in &mut layer.filters {
                    if let FilterParams::CubeLut { path, .. } = &mut filter.params {
                        if path.is_empty() {
                            continue;
                        }
                        let key = Path::new(path.as_str())
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.clone());
                        let Some(synth) = basename_to_path.get(&key) else {
                            return Err(ProjectError::UnresolvedCubeLut(path.clone()));
                        };
                        *path = synth.to_string_lossy().into_owned();
                    }
                }
            }
            LayerNode::Group(g) => {
                rewrite_cube_lut_to_synthetic(&mut g.children, basename_to_path)?;
            }
        }
    }
    Ok(())
}

/// Serialize a live document + TileCache Raw tiles into `.dyproj` zip bytes.
pub fn save_project_to_bytes(
    doc: &Document,
    cache: &TileCache,
    app_version: &str,
    read_threshold_png: impl FnMut(&str) -> Result<Vec<u8>, ProjectError>,
) -> Result<SaveProjectResult, ProjectError> {
    crate::serialize::share::write_project_to_bytes(
        doc,
        cache,
        app_version,
        read_threshold_png,
        &crate::serialize::share::ProjectWriteOptions::normal(),
    )
}

/// Write zip bytes to a filesystem path.
pub fn save_project_to_path(
    path: &Path,
    doc: &Document,
    cache: &TileCache,
    app_version: &str,
    read_threshold_png: impl FnMut(&str) -> Result<Vec<u8>, ProjectError>,
) -> Result<SaveProjectResult, ProjectError> {
    let result = save_project_to_bytes(doc, cache, app_version, read_threshold_png)?;
    engine_io::atomic_write(path, &result.zip_bytes)
        .map_err(|e| ProjectError::Io(e.to_string()))?;
    Ok(result)
}

/// Peek document width/height from a `.dyproj` without decoding pixel buffers.
///
/// Order: `manifest.json` → `document.json` top-level fields → PNG IHDR prefix
/// (`composite.png`, then first `layers/*.png`). ZIP bombs are still refused by
/// [`SecureZipArchive`] entry/total budgets.
pub fn peek_dyproj_dimensions(zip_bytes: &[u8]) -> Result<(u32, u32), ProjectError> {
    let mut reader =
        SecureZipArchive::open(zip_bytes, ExpectedKind::Dyproj, ArchiveLimits::dyproj())?;
    peek_dimensions_from_reader(&mut reader)
}

fn peek_dimensions_from_reader(
    reader: &mut SecureZipArchive,
) -> Result<(u32, u32), ProjectError> {
    let manifest_bytes = reader.read_entry("manifest.json")?;
    let manifest_value = parse_value(&manifest_bytes, MAX_JSON_DEPTH)?;
    let manifest = normalize_manifest_value(manifest_value)?;

    if manifest.kind != ArchiveKind::Dyproj {
        return Err(ProjectError::KindMismatch {
            expected: "dyproj".into(),
            found: manifest.kind.as_str().to_string(),
        });
    }
    let _gate = check_open_gate(&manifest)?;

    if let (Some(w), Some(h)) = (manifest.document.width, manifest.document.height) {
        return Ok((w, h));
    }

    // Legacy / stripped manifests: read document.json fields only (no layer PNG).
    if let Ok(doc_bytes) = reader.read_entry("document.json") {
        if let Ok(doc_value) = parse_value(&doc_bytes, MAX_JSON_DEPTH) {
            if let Some(obj) = doc_value.as_object() {
                let w = obj.get("width").and_then(|v| v.as_u64());
                let h = obj.get("height").and_then(|v| v.as_u64());
                if let (Some(w), Some(h)) = (w, h) {
                    if w <= u64::from(u32::MAX) && h <= u64::from(u32::MAX) {
                        return Ok((w as u32, h as u32));
                    }
                }
            }
        }
    }

    // Last resort: PNG IHDR only (≤64 decompressed bytes — no pixel buffers).
    if let Ok(prefix) = reader.read_entry_prefix("composite.png", 64) {
        if let Some(dims) = parse_png_ihdr_dimensions(&prefix) {
            return Ok(dims);
        }
    }
    for name in reader.layer_png_names() {
        if let Ok(prefix) = reader.read_entry_prefix(&name, 64) {
            if let Some(dims) = parse_png_ihdr_dimensions(&prefix) {
                return Ok(dims);
            }
        }
    }

    Err(ProjectError::InvalidArchive(
        "could not determine document dimensions from manifest, document.json, or PNG headers"
            .into(),
    ))
}

/// Parse width/height from a PNG IHDR prefix (no full decode).
fn parse_png_ihdr_dimensions(prefix: &[u8]) -> Option<(u32, u32)> {
    // signature(8) + len(4) + "IHDR"(4) + width(4) + height(4) = 24
    if prefix.len() < 24 {
        return None;
    }
    if &prefix[0..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    if &prefix[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(prefix[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(prefix[20..24].try_into().ok()?);
    Some((width, height))
}

/// Open a `.dyproj` from bytes into a staging document + Raw tiles in `staging_cache`.
///
/// Uses [`DocumentSizeGate::product_max`] (32 768²). Prefer
/// [`open_project_from_bytes_with_limits`] from the app so device RAM caps apply
/// **before** layer PNG decode.
///
/// On success, `staging_cache` holds the new Raw tiles. Caller should swap
/// `document_handle` and adopt the cache entries (or use a dedicated staging cache
/// then migrate keys). On failure, staging cache may contain partial tiles — caller
/// should discard them.
pub fn open_project_from_bytes(
    zip_bytes: &[u8],
    staging_cache: &TileCache,
    runtime_doc_id: DocumentId,
) -> Result<OpenProjectResult, ProjectError> {
    open_project_from_bytes_with_limits(
        zip_bytes,
        staging_cache,
        runtime_doc_id,
        DocumentSizeGate::product_max(),
    )
}

/// Like [`open_project_from_bytes`], but refuses oversized documents before any
/// tile / f32 pixel allocation.
pub fn open_project_from_bytes_with_limits(
    zip_bytes: &[u8],
    staging_cache: &TileCache,
    runtime_doc_id: DocumentId,
    limits: DocumentSizeGate,
) -> Result<OpenProjectResult, ProjectError> {
    let mut reader =
        SecureZipArchive::open(zip_bytes, ExpectedKind::Dyproj, ArchiveLimits::dyproj())?;

    // Size gate BEFORE reading layer PNGs / verifying the full `files` map.
    let (peek_w, peek_h) = peek_dimensions_from_reader(&mut reader)?;
    validate_document_size(peek_w, peek_h, limits)?;

    // Re-open: peek consumed part of the uncompressed budget / zip cursor state.
    let mut reader =
        SecureZipArchive::open(zip_bytes, ExpectedKind::Dyproj, ArchiveLimits::dyproj())?;

    let manifest_bytes = reader.read_entry("manifest.json")?;
    let manifest_value = parse_value(&manifest_bytes, MAX_JSON_DEPTH)?;
    let manifest = normalize_manifest_value(manifest_value)?;

    if manifest.kind != ArchiveKind::Dyproj {
        return Err(ProjectError::KindMismatch {
            expected: "dyproj".into(),
            found: manifest.kind.as_str().to_string(),
        });
    }
    let gate = check_open_gate(&manifest)?;

    // When `manifest.files` is present, read+verify each listed entry once and reuse.
    // `composite.png` / `thumbnail.png` are preview caches (Phase 5): hash/size
    // failures must not refuse the load — next Save regenerates them.
    let mut verified: HashMap<String, Vec<u8>> = HashMap::new();
    if !manifest.files.is_empty() {
        let mut strict: crate::serialize::manifest::ManifestFiles = Default::default();
        let mut preview_paths: Vec<String> = Vec::new();
        for (path, meta) in &manifest.files {
            if is_preview_cache_entry(path) {
                preview_paths.push(path.clone());
            } else {
                strict.insert(path.clone(), meta.clone());
            }
        }
        verify_manifest_files(&strict, &mut |path| {
            let bytes = reader
                .read_entry(path)
                .map_err(|e| ProjectError::Corrupt(format!("{path}: {e}")))?;
            verified.insert(path.to_string(), bytes.clone());
            Ok(bytes)
        })?;
        for path in preview_paths {
            match reader.read_entry(&path) {
                Ok(bytes) => {
                    // Best-effort: keep bytes for any later consumer; ignore
                    // integrity mismatch (cache will be rewritten on save).
                    let _ = manifest.files.get(&path);
                    verified.insert(path, bytes);
                }
                Err(e) => {
                    log::warn!("preview cache {path} unreadable on open (ignored): {e}");
                }
            }
        }
    }

    let doc_bytes = if let Some(b) = verified.get("document.json") {
        b.clone()
    } else {
        reader
            .read_entry("document.json")
            .map_err(|e| ProjectError::MissingEntry(format!("document.json: {e}")))?
    };
    let doc_value = parse_value(&doc_bytes, MAX_JSON_DEPTH)?;
    let (doc_value, migrated) = migrate_dyproj(manifest.format_version, doc_value)?;
    let mut file: DocumentFile = serde_json::from_value(doc_value)
        .map_err(|e| ProjectError::InvalidArchive(e.to_string()))?;
    file.finalize_gamedev_migration();
    sanitize_document_file_strings(&mut file);

    // Defense in depth: document.json dims must also pass (mismatch with peek → refuse).
    validate_document_size(file.width, file.height, limits)?;
    validate_document_structure_limits(&file)?;
    // Drop preview caches whose IHDR disagrees with the document (Phase 5).
    discard_mismatched_preview_caches(&mut verified, file.width, file.height);

    let read_cached =
        |reader: &mut SecureZipArchive, path: &str| -> Result<Vec<u8>, ProjectError> {
            if let Some(b) = verified.get(path) {
                return Ok(b.clone());
            }
            reader
                .read_entry(path)
                .map_err(|e| ProjectError::MissingEntry(format!("{path}: {e}")))
        };

    // Materialize threshold maps into the shared content-addressed asset cache.
    let mut basename_to_synth: HashMap<String, PathBuf> = HashMap::new();
    collect_custom_png_basenames_from_file(&file, &mut |basename| {
        let entry = threshold_map_zip_entry(basename);
        let bytes = read_cached(&mut reader, &entry)?;
        let stem = parse_threshold_basename(basename).map_err(|e| {
            ProjectError::InvalidArchive(format!("invalid CustomPng basename '{basename}': {e}"))
        })?;
        let actual = content_hash(&bytes);
        if actual != stem {
            return Err(ProjectError::HashMismatch {
                entry: basename.to_string(),
                actual,
            });
        }
        let path =
            materialize_threshold_map(&bytes).map_err(|e| ProjectError::Io(e.to_string()))?;
        basename_to_synth.insert(basename.to_string(), path);
        Ok(())
    })?;

    // Materialize cube LUTs into the shared content-addressed asset cache.
    let mut cube_basename_to_synth: HashMap<String, PathBuf> = HashMap::new();
    collect_cube_lut_basenames_from_file(&file, &mut |basename| {
        let entry = cube_lut_zip_entry(basename);
        let bytes = read_cached(&mut reader, &entry)?;
        let stem = parse_cube_basename(basename).map_err(|e| {
            ProjectError::InvalidArchive(format!("invalid CubeLut basename '{basename}': {e}"))
        })?;
        let actual = content_hash(&bytes);
        if actual != stem {
            return Err(ProjectError::HashMismatch {
                entry: basename.to_string(),
                actual,
            });
        }
        let path = materialize_cube_lut(&bytes).map_err(|e| ProjectError::Io(e.to_string()))?;
        cube_basename_to_synth.insert(basename.to_string(), path);
        Ok(())
    })?;

    let mut remapped = remap_document_file(&file, runtime_doc_id);
    rewrite_custom_png_to_synthetic(&mut remapped.document.root, &basename_to_synth)?;
    rewrite_cube_lut_to_synthetic(&mut remapped.document.root, &cube_basename_to_synth)?;

    // Decode each raw_asset PNG and decompose under remapped LayerId.
    for (old_layer_id, asset_name) in &remapped.raw_assets {
        let entry = if asset_name.starts_with("layers/") {
            asset_name.clone()
        } else {
            format!("layers/{asset_name}")
        };
        let png = read_cached(&mut reader, &entry)?;
        let (w, h, rgba) = decode_png_to_f32(&png)?;
        let new_id = remapped
            .tables
            .layers
            .get(old_layer_id)
            .copied()
            .ok_or_else(|| {
                ProjectError::InvalidArchive(format!("no remap for layer {old_layer_id}"))
            })?;

        // Prefer document dims; PNG should match doc size per assemble contract.
        let width = remapped.document.width.max(w);
        let height = remapped.document.height.max(h);
        let _ = (width, height); // dims on document already set
        decompose_image_to_tiles(&rgba, w, h, runtime_doc_id.0, new_id.0, staging_cache).map_err(
            |e| ProjectError::Codec(format!("decompose failed for layer {}: {e}", new_id.0)),
        )?;
        // Journal blob identity: opened Raw starts at raw_rev=1 (no re-encode needed
        // when copying the zip layer PNG into `{uuid}.blobs/`).
        remapped.document.set_layer_raw_rev(new_id, 1);
    }

    // Ensure adjustment layers never required PNG (already skipped via raw_assets).

    remapped.document.ext_blobs = {
        let mut blobs = Vec::new();
        let mut total: u64 = 0;
        for name in reader.ext_entry_names() {
            let bytes = read_cached(&mut reader, &name)?;
            total = total.saturating_add(bytes.len() as u64);
            if total > MAX_EXT_TOTAL_BYTES {
                return Err(ProjectError::ExtTooLarge {
                    found: total,
                    max: MAX_EXT_TOTAL_BYTES,
                });
            }
            blobs.push((name, bytes));
        }
        blobs
    };

    let size_warning = soft_size_warning(
        remapped.document.width,
        remapped.document.height,
        count_raster_layers(&remapped.document.root),
    );

    Ok(OpenProjectResult {
        document: remapped.document,
        layer_remap: remapped.tables.layers,
        migrated,
        read_only: gate.read_only,
        size_warning,
    })
}

fn is_preview_cache_entry(path: &str) -> bool {
    path == "composite.png" || path == "thumbnail.png"
}

/// Remove `composite.png` / `thumbnail.png` from the verified cache when IHDR
/// dimensions disagree with `document.json` (treat as stale preview).
fn discard_mismatched_preview_caches(
    verified: &mut HashMap<String, Vec<u8>>,
    doc_width: u32,
    doc_height: u32,
) {
    for key in ["composite.png", "thumbnail.png"] {
        let Some(bytes) = verified.get(key) else {
            continue;
        };
        let Some((w, h)) = parse_png_ihdr_dimensions(bytes) else {
            verified.remove(key);
            log::warn!("preview cache {key}: unreadable IHDR — ignored");
            continue;
        };
        // Thumbnail is a downscale; only composite must match document size.
        // Thumbnail: reject only if sides exceed ABS_MAX / are zero (corrupt).
        if key == "composite.png" && (w != doc_width || h != doc_height) {
            verified.remove(key);
            log::warn!(
                "preview cache composite.png {w}×{h} ≠ document {doc_width}×{doc_height} — ignored"
            );
            continue;
        }
        if key == "thumbnail.png" {
            use crate::serialize::limits::ABS_MAX_DOCUMENT_DIMENSION;
            if w == 0
                || h == 0
                || w > ABS_MAX_DOCUMENT_DIMENSION
                || h > ABS_MAX_DOCUMENT_DIMENSION
            {
                verified.remove(key);
                log::warn!("preview cache thumbnail.png {w}×{h} outside limits — ignored");
            }
        }
    }
}

/// Count non-group layer nodes (leaves, unknown, drill canaries).
fn count_layer_nodes(nodes: &[LayerNodeFile]) -> usize {
    let mut n = 0;
    for node in nodes {
        match node {
            LayerNodeFile::Leaf(_) | LayerNodeFile::Unknown(_) => n += 1,
            #[cfg(feature = "version-drill")]
            LayerNodeFile::CanaryDrill { .. } => n += 1,
            LayerNodeFile::Group(g) => n += count_layer_nodes(&g.children),
        }
    }
    n
}

fn validate_document_structure_limits(file: &DocumentFile) -> Result<(), ProjectError> {
    let layers = count_layer_nodes(&file.root);
    if layers > MAX_LAYERS {
        return Err(ProjectError::TooManyLayers {
            found: layers,
            max: MAX_LAYERS,
        });
    }
    fn walk_filters(nodes: &[LayerNodeFile]) -> Result<(), ProjectError> {
        for node in nodes {
            match node {
                LayerNodeFile::Leaf(layer) => {
                    let n = layer.filters.len();
                    if n > MAX_FILTERS_PER_LAYER {
                        return Err(ProjectError::TooManyFilters {
                            found: n,
                            max: MAX_FILTERS_PER_LAYER,
                        });
                    }
                }
                LayerNodeFile::Group(g) => walk_filters(&g.children)?,
                LayerNodeFile::Unknown(_) => {}
                #[cfg(feature = "version-drill")]
                LayerNodeFile::CanaryDrill { .. } => {}
            }
        }
        Ok(())
    }
    walk_filters(&file.root)
}

/// Open from filesystem path.
pub fn open_project_from_path(
    path: &Path,
    staging_cache: &TileCache,
    runtime_doc_id: DocumentId,
) -> Result<OpenProjectResult, ProjectError> {
    let bytes = fs::read(path).map_err(|e| ProjectError::Io(e.to_string()))?;
    open_project_from_bytes(&bytes, staging_cache, runtime_doc_id)
}

fn collect_custom_png_basenames_from_file(
    file: &DocumentFile,
    visit: &mut dyn FnMut(&str) -> Result<(), ProjectError>,
) -> Result<(), ProjectError> {
    fn walk(
        nodes: &[crate::serialize::document_dto::LayerNodeFile],
        visit: &mut dyn FnMut(&str) -> Result<(), ProjectError>,
    ) -> Result<(), ProjectError> {
        use crate::serialize::document_dto::LayerNodeFile;
        for node in nodes {
            match node {
                LayerNodeFile::Leaf(layer) => {
                    for filter in &layer.filters {
                        if let Ok(FilterParams::DitherV2(p)) =
                            serde_json::from_value::<FilterParams>(filter.params.clone())
                        {
                            if let DitherModeV2::CustomPng { path } = &p.mode {
                                visit(path)?;
                            }
                        }
                    }
                }
                LayerNodeFile::Group(g) => walk(&g.children, visit)?,
                LayerNodeFile::Unknown(_) => {}
                #[cfg(feature = "version-drill")]
                LayerNodeFile::CanaryDrill { .. } => {}
            }
        }
        Ok(())
    }
    walk(&file.root, visit)
}

fn collect_cube_lut_basenames_from_file(
    file: &DocumentFile,
    visit: &mut dyn FnMut(&str) -> Result<(), ProjectError>,
) -> Result<(), ProjectError> {
    fn walk(
        nodes: &[crate::serialize::document_dto::LayerNodeFile],
        visit: &mut dyn FnMut(&str) -> Result<(), ProjectError>,
    ) -> Result<(), ProjectError> {
        use crate::serialize::document_dto::LayerNodeFile;
        for node in nodes {
            match node {
                LayerNodeFile::Leaf(layer) => {
                    for filter in &layer.filters {
                        if let Ok(FilterParams::CubeLut { path, .. }) =
                            serde_json::from_value::<FilterParams>(filter.params.clone())
                        {
                            if !path.is_empty() {
                                visit(&path)?;
                            }
                        }
                    }
                }
                LayerNodeFile::Group(g) => walk(&g.children, visit)?,
                LayerNodeFile::Unknown(_) => {}
                #[cfg(feature = "version-drill")]
                LayerNodeFile::CanaryDrill { .. } => {}
            }
        }
        Ok(())
    }
    walk(&file.root, visit)
}

fn sanitize_document_file_strings(file: &mut DocumentFile) {
    use crate::serialize::document_dto::LayerNodeFile;
    for pal in &mut file.palettes {
        pal.name = sanitize_display_string_or(&pal.name, 256, false, "Palette");
    }
    fn walk(nodes: &mut [LayerNodeFile]) {
        for node in nodes {
            match node {
                LayerNodeFile::Leaf(layer) => {
                    layer.name = sanitize_display_string_or(&layer.name, 256, false, "Layer");
                }
                LayerNodeFile::Group(g) => {
                    g.name = sanitize_display_string_or(&g.name, 256, false, "Group");
                    walk(&mut g.children);
                }
                LayerNodeFile::Unknown(_) => {}
                #[cfg(feature = "version-drill")]
                LayerNodeFile::CanaryDrill { .. } => {}
            }
        }
    }
    walk(&mut file.root);
}

pub(crate) fn chrono_like_now() -> String {
    // Avoid chrono dependency: RFC3339-ish UTC via system time.
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

/// Read a threshold PNG from disk (user or synthetic path) without sandbox —
/// caller is responsible for sandboxing user paths at the IPC boundary.
pub fn read_png_file(path: &str) -> Result<Vec<u8>, ProjectError> {
    fs::read(path).map_err(|e| ProjectError::Io(format!("{path}: {e}")))
}

/// Read a `.cube` LUT from disk (user or synthetic path) without sandbox —
/// caller is responsible for sandboxing user paths at the IPC boundary.
pub fn read_cube_file(path: &str) -> Result<Vec<u8>, ProjectError> {
    fs::read(path).map_err(|e| ProjectError::Io(format!("{path}: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::{DitherParamsV2, FilterInstance, FilterKind};
    use crate::layer::Layer;
    use crate::serialize::archive::{create_zip, ZipArchiveReader};
    use crate::serialize::migrate::Manifest;
    use crate::serialize::pixels::force_drop_raw_tile;
    use crate::types::LayerKind;
    use engine_tiles::decompose::decompose_image_to_tiles;

    #[test]
    fn save_open_round_trip_structure_and_pixels() {
        let w = 32u32;
        let h = 32u32;
        let mut rgba = vec![0.0f32; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            rgba[i * 4] = 0.2;
            rgba[i * 4 + 1] = 0.4;
            rgba[i * 4 + 2] = 0.6;
            rgba[i * 4 + 3] = 1.0;
        }

        let cache = TileCache::new(50_000_000);
        decompose_image_to_tiles(&rgba, w, h, 1, 1, &cache).unwrap();

        let mut doc = Document::new(DocumentId::new(1), w, h);
        let mut layer = Layer::new(LayerId::new(1), LayerKind::Raster, w, h);
        layer.filters.push(FilterInstance::new(
            FilterKind::Dither,
            FilterParams::DitherV2(DitherParamsV2 {
                mode: DitherModeV2::Bayer4x4,
                levels: 4,
                ..DitherParamsV2::default()
            }),
        ));
        doc.root.push(LayerNode::Leaf(layer));

        let saved = save_project_to_bytes(&doc, &cache, "0.1.0", |_| {
            Err(ProjectError::Io("no custom png".into()))
        })
        .unwrap();
        assert!(!saved.size_warning);

        let staging = TileCache::new(50_000_000);
        let opened =
            open_project_from_bytes(&saved.zip_bytes, &staging, DocumentId::new(1)).unwrap();
        assert_eq!(opened.document.width, w);
        assert_eq!(opened.document.height, h);
        assert_eq!(opened.document.root.len(), 1);
        match &opened.document.root[0] {
            LayerNode::Leaf(l) => {
                assert_eq!(l.kind, LayerKind::Raster);
                assert_eq!(l.filters.len(), 1);
                assert!(!l.filters[0].requires_full_row);
                // New layer id (still starts at 1 for single-layer, but filter id is fresh)
                assert_eq!(l.id.0, 1);
                assert_eq!(l.raw_rev, 1, "open materializes Raw at raw_rev=1");
            }
            _ => panic!("expected leaf"),
        }

        // Raw tile present under remapped id
        let new_id = opened.layer_remap[&LayerId::new(1)];
        let key = engine_tiles::TileKey {
            doc: 1,
            layer: new_id.0,
            coord: engine_tiles::TileCoord {
                level: 0,
                x: 0,
                y: 0,
            },
            stage: engine_tiles::CacheStage::Raw,
        };
        assert!(staging.get_entry(key).is_some());
    }

    /// Journal recovery (§4.6 / §9): SecureZip allowlists composite/thumbnail but
    /// does not require them; open only needs document + layers (+ assets).
    #[test]
    fn open_accepts_project_without_composite_or_thumbnail() {
        let w = 16u32;
        let h = 16u32;
        let rgba = vec![0.5f32; (w * h * 4) as usize];
        let cache = TileCache::new(20_000_000);
        decompose_image_to_tiles(&rgba, w, h, 1, 1, &cache).unwrap();
        let mut doc = Document::new(DocumentId::new(1), w, h);
        doc.root.push(LayerNode::Leaf(Layer::new(
            LayerId::new(1),
            LayerKind::Raster,
            w,
            h,
        )));
        let saved = save_project_to_bytes(&doc, &cache, "0.3.0", |_| unreachable!()).unwrap();

        let mut reader = ZipArchiveReader::open(&saved.zip_bytes).unwrap();
        let mimetype = reader.read_entry("mimetype").unwrap();
        let mut manifest_val: serde_json::Value =
            serde_json::from_slice(&reader.read_entry("manifest.json").unwrap()).unwrap();
        // Drop integrity map so missing composite/thumbnail entries are not listed.
        if let Some(obj) = manifest_val.as_object_mut() {
            obj.remove("files");
        }
        let manifest = serde_json::to_vec_pretty(&manifest_val).unwrap();
        let document = reader.read_entry("document.json").unwrap();
        let layer = reader.read_entry("layers/1.png").unwrap();
        assert!(reader.contains("composite.png"));
        assert!(reader.contains("thumbnail.png"));

        let slim = create_zip(&[
            ("mimetype", mimetype.as_slice()),
            ("manifest.json", manifest.as_slice()),
            ("document.json", document.as_slice()),
            ("layers/1.png", layer.as_slice()),
        ])
        .unwrap();

        let staging = TileCache::new(20_000_000);
        let opened = open_project_from_bytes(&slim, &staging, DocumentId::new(7)).unwrap();
        assert_eq!(opened.document.width, w);
        assert_eq!(opened.document.layer_raw_rev(LayerId::new(1)), Some(1));
    }

    #[test]
    fn stage4_save_writes_mimetype_composite_thumbnail_and_files() {
        let w = 16u32;
        let h = 16u32;
        let rgba = vec![1.0f32; (w * h * 4) as usize];
        let cache = TileCache::new(20_000_000);
        decompose_image_to_tiles(&rgba, w, h, 1, 1, &cache).unwrap();
        let mut doc = Document::new(DocumentId::new(1), w, h);
        doc.root.push(LayerNode::Leaf(Layer::new(
            LayerId::new(1),
            LayerKind::Raster,
            w,
            h,
        )));
        let saved = save_project_to_bytes(&doc, &cache, "0.3.0", |_| unreachable!()).unwrap();

        let mut reader = ZipArchiveReader::open(&saved.zip_bytes).unwrap();
        assert_eq!(
            reader.read_entry("mimetype").unwrap(),
            b"application/vnd.dither.project+zip"
        );
        assert!(reader.contains("composite.png"));
        assert!(reader.contains("thumbnail.png"));
        let manifest: serde_json::Value =
            serde_json::from_slice(&reader.read_entry("manifest.json").unwrap()).unwrap();
        let files = manifest["files"].as_object().expect("files map");
        assert!(files.contains_key("document.json"));
        assert!(files.contains_key("composite.png"));
        assert!(files.contains_key("layers/1.png"));

        // Tamper document.json without updating hash → Corrupt.
        let mut doc_bytes = reader.read_entry("document.json").unwrap();
        doc_bytes.push(b' ');
        let composite = reader.read_entry("composite.png").unwrap();
        let thumbnail = reader.read_entry("thumbnail.png").unwrap();
        let layer = reader.read_entry("layers/1.png").unwrap();
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
        let bad = create_zip(&[
            ("manifest.json", manifest_bytes.as_slice()),
            ("document.json", doc_bytes.as_slice()),
            ("composite.png", composite.as_slice()),
            ("thumbnail.png", thumbnail.as_slice()),
            ("layers/1.png", layer.as_slice()),
        ])
        .unwrap();
        let staging = TileCache::new(20_000_000);
        let err = open_project_from_bytes(&bad, &staging, DocumentId::new(1)).unwrap_err();
        assert!(matches!(err, ProjectError::Corrupt(_)), "{err:?}");
    }

    #[test]
    fn custom_png_survives_without_original_user_path() {
        use std::fs;

        let w = 16u32;
        let h = 16u32;
        let rgba = vec![0.3f32; (w * h * 4) as usize];
        let cache = TileCache::new(20_000_000);
        decompose_image_to_tiles(&rgba, w, h, 1, 1, &cache).unwrap();

        // Write a grayscale threshold PNG, then embed via save.
        let mut png_buf = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png_buf, 2, 2);
            encoder.set_color(png::ColorType::Grayscale);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[0, 85, 170, 255]).unwrap();
        }
        let home = dirs::home_dir().expect("home");
        let user_path = home.join(".dither_yuki_test_dyproj").join("thresh.png");
        fs::create_dir_all(user_path.parent().unwrap()).unwrap();
        fs::write(&user_path, &png_buf).unwrap();

        let mut doc = Document::new(DocumentId::new(1), w, h);
        let mut layer = Layer::new(LayerId::new(1), LayerKind::Raster, w, h);
        layer.filters.push(FilterInstance::new(
            FilterKind::Dither,
            FilterParams::DitherV2(DitherParamsV2 {
                mode: DitherModeV2::CustomPng {
                    path: user_path.to_string_lossy().into_owned(),
                },
                levels: 2,
                ..DitherParamsV2::default()
            }),
        ));
        doc.root.push(LayerNode::Leaf(layer));

        let saved = save_project_to_bytes(&doc, &cache, "0.1.0", |p| read_png_file(p)).unwrap();

        // Remove original user file — open must not need it.
        let _ = fs::remove_file(&user_path);

        let staging = TileCache::new(20_000_000);
        let opened =
            open_project_from_bytes(&saved.zip_bytes, &staging, DocumentId::new(1)).unwrap();
        match &opened.document.root[0] {
            LayerNode::Leaf(l) => match &l.filters[0].params {
                FilterParams::DitherV2(p) => match &p.mode {
                    DitherModeV2::CustomPng { path } => {
                        assert!(path.contains("asset-cache"));
                        assert!(path.contains("threshold-maps"));
                        assert!(std::path::Path::new(path).exists());
                        assert!(path.ends_with(".png"));
                    }
                    other => panic!("expected CustomPng, got {other:?}"),
                },
                other => panic!("unexpected {other:?}"),
            },
            _ => panic!("expected leaf"),
        }
    }

    #[test]
    fn cube_lut_survives_without_original_user_path() {
        use crate::serialize::archive::ZipArchiveReader;
        use crate::serialize::assets::cube_lut_basename;
        use std::fs;

        let w = 16u32;
        let h = 16u32;
        let rgba = vec![0.3f32; (w * h * 4) as usize];
        let cache = TileCache::new(20_000_000);
        decompose_image_to_tiles(&rgba, w, h, 1, 1, &cache).unwrap();

        let cube = br#"TITLE "Identity"
LUT_3D_SIZE 2
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
"#;
        let home = dirs::home_dir().expect("home");
        let user_path = home.join(".dither_yuki_test_dyproj").join("identity.cube");
        fs::create_dir_all(user_path.parent().unwrap()).unwrap();
        fs::write(&user_path, cube).unwrap();
        let expected_basename = cube_lut_basename(cube);

        let mut doc = Document::new(DocumentId::new(1), w, h);
        let mut layer = Layer::new(LayerId::new(1), LayerKind::Raster, w, h);
        layer.filters.push(FilterInstance::new(
            FilterKind::CubeLut,
            FilterParams::CubeLut {
                path: user_path.to_string_lossy().into_owned(),
                amount: 1.0,
            },
        ));
        doc.root.push(LayerNode::Leaf(layer));

        let saved = save_project_to_bytes(&doc, &cache, "0.1.0", |_| unreachable!()).unwrap();

        // Zip must carry the embedded cube under assets/luts/.
        {
            let mut reader = ZipArchiveReader::open(&saved.zip_bytes).unwrap();
            let entry = format!("assets/luts/{expected_basename}");
            let bytes = reader.read_entry(&entry).unwrap();
            assert_eq!(bytes, cube);
            let file: DocumentFile =
                serde_json::from_slice(&reader.read_entry("document.json").unwrap()).unwrap();
            match &file.root[0] {
                crate::serialize::document_dto::LayerNodeFile::Leaf(l) => {
                    let params: FilterParams =
                        serde_json::from_value(l.filters[0].params.clone()).unwrap();
                    match params {
                        FilterParams::CubeLut { path, .. } => {
                            assert_eq!(path, expected_basename);
                        }
                        other => panic!("expected CubeLut in document.json, got {other:?}"),
                    }
                }
                _ => panic!("expected leaf"),
            }
        }

        let _ = fs::remove_file(&user_path);

        let staging = TileCache::new(20_000_000);
        let opened =
            open_project_from_bytes(&saved.zip_bytes, &staging, DocumentId::new(1)).unwrap();
        match &opened.document.root[0] {
            LayerNode::Leaf(l) => match &l.filters[0].params {
                FilterParams::CubeLut { path, amount } => {
                    assert_eq!(*amount, 1.0);
                    assert!(path.contains("asset-cache"));
                    assert!(path.contains("luts"));
                    assert!(std::path::Path::new(path).exists());
                    assert!(path.ends_with(".cube"));
                }
                other => panic!("expected CubeLut, got {other:?}"),
            },
            _ => panic!("expected leaf"),
        }
    }

    #[test]
    fn hash_mismatch_on_open_errors() {
        let w = 16u32;
        let h = 16u32;
        let rgba = vec![1.0f32; (w * h * 4) as usize];
        let cache = TileCache::new(20_000_000);
        decompose_image_to_tiles(&rgba, w, h, 1, 1, &cache).unwrap();
        let mut doc = Document::new(DocumentId::new(1), w, h);
        doc.root.push(LayerNode::Leaf(Layer::new(
            LayerId::new(1),
            LayerKind::Raster,
            w,
            h,
        )));
        let saved = save_project_to_bytes(&doc, &cache, "0.1.0", |_| unreachable!()).unwrap();

        // Inject a fake CustomPng pointing at a wrong-named empty asset.
        let mut reader = ZipArchiveReader::open(&saved.zip_bytes).unwrap();
        let mut file: DocumentFile =
            serde_json::from_slice(&reader.read_entry("document.json").unwrap()).unwrap();
        let fake_name = "00000000000000000000000000000000.png";
        match &mut file.root[0] {
            crate::serialize::document_dto::LayerNodeFile::Leaf(l) => {
                l.filters
                    .push(crate::serialize::document_dto::FilterInstanceFile {
                        id: crate::types::FilterInstanceId::new(),
                        kind: FilterKind::Dither,
                        params: serde_json::to_value(FilterParams::DitherV2(DitherParamsV2 {
                            mode: DitherModeV2::CustomPng {
                                path: fake_name.into(),
                            },
                            levels: 2,
                            ..DitherParamsV2::default()
                        }))
                        .unwrap(),
                        enabled: true,
                        opacity: 1.0,
                        blend_mode: crate::types::BlendMode::Normal,
                        algorithm_id: None,
                        schema_version: None,
                        extra: Default::default(),
                    });
            }
            _ => panic!(),
        }
        let mut manifest_val: serde_json::Value =
            serde_json::from_slice(&reader.read_entry("manifest.json").unwrap()).unwrap();
        // Drop integrity map so this fixture exercises content-hash mismatch, not
        // missing composite/thumbnail listed in a fresh Stage-4 save.
        if let Some(obj) = manifest_val.as_object_mut() {
            obj.remove("files");
        }
        let manifest = serde_json::to_vec_pretty(&manifest_val).unwrap();
        let layer = reader.read_entry("layers/1.png").unwrap();
        let doc_bytes = serde_json::to_vec_pretty(&file).unwrap();
        // Real PNG bytes that won't match the fake zero hash name
        let mut png_buf = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png_buf, 2, 2);
            encoder.set_color(png::ColorType::Grayscale);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[1, 2, 3, 4]).unwrap();
        }
        let zip = create_zip(&[
            ("manifest.json", manifest.as_slice()),
            ("document.json", doc_bytes.as_slice()),
            ("layers/1.png", layer.as_slice()),
            (
                &format!("assets/threshold_maps/{fake_name}"),
                png_buf.as_slice(),
            ),
        ])
        .unwrap();

        let staging = TileCache::new(20_000_000);
        let err = open_project_from_bytes(&zip, &staging, DocumentId::new(1)).unwrap_err();
        assert!(
            matches!(err, ProjectError::HashMismatch { .. }),
            "got {err:?}"
        );
    }

    #[test]
    fn save_fails_incomplete_raw() {
        let w = 300u32;
        let h = 300u32;
        let rgba = vec![0.5f32; (w * h * 4) as usize];
        let cache = TileCache::new(50_000_000);
        decompose_image_to_tiles(&rgba, w, h, 1, 1, &cache).unwrap();
        force_drop_raw_tile(&cache, 1, LayerId::new(1), 0, 0);

        let mut doc = Document::new(DocumentId::new(1), w, h);
        doc.root.push(LayerNode::Leaf(Layer::new(
            LayerId::new(1),
            LayerKind::Raster,
            w,
            h,
        )));

        let err = save_project_to_bytes(&doc, &cache, "0.1.0", |_| unreachable!()).unwrap_err();
        assert!(matches!(
            err,
            ProjectError::IncompleteRaw {
                doc_id: 1,
                layer_id: 1
            }
        ));
    }

    #[test]
    fn future_format_version_errors_without_partial_doc() {
        // Build a minimal valid zip then bump format_version
        let w = 16u32;
        let h = 16u32;
        let rgba = vec![1.0f32; (w * h * 4) as usize];
        let cache = TileCache::new(20_000_000);
        decompose_image_to_tiles(&rgba, w, h, 1, 1, &cache).unwrap();
        let mut doc = Document::new(DocumentId::new(1), w, h);
        doc.root.push(LayerNode::Leaf(Layer::new(
            LayerId::new(1),
            LayerKind::Raster,
            w,
            h,
        )));
        let saved = save_project_to_bytes(&doc, &cache, "0.1.0", |_| unreachable!()).unwrap();

        let mut reader = ZipArchiveReader::open(&saved.zip_bytes).unwrap();
        let mut manifest: Manifest =
            serde_json::from_slice(&reader.read_entry("manifest.json").unwrap()).unwrap();
        let document = reader.read_entry("document.json").unwrap();
        let layer = reader.read_entry("layers/1.png").unwrap();
        manifest.format_version = 99;
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
        let zip = create_zip(&[
            ("manifest.json", manifest_bytes.as_slice()),
            ("document.json", document.as_slice()),
            ("layers/1.png", layer.as_slice()),
        ])
        .unwrap();

        let staging = TileCache::new(20_000_000);
        let err = open_project_from_bytes(&zip, &staging, DocumentId::new(1)).unwrap_err();
        assert!(
            matches!(
                err,
                ProjectError::NeedsNewerApp { .. }
                    | ProjectError::UnsupportedVersion { found: 99, .. }
            ),
            "{err:?}"
        );
        assert_eq!(staging.entry_count(), 0);
    }
}
