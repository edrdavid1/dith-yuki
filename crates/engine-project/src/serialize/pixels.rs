//! Assemble Raw tiles → PNG8 and decode PNG → f32 for project persistence.
//!
//! # Lossless caveat (importer assumption)
//!
//! Encoding quantizes Raw f32 channels to 8-bit RGBA PNG (`round(v * 255)` clamped).
//! Round-trip is bit-preserving **only when Raw tiles originated from 8-bit sources**
//! (today’s `load_image` path). A future 16-bit (or higher) import must either store a
//! wider container or warn — never quietly ship lossy round-trip as “lossless”.

use crate::layer::{Layer, LayerNode};
use crate::serialize::limits::{
    note_png_body_decode, ABS_MAX_DOCUMENT_DIMENSION, MAX_DOCUMENT_PNG_PIXELS, SOFT_SIZE_WARN_BYTES,
};
use crate::serialize::migrate::ProjectError;
use crate::types::{LayerId, LayerKind, TileBounds};
use engine_tiles::{CacheStage, TileCache, TileCoord, TileKey, HALO, TILE_SIZE};
use image::RgbaImage;
use rayon::prelude::*;
use std::io::Cursor;
use std::time::Instant;

/// Uncompressed RGBA estimate for one full-document raster layer.
pub fn uncompressed_layer_bytes(width: u32, height: u32) -> u64 {
    (width as u64) * (height as u64) * 4
}

/// Sum uncompressed estimates for all raster layers; `true` if ≥ soft warn threshold.
pub fn soft_size_warning(doc_width: u32, doc_height: u32, raster_layer_count: usize) -> bool {
    let total =
        uncompressed_layer_bytes(doc_width, doc_height).saturating_mul(raster_layer_count as u64);
    total >= SOFT_SIZE_WARN_BYTES
}

/// Count raster leaves in a layer tree.
pub fn count_raster_layers(nodes: &[LayerNode]) -> usize {
    let mut n = 0;
    for node in nodes {
        match node {
            LayerNode::Leaf(layer) if layer.kind == LayerKind::Raster => n += 1,
            LayerNode::Group(g) => n += count_raster_layers(&g.children),
            _ => {}
        }
    }
    n
}

/// Assemble level-0 Raw tiles for a raster layer into an RGBA8 document-sized buffer,
/// then encode PNG.
///
/// `doc_id` is the runtime [`crate::types::DocumentId`] — Raw keys are namespaced by doc.
/// Missing any Raw tile covering `layer.bounds_l0` → [`ProjectError::IncompleteRaw`].
pub fn assemble_layer_png(
    cache: &TileCache,
    layer: &Layer,
    doc_width: u32,
    doc_height: u32,
    doc_id: u32,
) -> Result<Vec<u8>, ProjectError> {
    let rgba = assemble_layer_rgba8(cache, layer, doc_width, doc_height, doc_id)?;
    encode_rgba8_png(&rgba, doc_width, doc_height)
}

/// Blit Raw tiles into a transparent document canvas (RGBA8).
pub fn assemble_layer_rgba8(
    cache: &TileCache,
    layer: &Layer,
    doc_width: u32,
    doc_height: u32,
    doc_id: u32,
) -> Result<Vec<u8>, ProjectError> {
    let (canvas, _, _) = assemble_layer_rgba8_timed(cache, layer, doc_width, doc_height, doc_id)?;
    Ok(canvas)
}

/// Same as [`assemble_layer_rgba8`], plus alloc/zero and tile-blit timings (ms).
pub fn assemble_layer_rgba8_timed(
    cache: &TileCache,
    layer: &Layer,
    doc_width: u32,
    doc_height: u32,
    doc_id: u32,
) -> Result<(Vec<u8>, f64, f64), ProjectError> {
    if layer.kind != LayerKind::Raster {
        return Err(ProjectError::InvalidArchive(
            "assemble_layer_rgba8 called on non-raster layer".into(),
        ));
    }

    let t_alloc = Instant::now();
    let mut canvas = vec![0u8; (doc_width as usize) * (doc_height as usize) * 4];
    let alloc_zero_ms = t_alloc.elapsed().as_secs_f64() * 1000.0;

    let t_blit = Instant::now();
    let bounds = layer.bounds_l0;
    let (off_x, off_y) = layer.offset;

    // Collect tile coords first so a missing Raw fails the same way as before
    // (before any parallel write), then blit disjoint canvas regions in parallel.
    let mut coords = Vec::new();
    for ty in bounds.min_y..=bounds.max_y {
        for tx in bounds.min_x..=bounds.max_x {
            coords.push((tx, ty));
        }
    }
    let mut tiles = Vec::with_capacity(coords.len());
    for &(tx, ty) in &coords {
        let key = TileKey {
            doc: doc_id,
            layer: layer.id.0,
            coord: TileCoord {
                level: 0,
                x: tx,
                y: ty,
            },
            stage: CacheStage::Raw,
        };
        let tile = cache.get_entry(key).ok_or(ProjectError::IncompleteRaw {
            doc_id,
            layer_id: layer.id.0,
        })?;
        tiles.push((tx, ty, tile));
    }

    // Disjoint destinations: each document pixel belongs to one L0 tile.
    let canvas_len = canvas.len();
    let canvas_ptr = canvas.as_mut_ptr() as usize;
    crate::pixel_pool::install(|| {
        tiles.par_iter().for_each(|&(tx, ty, ref tile)| {
            for ly in 0..TILE_SIZE {
                for lx in 0..TILE_SIZE {
                    let gx = off_x + (tx * TILE_SIZE + lx) as i32;
                    let gy = off_y + (ty * TILE_SIZE + ly) as i32;
                    if gx < 0 || gy < 0 || gx >= doc_width as i32 || gy >= doc_height as i32 {
                        continue;
                    }
                    let dst = ((gy as usize) * (doc_width as usize) + (gx as usize)) * 4;
                    debug_assert!(dst + 3 < canvas_len);
                    let sx = HALO + lx;
                    let sy = HALO + ly;
                    unsafe {
                        let ptr = canvas_ptr as *mut u8;
                        *ptr.add(dst) = f32_to_u8(tile.at(sx, sy, 0));
                        *ptr.add(dst + 1) = f32_to_u8(tile.at(sx, sy, 1));
                        *ptr.add(dst + 2) = f32_to_u8(tile.at(sx, sy, 2));
                        *ptr.add(dst + 3) = f32_to_u8(tile.at(sx, sy, 3));
                    }
                }
            }
        });
    });
    let assemble_blit_ms = t_blit.elapsed().as_secs_f64() * 1000.0;

    Ok((canvas, alloc_zero_ms, assemble_blit_ms))
}

/// Build a document-sized flat composite from Raw raster layers (insurance PNG).
///
/// Walks leaves in tree order (bottom → top). Visible rasters are alpha-composited
/// with Porter-Duff **over** using each layer's opacity. Filter stacks and non-Normal
/// blend modes are intentionally skipped — see [`build_processed_composite_rgba8`]
/// for the system-preview / Space Quick Look path.
pub fn build_composite_rgba8(
    cache: &TileCache,
    nodes: &[LayerNode],
    doc_width: u32,
    doc_height: u32,
    doc_id: u32,
) -> Result<Vec<u8>, ProjectError> {
    let mut canvas = vec![0u8; (doc_width as usize) * (doc_height as usize) * 4];
    paint_composite_nodes(nodes, cache, doc_width, doc_height, doc_id, &mut canvas)?;
    Ok(canvas)
}

/// Like [`build_composite_rgba8`], but applies each layer's enabled filter stack
/// before compositing (CPU path). Used for `composite.png` + `thumbnail.png` so
/// Finder Space / Explorer thumbs match the edited look.
pub fn build_processed_composite_rgba8(
    cache: &TileCache,
    doc: &crate::document::Document,
) -> Result<Vec<u8>, ProjectError> {
    use engine_color::palette_cache::PaletteKdCache;
    use engine_color::palette_lut::PaletteLutCache;
    use engine_color::threshold_map::ThresholdMapCache;

    let palette_cache = PaletteKdCache::new();
    let lut_cache = PaletteLutCache::new();
    let threshold_cache = ThresholdMapCache::new();
    let mut canvas = vec![0u8; (doc.width as usize) * (doc.height as usize) * 4];
    paint_processed_nodes(
        &doc.root,
        cache,
        doc,
        &palette_cache,
        &lut_cache,
        &threshold_cache,
        &mut canvas,
    )?;
    Ok(canvas)
}

fn paint_processed_nodes(
    nodes: &[LayerNode],
    cache: &TileCache,
    doc: &crate::document::Document,
    palette_cache: &engine_color::palette_cache::PaletteKdCache,
    lut_cache: &engine_color::palette_lut::PaletteLutCache,
    threshold_cache: &engine_color::threshold_map::ThresholdMapCache,
    canvas: &mut [u8],
) -> Result<(), ProjectError> {
    for node in nodes {
        match node {
            LayerNode::Leaf(layer) => {
                if !layer.visible || layer.kind != LayerKind::Raster {
                    continue;
                }
                let src = if layer.filters.iter().any(|f| f.enabled) {
                    assemble_layer_processed_rgba8(
                        cache,
                        layer,
                        doc,
                        palette_cache,
                        lut_cache,
                        threshold_cache,
                    )?
                } else {
                    assemble_layer_rgba8(cache, layer, doc.width, doc.height, doc.id.0)?
                };
                blend_over_rgba(canvas, &src, layer.opacity);
            }
            LayerNode::Group(g) => {
                if !g.visible {
                    continue;
                }
                paint_processed_nodes(
                    &g.children,
                    cache,
                    doc,
                    palette_cache,
                    lut_cache,
                    threshold_cache,
                    canvas,
                )?;
            }
        }
    }
    Ok(())
}

fn assemble_layer_processed_rgba8(
    cache: &TileCache,
    layer: &Layer,
    doc: &crate::document::Document,
    palette_cache: &engine_color::palette_cache::PaletteKdCache,
    lut_cache: &engine_color::palette_lut::PaletteLutCache,
    threshold_cache: &engine_color::threshold_map::ThresholdMapCache,
) -> Result<Vec<u8>, ProjectError> {
    use crate::filters::apply::apply_filter_to_tile_with_caches;
    use crate::filters::dither_residuals::ErrorResidualsStore;
    use crate::filters::full_document::{
        compute_full_document_rgba, layer_needs_full_document,
    };
    use engine_tiles::block_cache::BlockRepresentativeCache;
    use std::sync::atomic::AtomicBool;

    let doc_width = doc.width;
    let doc_height = doc.height;
    let doc_id = doc.id.0;

    // Full-document algorithms must not be applied per-tile (Hilbert error
    // spans the whole layer). Same path as live preview.
    if layer_needs_full_document(layer, doc, true) {
        let cancel = AtomicBool::new(false);
        let result = compute_full_document_rgba(cache, layer, doc, &cancel)
            .map_err(|e| ProjectError::Codec(format!("full-document filter apply: {e}")))?;
        let mut canvas = vec![0u8; (doc_width as usize) * (doc_height as usize) * 4];
        for (i, chunk) in result.rgba_f32.as_chunks::<4>().0.iter().enumerate() {
            let dst = i * 4;
            canvas[dst] = f32_to_u8(chunk[0]);
            canvas[dst + 1] = f32_to_u8(chunk[1]);
            canvas[dst + 2] = f32_to_u8(chunk[2]);
            canvas[dst + 3] = f32_to_u8(chunk[3]);
        }
        return Ok(canvas);
    }

    // Shared across the tile loop — same contract as live preview
    // (`compute_processed_tile` + AppState residuals). A fresh store per tile
    // (via `apply_filter_to_tile`) drops ED edge residuals and draws a 256px
    // grid into PNG/JPEG/… exports and Space Quick Look thumbnails.
    let residuals_store = ErrorResidualsStore::new();
    let block_cache = BlockRepresentativeCache::new();
    if layer.dither_is_first_applied() {
        for filter in &layer.filters {
            if !filter.enabled {
                continue;
            }
            let ps = match &filter.params {
                crate::filter::FilterParams::DitherV2(p) => p.pixel_size,
                crate::filter::FilterParams::Dither { .. } => 1,
                _ => continue,
            };
            if ps > 1 {
                block_cache.ensure_populated_from_tiles(
                    cache, doc_id, layer.id.0, ps as u32, doc_width, doc_height,
                );
            }
        }
    }

    let mut canvas = vec![0u8; (doc_width as usize) * (doc_height as usize) * 4];
    let bounds = layer.bounds_l0;
    let (off_x, off_y) = layer.offset;

    // Any error-diffusion in the stack: process each tile-row as a strip so
    // FS below-left taps reach the previous tile (also when Glow/Glitch/… wrap ED).
    if crate::filters::apply::layer_needs_ed_strip(layer) {
        use crate::filters::apply::apply_filter_stack_tile_row_strip;

        for ty in bounds.min_y..=bounds.max_y {
            let mut coords = Vec::new();
            let mut raws = Vec::new();
            for tx in bounds.min_x..=bounds.max_x {
                let coord = TileCoord {
                    level: 0,
                    x: tx,
                    y: ty,
                };
                let key = TileKey {
                    doc: doc_id,
                    layer: layer.id.0,
                    coord,
                    stage: CacheStage::Raw,
                };
                let tile = cache.get_entry(key).ok_or(ProjectError::IncompleteRaw {
                    doc_id,
                    layer_id: layer.id.0,
                })?;
                coords.push(coord);
                raws.push(tile);
            }
            let strip: Vec<(TileCoord, &engine_tiles::PixelTile)> = coords
                .iter()
                .zip(raws.iter())
                .map(|(c, t)| (*c, t.as_ref()))
                .collect();
            let mut outputs: Vec<engine_tiles::PixelTile> = (0..strip.len())
                .map(|_| engine_tiles::PixelTile::new())
                .collect();
            apply_filter_stack_tile_row_strip(
                &strip,
                layer,
                palette_cache,
                lut_cache,
                threshold_cache,
                doc,
                &residuals_store,
                &block_cache,
                None,
                &mut outputs,
            )
            .map_err(|e| ProjectError::Codec(format!("ED strip stack apply: {e}")))?;

            for (i, coord) in coords.iter().enumerate() {
                let processed = &outputs[i];
                let tx = coord.x;
                for ly in 0..TILE_SIZE {
                    for lx in 0..TILE_SIZE {
                        let gx = off_x + (tx * TILE_SIZE + lx) as i32;
                        let gy = off_y + (ty * TILE_SIZE + ly) as i32;
                        if gx < 0 || gy < 0 || gx >= doc_width as i32 || gy >= doc_height as i32 {
                            continue;
                        }
                        let dst = ((gy as usize) * (doc_width as usize) + (gx as usize)) * 4;
                        let sx = HALO + lx;
                        let sy = HALO + ly;
                        canvas[dst] = f32_to_u8(processed.at(sx, sy, 0));
                        canvas[dst + 1] = f32_to_u8(processed.at(sx, sy, 1));
                        canvas[dst + 2] = f32_to_u8(processed.at(sx, sy, 2));
                        canvas[dst + 3] = f32_to_u8(processed.at(sx, sy, 3));
                    }
                }
            }
        }
        return Ok(canvas);
    }

    // Row-major order so left/top/diag residuals exist before each tile runs.
    for ty in bounds.min_y..=bounds.max_y {
        for tx in bounds.min_x..=bounds.max_x {
            let coord = TileCoord {
                level: 0,
                x: tx,
                y: ty,
            };
            let key = TileKey {
                doc: doc_id,
                layer: layer.id.0,
                coord,
                stage: CacheStage::Raw,
            };
            let tile = cache.get_entry(key).ok_or(ProjectError::IncompleteRaw {
                doc_id,
                layer_id: layer.id.0,
            })?;
            let processed = if crate::post_cache_enabled() {
                if let Some((through, post)) = crate::split_enabled_at_barrier(&layer.filters) {
                    if !through.is_empty() && !post.is_empty() {
                        engine_tiles::with_tile_buffer_park(|park| {
                            let dithered = crate::filters::apply::apply_enabled_filters_to_tile(
                                tile.as_ref(),
                                &through,
                                layer.id,
                                coord,
                                palette_cache,
                                lut_cache,
                                threshold_cache,
                                doc,
                                &residuals_store,
                                &block_cache,
                                None,
                                park,
                            )?;
                            crate::filters::apply::apply_enabled_filters_to_tile(
                                &dithered,
                                &post,
                                layer.id,
                                coord,
                                palette_cache,
                                lut_cache,
                                threshold_cache,
                                doc,
                                &residuals_store,
                                &block_cache,
                                None,
                                park,
                            )
                        })
                        .map_err(|e| ProjectError::Codec(format!("preview filter apply: {e}")))?
                    } else {
                        apply_filter_to_tile_with_caches(
                            tile.as_ref(),
                            layer,
                            coord,
                            palette_cache,
                            lut_cache,
                            threshold_cache,
                            doc,
                            &residuals_store,
                            &block_cache,
                            None,
                        )
                        .map_err(|e| ProjectError::Codec(format!("preview filter apply: {e}")))?
                    }
                } else {
                    apply_filter_to_tile_with_caches(
                        tile.as_ref(),
                        layer,
                        coord,
                        palette_cache,
                        lut_cache,
                        threshold_cache,
                        doc,
                        &residuals_store,
                        &block_cache,
                        None,
                    )
                    .map_err(|e| ProjectError::Codec(format!("preview filter apply: {e}")))?
                }
            } else {
                apply_filter_to_tile_with_caches(
                    tile.as_ref(),
                    layer,
                    coord,
                    palette_cache,
                    lut_cache,
                    threshold_cache,
                    doc,
                    &residuals_store,
                    &block_cache,
                    None,
                )
                .map_err(|e| ProjectError::Codec(format!("preview filter apply: {e}")))?
            };

            for ly in 0..TILE_SIZE {
                for lx in 0..TILE_SIZE {
                    let gx = off_x + (tx * TILE_SIZE + lx) as i32;
                    let gy = off_y + (ty * TILE_SIZE + ly) as i32;
                    if gx < 0 || gy < 0 || gx >= doc_width as i32 || gy >= doc_height as i32 {
                        continue;
                    }
                    let dst = ((gy as usize) * (doc_width as usize) + (gx as usize)) * 4;
                    let sx = HALO + lx;
                    let sy = HALO + ly;
                    canvas[dst] = f32_to_u8(processed.at(sx, sy, 0));
                    canvas[dst + 1] = f32_to_u8(processed.at(sx, sy, 1));
                    canvas[dst + 2] = f32_to_u8(processed.at(sx, sy, 2));
                    canvas[dst + 3] = f32_to_u8(processed.at(sx, sy, 3));
                }
            }
        }
    }

    Ok(canvas)
}

fn paint_composite_nodes(
    nodes: &[LayerNode],
    cache: &TileCache,
    doc_width: u32,
    doc_height: u32,
    doc_id: u32,
    canvas: &mut [u8],
) -> Result<(), ProjectError> {
    for node in nodes {
        match node {
            LayerNode::Leaf(layer) => {
                if !layer.visible || layer.kind != LayerKind::Raster {
                    continue;
                }
                let src = assemble_layer_rgba8(cache, layer, doc_width, doc_height, doc_id)?;
                blend_over_rgba(canvas, &src, layer.opacity);
            }
            LayerNode::Group(g) => {
                if !g.visible {
                    continue;
                }
                // Group isolation / group opacity deferred; paint children flat.
                paint_composite_nodes(&g.children, cache, doc_width, doc_height, doc_id, canvas)?;
            }
        }
    }
    Ok(())
}

fn blend_over_rgba(dst: &mut [u8], src: &[u8], opacity: f32) {
    let opacity = opacity.clamp(0.0, 1.0);
    let n = dst.len().min(src.len()) / 4;
    for i in 0..n {
        let o = i * 4;
        let sa = (src[o + 3] as f32 / 255.0) * opacity;
        if sa <= 0.0 {
            continue;
        }
        let da = dst[o + 3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 0.0 {
            dst[o] = 0;
            dst[o + 1] = 0;
            dst[o + 2] = 0;
            dst[o + 3] = 0;
            continue;
        }
        for c in 0..3 {
            let s = src[o + c] as f32 / 255.0;
            let d = dst[o + c] as f32 / 255.0;
            let out = (s * sa + d * da * (1.0 - sa)) / out_a;
            dst[o + c] = (out.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        dst[o + 3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

/// Encode [`build_composite_rgba8`] as PNG.
pub fn build_composite_png(
    cache: &TileCache,
    nodes: &[LayerNode],
    doc_width: u32,
    doc_height: u32,
    doc_id: u32,
) -> Result<Vec<u8>, ProjectError> {
    let rgba = build_composite_rgba8(cache, nodes, doc_width, doc_height, doc_id)?;
    encode_rgba8_png(&rgba, doc_width, doc_height)
}

// Thumbnail writer lives in `serialize::thumbnail` (preview SPEC §3).
pub use crate::serialize::thumbnail::build_thumbnail_png;

/// Quantize linear-ish [0,1] float to u8 (see module lossless caveat).
fn f32_to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Encode RGBA8 bytes as PNG.
pub fn encode_rgba8_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, ProjectError> {
    let expected = (width as usize) * (height as usize) * 4;
    if rgba.len() != expected {
        return Err(ProjectError::Codec(format!(
            "RGBA buffer size {} != {}×{}×4",
            rgba.len(),
            width,
            height
        )));
    }
    let img = RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| ProjectError::Codec("failed to wrap RGBA buffer as image".into()))?;
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)
        .map_err(|e| ProjectError::Codec(e.to_string()))?;
    Ok(buf.into_inner())
}

/// Fast PNG for journal layer blobs (`Compression::Fast` + `FilterType::Sub`).
pub fn encode_rgba8_png_fast(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, ProjectError> {
    let expected = (width as usize) * (height as usize) * 4;
    if rgba.len() != expected {
        return Err(ProjectError::Codec(format!(
            "RGBA buffer size {} != {}×{}×4",
            rgba.len(),
            width,
            height
        )));
    }
    let mut buf = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut buf, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder.set_filter(png::FilterType::Sub);
        encoder.set_adaptive_filter(png::AdaptiveFilterType::NonAdaptive);
        let mut writer = encoder
            .write_header()
            .map_err(|e| ProjectError::Codec(format!("journal PNG header: {e}")))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| ProjectError::Codec(format!("journal PNG data: {e}")))?;
    }
    Ok(buf)
}

/// Assemble layer Raw → fast PNG (journal blob path).
pub fn assemble_layer_png_fast(
    cache: &TileCache,
    layer: &Layer,
    doc_width: u32,
    doc_height: u32,
    doc_id: u32,
) -> Result<Vec<u8>, ProjectError> {
    let rgba = assemble_layer_rgba8(cache, layer, doc_width, doc_height, doc_id)?;
    encode_rgba8_png_fast(&rgba, doc_width, doc_height)
}

/// Decode PNG → re-encode as clean RGBA8 PNG (drops EXIF/XMP/iCCP/text chunks).
///
/// **Note:** always outputs RGBA8. Prefer [`strip_png_ancillary_chunks`] for
/// threshold-map embeds that must stay grayscale.
pub fn reencode_png_clean(png_bytes: &[u8]) -> Result<Vec<u8>, ProjectError> {
    let img = image::load_from_memory(png_bytes)
        .map_err(|e| ProjectError::Codec(format!("PNG re-encode load: {e}")))?
        .to_rgba8();
    let (w, h) = img.dimensions();
    encode_rgba8_png(img.as_raw(), w, h)
}

/// Drop ancillary PNG chunks while preserving IHDR color type and IDAT bytes.
///
/// Keeps only critical chunks (`IHDR`, `PLTE`, `IDAT`, `IEND`). Used for
/// CustomPng / threshold-map embeds so grayscale maps stay grayscale.
pub fn strip_png_ancillary_chunks(png: &[u8]) -> Result<Vec<u8>, ProjectError> {
    if png.len() < 8 || &png[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(ProjectError::Codec("not a PNG".into()));
    }
    let mut out = Vec::with_capacity(png.len());
    out.extend_from_slice(&png[0..8]);
    let mut i = 8usize;
    while i + 8 <= png.len() {
        let len = u32::from_be_bytes(png[i..i + 4].try_into().unwrap()) as usize;
        let end = i
            .checked_add(12 + len)
            .ok_or_else(|| ProjectError::Codec("PNG chunk overflow".into()))?;
        if end > png.len() {
            return Err(ProjectError::Codec("PNG truncated chunk".into()));
        }
        let ty = &png[i + 4..i + 8];
        let keep = matches!(ty, b"IHDR" | b"PLTE" | b"IDAT" | b"IEND");
        if keep {
            out.extend_from_slice(&png[i..end]);
        }
        let is_iend = ty == b"IEND";
        i = end;
        if is_iend {
            break;
        }
    }
    if find_forbidden_png_chunk(&out).is_some() {
        return Err(ProjectError::Codec(
            "strip_png_ancillary_chunks left forbidden chunk".into(),
        ));
    }
    Ok(out)
}

/// Ancillary PNG chunk types that MUST NOT appear in a saved `.dyproj` / `.dyuki`
/// embedded PNG after the beta-readiness scrub (Goal A).
pub const FORBIDDEN_PNG_ANCILLARY: &[&[u8; 4]] = &[
    b"tEXt", b"iTXt", b"zTXt", b"eXIf", b"iCCP", b"pHYs", b"gAMA", b"sRGB", b"cHRM",
];

/// Return the first forbidden ancillary chunk type found in `png`, if any.
pub fn find_forbidden_png_chunk(png: &[u8]) -> Option<[u8; 4]> {
    if png.len() < 8 || &png[0..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut i = 8usize;
    while i + 8 <= png.len() {
        let len = u32::from_be_bytes(png[i..i + 4].try_into().ok()?) as usize;
        let ty: [u8; 4] = png[i + 4..i + 8].try_into().ok()?;
        if FORBIDDEN_PNG_ANCILLARY.iter().any(|f| **f == ty) {
            return Some(ty);
        }
        // length + type + data + crc
        i = i.checked_add(12 + len)?;
    }
    None
}

/// Insert a `tEXt` chunk before `IEND` (test / fuzz helper).
pub fn inject_png_text_chunk(
    png: &[u8],
    keyword: &str,
    text: &str,
) -> Result<Vec<u8>, ProjectError> {
    if png.len() < 12 || &png[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(ProjectError::Codec("not a PNG".into()));
    }
    // Find IEND
    let mut i = 8usize;
    let mut iend_at = None;
    while i + 8 <= png.len() {
        let len = u32::from_be_bytes(png[i..i + 4].try_into().unwrap()) as usize;
        let ty = &png[i + 4..i + 8];
        if ty == b"IEND" {
            iend_at = Some(i);
            break;
        }
        i = i
            .checked_add(12 + len)
            .ok_or_else(|| ProjectError::Codec("PNG chunk overflow".into()))?;
    }
    let iend_at = iend_at.ok_or_else(|| ProjectError::Codec("PNG missing IEND".into()))?;

    let mut data = Vec::new();
    data.extend_from_slice(keyword.as_bytes());
    data.push(0);
    data.extend_from_slice(text.as_bytes());

    let mut chunk = Vec::with_capacity(12 + data.len());
    chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
    chunk.extend_from_slice(b"tEXt");
    chunk.extend_from_slice(&data);
    let crc = png_crc32_ieee(&chunk[4..]);
    chunk.extend_from_slice(&crc.to_be_bytes());

    let mut out = Vec::with_capacity(png.len() + chunk.len());
    out.extend_from_slice(&png[..iend_at]);
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&png[iend_at..]);
    Ok(out)
}

fn png_crc32_ieee(bytes: &[u8]) -> u32 {
    // PNG CRC-32 (ISO-3309 / ITU-T V.42), same as zlib.
    let mut crc: u32 = 0xffff_ffff;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
            crc = (crc >> 1) ^ mask;
        }
    }
    !crc
}

/// Decode PNG → f32 RGBA with resource limits (SPEC §7.6).
///
/// Reads IHDR through `png::Decoder` **before** allocating the float buffer;
/// rejects oversized dimensions and caps decoder allocations via `png::Limits`.
pub fn decode_png_to_f32(png_bytes: &[u8]) -> Result<(u32, u32, Vec<f32>), ProjectError> {
    decode_png_to_f32_with_limits(png_bytes, PngDecodeLimits::default())
}

/// Limits for archive PNG decode (document layers / composites).
#[derive(Debug, Clone, Copy)]
pub struct PngDecodeLimits {
    pub max_width: u32,
    pub max_height: u32,
    /// `width × height` cap (product ceiling: 32768²).
    pub max_pixels: u64,
    /// Budget for `png::Limits::bytes` (decoded intermediate allocations).
    pub max_decoder_bytes: usize,
}

impl Default for PngDecodeLimits {
    fn default() -> Self {
        Self {
            max_width: ABS_MAX_DOCUMENT_DIMENSION,
            max_height: ABS_MAX_DOCUMENT_DIMENSION,
            max_pixels: MAX_DOCUMENT_PNG_PIXELS,
            // 8 GiB: decoded RGBA8 for 32K² is 4 GiB; leave headroom for decoder temps.
            max_decoder_bytes: 8 * 1024 * 1024 * 1024,
        }
    }
}

/// Stricter limits for threshold-map PNGs (SPEC §7.4).
pub fn threshold_map_png_limits() -> PngDecodeLimits {
    PngDecodeLimits {
        max_width: 4096,
        max_height: 4096,
        max_pixels: 4096 * 4096,
        max_decoder_bytes: 64 * 1024 * 1024,
    }
}

pub fn decode_png_to_f32_with_limits(
    png_bytes: &[u8],
    limits: PngDecodeLimits,
) -> Result<(u32, u32, Vec<f32>), ProjectError> {
    let (width, height) = peek_png_dimensions(png_bytes, limits)?;
    let pixels = (width as u64).checked_mul(height as u64).ok_or_else(|| {
        ProjectError::Corrupt(format!("PNG dimensions overflow {width}×{height}"))
    })?;
    if pixels == 0 || pixels > limits.max_pixels {
        return Err(ProjectError::Corrupt(format!(
            "PNG pixel count {pixels} outside 1..={}",
            limits.max_pixels
        )));
    }
    if width > limits.max_width || height > limits.max_height {
        return Err(ProjectError::Corrupt(format!(
            "PNG size {width}×{height} exceeds {}×{}",
            limits.max_width, limits.max_height
        )));
    }

    // Decode with the same budget so compressed bombs cannot expand past the cap.
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_limits(png::Limits {
        bytes: limits.max_decoder_bytes,
    });
    // Expand to 8-bit and add alpha so output is predictable.
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder
        .read_info()
        .map_err(|e| ProjectError::Corrupt(format!("PNG header: {e}")))?;
    let info = reader.info();
    if info.width != width || info.height != height {
        return Err(ProjectError::Corrupt("PNG IHDR mismatch on re-read".into()));
    }

    let output_size = reader.output_buffer_size();
    let max_rgba = pixels
        .checked_mul(4)
        .ok_or_else(|| ProjectError::Corrupt("PNG RGBA size overflow".into()))?;
    if (output_size as u64) > max_rgba.saturating_mul(2).max(64) {
        return Err(ProjectError::Corrupt(format!(
            "PNG output buffer {output_size} implausible for {width}×{height}"
        )));
    }
    if output_size > limits.max_decoder_bytes {
        return Err(ProjectError::Corrupt(format!(
            "PNG output buffer {output_size} exceeds decoder budget"
        )));
    }

    let mut buf = vec![0u8; output_size];
    // Body decode starts here — IHDR / dimension checks above must not reach this
    // on oversized headers (see `png_body_decode_count` test hook).
    note_png_body_decode();
    let frame = reader
        .next_frame(&mut buf)
        .map_err(|e| ProjectError::Corrupt(format!("PNG decode: {e}")))?;
    let used = &buf[..frame.buffer_size()];

    let mut rgba_f32 = Vec::new();
    rgba_f32
        .try_reserve_exact((pixels as usize).saturating_mul(4))
        .map_err(|_| ProjectError::Corrupt("PNG float buffer alloc failed".into()))?;

    match frame.color_type {
        png::ColorType::Rgba => {
            if used.len() < (pixels as usize) * 4 {
                return Err(ProjectError::Corrupt("PNG RGBA truncated".into()));
            }
            for px in used.as_chunks::<4>().0.iter().take(pixels as usize) {
                rgba_f32.push(px[0] as f32 / 255.0);
                rgba_f32.push(px[1] as f32 / 255.0);
                rgba_f32.push(px[2] as f32 / 255.0);
                rgba_f32.push(px[3] as f32 / 255.0);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            if used.len() < (pixels as usize) * 2 {
                return Err(ProjectError::Corrupt("PNG GrayAlpha truncated".into()));
            }
            for px in used.as_chunks::<2>().0.iter().take(pixels as usize) {
                let g = px[0] as f32 / 255.0;
                rgba_f32.push(g);
                rgba_f32.push(g);
                rgba_f32.push(g);
                rgba_f32.push(px[1] as f32 / 255.0);
            }
        }
        other => {
            return Err(ProjectError::Corrupt(format!(
                "unsupported PNG color type after expand: {other:?}"
            )));
        }
    }

    Ok((width, height, rgba_f32))
}

fn peek_png_dimensions(
    png_bytes: &[u8],
    limits: PngDecodeLimits,
) -> Result<(u32, u32), ProjectError> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_limits(png::Limits {
        bytes: limits.max_decoder_bytes,
    });
    let reader = decoder
        .read_info()
        .map_err(|e| ProjectError::Corrupt(format!("PNG header: {e}")))?;
    let info = reader.info();
    Ok((info.width, info.height))
}

/// Walk tree and collect raster layers (for save).
pub fn collect_raster_layers(nodes: &[LayerNode]) -> Vec<&Layer> {
    let mut out = Vec::new();
    fn walk<'a>(nodes: &'a [LayerNode], out: &mut Vec<&'a Layer>) {
        for node in nodes {
            match node {
                LayerNode::Leaf(layer) if layer.kind == LayerKind::Raster => out.push(layer),
                LayerNode::Group(g) => walk(&g.children, out),
                _ => {}
            }
        }
    }
    walk(nodes, &mut out);
    out
}

/// Helper used by tests: drop a Raw tile by key without LRU eviction.
pub fn force_drop_raw_tile(cache: &TileCache, doc_id: u32, layer_id: LayerId, x: u32, y: u32) {
    let key = TileKey {
        doc: doc_id,
        layer: layer_id.0,
        coord: TileCoord { level: 0, x, y },
        stage: CacheStage::Raw,
    };
    cache.entries.remove(&key);
}

/// Tiles required for a bounds box (inclusive).
pub fn tile_keys_for_bounds(doc_id: u32, layer_id: u32, bounds: TileBounds) -> Vec<TileKey> {
    let mut keys = Vec::new();
    for ty in bounds.min_y..=bounds.max_y {
        for tx in bounds.min_x..=bounds.max_x {
            keys.push(TileKey {
                doc: doc_id,
                layer: layer_id,
                coord: TileCoord {
                    level: 0,
                    x: tx,
                    y: ty,
                },
                stage: CacheStage::Raw,
            });
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::LayerKind;
    use engine_tiles::decompose::decompose_image_to_tiles;

    fn solid_f32(w: u32, h: u32, rgba: [f32; 4]) -> Vec<f32> {
        let mut v = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            v.extend_from_slice(&rgba);
        }
        v
    }

    #[test]
    fn assemble_round_trip_png8() {
        let w = 64u32;
        let h = 48u32;
        let buf = solid_f32(w, h, [1.0, 0.0, 0.0, 1.0]);
        let cache = TileCache::new(50_000_000);
        decompose_image_to_tiles(&buf, w, h, 1, 1, &cache).unwrap();

        let layer = Layer::new(LayerId::new(1), LayerKind::Raster, w, h);
        let png = assemble_layer_png(&cache, &layer, w, h, 1).unwrap();
        let (dw, dh, f32buf) = decode_png_to_f32(&png).unwrap();
        assert_eq!((dw, dh), (w, h));
        assert!((f32buf[0] - 1.0).abs() < 1e-6);
        assert!((f32buf[1]).abs() < 1e-6);
        assert!((f32buf[3] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn assemble_requires_matching_doc_id() {
        let w = 64u32;
        let h = 64u32;
        let buf = solid_f32(w, h, [0.0, 1.0, 0.0, 1.0]);
        let cache = TileCache::new(50_000_000);
        // Tiles live under doc=2 only.
        decompose_image_to_tiles(&buf, w, h, 2, 1, &cache).unwrap();
        let layer = Layer::new(LayerId::new(1), LayerKind::Raster, w, h);

        let err = assemble_layer_png(&cache, &layer, w, h, 1).unwrap_err();
        assert_eq!(
            err,
            ProjectError::IncompleteRaw {
                doc_id: 1,
                layer_id: 1
            }
        );
        assert!(assemble_layer_png(&cache, &layer, w, h, 2).is_ok());
    }

    /// Export must share ED residuals across tiles (preview contract). Isolated
    /// per-tile stores leave a visible 256px grid in PNG/JPEG exports.
    #[test]
    fn processed_export_propagates_ed_residuals_across_tiles() {
        use crate::document::Document;
        use crate::filter::{
            DitherColorMode, DitherModeV2, DitherParamsV2, FilterInstance, FilterKind, FilterParams,
        };
        use crate::filters::apply::apply_filter_to_tile;
        use crate::filters::dither_residuals::ErrorResidualsStore;
        use crate::types::DocumentId;
        use engine_color::palette_cache::PaletteKdCache;
        use engine_color::palette_lut::PaletteLutCache;
        use engine_color::threshold_map::ThresholdMapCache;
        use engine_tiles::block_cache::BlockRepresentativeCache;

        let w = 512u32;
        let h = 256u32;
        // Mid-gray away from 4-level boundaries so FS generates residual error.
        let buf = solid_f32(w, h, [0.4, 0.4, 0.4, 1.0]);
        let cache = TileCache::new(50_000_000);
        decompose_image_to_tiles(&buf, w, h, 1, 1, &cache).unwrap();

        let mut layer = Layer::new(LayerId::new(1), LayerKind::Raster, w, h);
        layer.filters.push(FilterInstance::new(
            FilterKind::Dither,
            FilterParams::DitherV2(DitherParamsV2 {
                mode: DitherModeV2::FloydSteinberg,
                levels: 4,
                threshold_scale: 1.0,
                pixel_size: 1,
                color_mode: DitherColorMode::Rgb,
                palette_id: None,
                ..Default::default()
            }),
        ));
        let mut doc = Document::new(DocumentId::new(1), w, h);
        doc.root.push(LayerNode::Leaf(layer.clone()));

        let exported = build_processed_composite_rgba8(&cache, &doc).unwrap();

        // Golden: row-interleaved strip (correct ED across tiles).
        use crate::filters::dither_diffusion::apply_error_diffusion_tile_row_strip;
        let residuals = ErrorResidualsStore::new();
        let blocks = BlockRepresentativeCache::new();
        let pc = PaletteKdCache::new();
        let lc = PaletteLutCache::new();
        let tc = ThresholdMapCache::new();
        let _ = tc;
        let raw_00 = cache
            .get_entry(TileKey {
                doc: 1,
                layer: 1,
                coord: TileCoord {
                    level: 0,
                    x: 0,
                    y: 0,
                },
                stage: CacheStage::Raw,
            })
            .unwrap();
        let raw_10 = cache
            .get_entry(TileKey {
                doc: 1,
                layer: 1,
                coord: TileCoord {
                    level: 0,
                    x: 1,
                    y: 0,
                },
                stage: CacheStage::Raw,
            })
            .unwrap();
        let left_c = TileCoord {
            level: 0,
            x: 0,
            y: 0,
        };
        let right_c = TileCoord {
            level: 0,
            x: 1,
            y: 0,
        };
        let strip = [(left_c, raw_00.as_ref()), (right_c, raw_10.as_ref())];
        let mut outs = [
            engine_tiles::PixelTile::new(),
            engine_tiles::PixelTile::new(),
        ];
        apply_error_diffusion_tile_row_strip(
            &strip,
            match &layer.filters[0].params {
                FilterParams::DitherV2(p) => p,
                _ => panic!("expected DitherV2"),
            },
            &residuals,
            layer.id,
            layer.filters[0].id.as_u128(),
            &pc,
            &lc,
            &doc,
            &blocks,
            &mut outs,
        )
        .unwrap();
        let wavefront_10 = &outs[1];

        // Isolated apply (old tile-at-a-time without left residuals) must differ.
        let isolated = apply_filter_to_tile(
            raw_10.as_ref(),
            &layer,
            TileCoord {
                level: 0,
                x: 1,
                y: 0,
            },
            &pc,
            &lc,
            &ThresholdMapCache::new(),
            &doc,
        )
        .unwrap();

        let mut export_matches_wavefront = true;
        let mut isolated_differs = false;
        for ly in 0..TILE_SIZE {
            for lx in 0..8 {
                let sx = HALO + lx;
                let sy = HALO + ly;
                let gx = TILE_SIZE + lx;
                let gy = ly;
                let dst = ((gy * w + gx) * 4) as usize;
                let exp_r = exported[dst] as f32 / 255.0;
                let wf_r = wavefront_10.at(sx, sy, 0);
                if (exp_r - wf_r).abs() > 1.5 / 255.0 {
                    export_matches_wavefront = false;
                }
                if (isolated.at(sx, sy, 0) - wf_r).abs() > 1e-4 {
                    isolated_differs = true;
                }
            }
        }
        assert!(
            isolated_differs,
            "precondition: isolated ED must differ from strip wavefront at seam"
        );
        assert!(
            export_matches_wavefront,
            "export composite must match strip ED, not isolated tiles"
        );
    }

    #[test]
    fn incomplete_raw_after_force_drop() {
        let w = 300u32;
        let h = 300u32;
        let buf = solid_f32(w, h, [0.5, 0.5, 0.5, 1.0]);
        let cache = TileCache::new(50_000_000);
        decompose_image_to_tiles(&buf, w, h, 1, 1, &cache).unwrap();

        let layer = Layer::new(LayerId::new(1), LayerKind::Raster, w, h);
        force_drop_raw_tile(&cache, 1, LayerId::new(1), 1, 1);

        let err = assemble_layer_png(&cache, &layer, w, h, 1).unwrap_err();
        assert_eq!(
            err,
            ProjectError::IncompleteRaw {
                doc_id: 1,
                layer_id: 1
            }
        );
    }

    /// Palette export must use strip ED (not restart every tile).
    #[test]
    fn processed_export_propagates_ed_residuals_with_palette() {
        use crate::document::Document;
        use crate::filter::{
            DitherColorMode, DitherModeV2, DitherParamsV2, FilterInstance, FilterKind,
            FilterParams, PaletteDitherMode,
        };
        use crate::filters::apply::apply_filter_to_tile;
        use crate::types::DocumentId;
        use engine_color::palette::LinearColor;
        use engine_color::palette_cache::PaletteKdCache;
        use engine_color::palette_lut::PaletteLutCache;
        use engine_color::threshold_map::ThresholdMapCache;

        let w = 512u32;
        let h = 256u32;
        let buf = solid_f32(w, h, [0.45, 0.45, 0.45, 1.0]);
        let cache = TileCache::new(50_000_000);
        decompose_image_to_tiles(&buf, w, h, 1, 1, &cache).unwrap();

        let mut doc = Document::new(DocumentId::new(1), w, h);
        let palette_id = doc.add_palette(
            "BW".into(),
            vec![
                LinearColor {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                },
                LinearColor {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                },
            ],
        );
        let mut layer = Layer::new(LayerId::new(1), LayerKind::Raster, w, h);
        let mut filter = FilterInstance::new(
            FilterKind::Dither,
            FilterParams::DitherV2(DitherParamsV2 {
                mode: DitherModeV2::FloydSteinberg,
                levels: 2,
                threshold_scale: 1.0,
                pixel_size: 1,
                color_mode: DitherColorMode::Rgb,
                palette_id: Some(palette_id),
                palette_dither_mode: PaletteDitherMode::Strict,
                ..Default::default()
            }),
        );
        filter.algorithm_id = Some("floyd_steinberg".into());
        layer.filters.push(filter);
        doc.root.push(LayerNode::Leaf(layer.clone()));

        let exported = build_processed_composite_rgba8(&cache, &doc).unwrap();
        let raw_10 = cache
            .get_entry(TileKey {
                doc: 1,
                layer: 1,
                coord: TileCoord {
                    level: 0,
                    x: 1,
                    y: 0,
                },
                stage: CacheStage::Raw,
            })
            .unwrap();
        let pc = PaletteKdCache::new();
        let lc = PaletteLutCache::new();
        let tc = ThresholdMapCache::new();
        let isolated = apply_filter_to_tile(
            raw_10.as_ref(),
            &layer,
            TileCoord {
                level: 0,
                x: 1,
                y: 0,
            },
            &pc,
            &lc,
            &tc,
            &doc,
        )
        .unwrap();

        let mut differs = false;
        for ly in 0..TILE_SIZE {
            for lx in 0..8 {
                let dst = ((ly * w + TILE_SIZE + lx) * 4) as usize;
                let exp = exported[dst] as f32 / 255.0;
                if (exp - isolated.at(HALO + lx, HALO + ly, 0)).abs() > 1.5 / 255.0 {
                    differs = true;
                }
            }
        }
        assert!(
            differs,
            "palette export must differ from isolated per-tile ED at the seam"
        );
    }

    /// FS under Glitch must still use strip ED (stacked path, not single-filter-only).
    #[test]
    fn processed_export_strip_ed_when_stacked_with_glitch() {
        use crate::document::Document;
        use crate::filter::{
            DitherColorMode, DitherModeV2, DitherParamsV2, FilterInstance, FilterKind, FilterParams,
        };
        use crate::filters::apply::apply_filter_to_tile;
        use crate::filters::glitch::{GlitchParams, GlitchSubOp};
        use crate::types::DocumentId;
        use engine_color::palette_cache::PaletteKdCache;
        use engine_color::palette_lut::PaletteLutCache;
        use engine_color::threshold_map::ThresholdMapCache;

        let w = 512u32;
        let h = 256u32;
        let buf = solid_f32(w, h, [0.42, 0.42, 0.42, 1.0]);
        let cache = TileCache::new(50_000_000);
        decompose_image_to_tiles(&buf, w, h, 1, 1, &cache).unwrap();

        let mut layer = Layer::new(LayerId::new(1), LayerKind::Raster, w, h);
        // Panel top → bottom: Glitch then FS. Apply order is reverse: FS then Glitch.
        layer.filters.push(FilterInstance::new(
            FilterKind::Glitch,
            FilterParams::Glitch(GlitchParams {
                seed: 7,
                channel_swap: GlitchSubOp {
                    enabled: true,
                    amount: 35.0,
                },
                ..GlitchParams::default()
            }),
        ));
        layer.filters.push(FilterInstance::new(
            FilterKind::Dither,
            FilterParams::DitherV2(DitherParamsV2 {
                mode: DitherModeV2::FloydSteinberg,
                levels: 4,
                threshold_scale: 1.0,
                pixel_size: 1,
                color_mode: DitherColorMode::Rgb,
                palette_id: None,
                ..Default::default()
            }),
        ));
        assert!(
            crate::filters::layer_needs_ed_strip(&layer),
            "stacked FS+Glitch must take the ED strip path"
        );

        let mut doc = Document::new(DocumentId::new(1), w, h);
        doc.root.push(LayerNode::Leaf(layer.clone()));

        let exported = build_processed_composite_rgba8(&cache, &doc).unwrap();
        let raw_10 = cache
            .get_entry(TileKey {
                doc: 1,
                layer: 1,
                coord: TileCoord {
                    level: 0,
                    x: 1,
                    y: 0,
                },
                stage: CacheStage::Raw,
            })
            .unwrap();
        let pc = PaletteKdCache::new();
        let lc = PaletteLutCache::new();
        let tc = ThresholdMapCache::new();
        let isolated = apply_filter_to_tile(
            raw_10.as_ref(),
            &layer,
            TileCoord {
                level: 0,
                x: 1,
                y: 0,
            },
            &pc,
            &lc,
            &tc,
            &doc,
        )
        .unwrap();

        let mut differs = false;
        for ly in 0..TILE_SIZE {
            for lx in 0..8 {
                let dst = ((ly * w + TILE_SIZE + lx) * 4) as usize;
                let exp = exported[dst] as f32 / 255.0;
                if (exp - isolated.at(HALO + lx, HALO + ly, 0)).abs() > 1.5 / 255.0 {
                    differs = true;
                }
            }
        }
        assert!(
            differs,
            "stacked FS+Glitch export must use strip ED (differ from isolated tiles at seam)"
        );
    }

    #[test]
    fn soft_size_helper() {
        assert!(soft_size_warning(8192, 8192, 1));
        assert!(!soft_size_warning(64, 64, 1));
    }

    /// Export must be byte-identical with Soft proof on vs off (display-only).
    #[test]
    fn export_identity_ignores_soft_proof() {
        use crate::document::Document;
        use crate::types::DocumentId;
        use engine_color::{SoftProofConfig, SoftProofIntent};
        use sha2::{Digest, Sha256};

        let w = 64u32;
        let h = 64u32;
        let buf = solid_f32(w, h, [0.3, 0.5, 0.7, 1.0]);
        let cache = TileCache::new(50_000_000);
        decompose_image_to_tiles(&buf, w, h, 1, 1, &cache).unwrap();

        let layer = Layer::new(LayerId::new(1), LayerKind::Raster, w, h);
        let mut doc = Document::new(DocumentId::new(1), w, h);
        doc.root.push(LayerNode::Leaf(layer));

        doc.soft_proof = SoftProofConfig {
            enabled: false,
            ..SoftProofConfig::default()
        };
        let off = build_processed_composite_rgba8(&cache, &doc).unwrap();

        doc.soft_proof = SoftProofConfig {
            enabled: true,
            profile_id: "import:test-only-not-applied-on-export".into(),
            intent: SoftProofIntent::Relative,
            bpc: true,
            profile_display_name: Some("Imported ICC".into()),
        };
        let on = build_processed_composite_rgba8(&cache, &doc).unwrap();

        let hash = |b: &[u8]| {
            let mut h = Sha256::new();
            h.update(b);
            format!("{:x}", h.finalize())
        };
        assert_eq!(
            hash(&off),
            hash(&on),
            "export bytes must be identical with soft proof on vs off"
        );
    }
}
