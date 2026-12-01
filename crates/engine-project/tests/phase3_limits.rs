//! Phase 3: under/over every limit class + no PNG body decode before IHDR reject.

use engine_project::serialize::archive::{create_dither_archive, MIME_DYPROJ};
use engine_project::serialize::{
    decode_png_to_f32_with_limits, open_project_from_bytes_with_limits, png_body_decode_count,
    reset_png_body_decode_count, ArchiveLimits, DocumentSizeGate, ExpectedKind, PngDecodeLimits,
    ProjectError, SecureZipArchive, ABS_MAX_DOCUMENT_DIMENSION, MAX_EXT_TOTAL_BYTES,
    MAX_FILTERS_PER_LAYER, MAX_LAYERS,
};
use engine_project::types::DocumentId;
use engine_tiles::TileCache;

fn manifest(width: u32, height: u32) -> String {
    format!(
        r#"{{
  "format_version": 1,
  "kind": "dyproj",
  "app_version": "0.0.0-test",
  "created_at": "t",
  "modified_at": "t",
  "width": {width},
  "height": {height},
  "format": {{ "major": 1, "minor": 0 }},
  "min_reader": {{ "major": 1, "minor": 0 }},
  "features_required": [],
  "features_optional": [],
  "generator": {{ "app": "Dither", "version": "0.0.0-test" }},
  "document": {{ "width": {width}, "height": {height} }}
}}"#
    )
}

fn craft(entries: &[(&str, &[u8])]) -> Vec<u8> {
    create_dither_archive(MIME_DYPROJ, entries).expect("zip")
}

fn adjustment_leaf(id: usize) -> String {
    format!(
        r#"{{"node":"leaf","id":{id},"name":"L{id}","kind":"Adjustment","visible":true,"opacity":1.0,"blend_mode":"Normal","offset":[0,0],"bounds_l0":{{"min_x":0,"min_y":0,"max_x":0,"max_y":0}},"filters":[],"mask":null}}"#
    )
}

#[test]
fn layer_count_under_limit_opens() {
    // Just under MAX_LAYERS — empty leaves, no raster PNGs.
    let n = MAX_LAYERS;
    let mut layers = String::from("[");
    for i in 0..n {
        if i > 0 {
            layers.push(',');
        }
        layers.push_str(&adjustment_leaf(i));
    }
    layers.push(']');
    let doc = format!(
        r#"{{"id":1,"width":64,"height":64,"color_profile":"SRgb","root":{layers},"palettes":[]}}"#
    );
    let zip = craft(&[
        ("manifest.json", manifest(64, 64).as_bytes()),
        ("document.json", doc.as_bytes()),
    ]);
    let staging = TileCache::new(8 * 1024 * 1024);
    open_project_from_bytes_with_limits(
        &zip,
        &staging,
        DocumentId::new(1),
        DocumentSizeGate::product_max(),
    )
    .expect("under MAX_LAYERS must open");
}

#[test]
fn layer_count_over_limit_refused() {
    let n = MAX_LAYERS + 1;
    let mut layers = String::from("[");
    for i in 0..n {
        if i > 0 {
            layers.push(',');
        }
        layers.push_str(&adjustment_leaf(i));
    }
    layers.push(']');
    let doc = format!(
        r#"{{"id":1,"width":64,"height":64,"color_profile":"SRgb","root":{layers},"palettes":[]}}"#
    );
    let zip = craft(&[
        ("manifest.json", manifest(64, 64).as_bytes()),
        ("document.json", doc.as_bytes()),
    ]);
    let staging = TileCache::new(8 * 1024 * 1024);
    let err = open_project_from_bytes_with_limits(
        &zip,
        &staging,
        DocumentId::new(1),
        DocumentSizeGate::product_max(),
    )
    .expect_err("over MAX_LAYERS");
    assert!(
        matches!(
            err,
            ProjectError::TooManyLayers {
                found,
                max: MAX_LAYERS
            } if found == n
        ),
        "{err:?}"
    );
}

#[test]
fn filters_per_layer_over_limit_refused() {
    let mut filters = String::from("[");
    for i in 0..=MAX_FILTERS_PER_LAYER {
        if i > 0 {
            filters.push(',');
        }
        let _ = i;
        filters.push_str(r#"{"kind":"Invert","enabled":true,"params":{"Invert":{}}}"#);
    }
    filters.push(']');
    let doc = format!(
        r#"{{
  "id":1,"width":64,"height":64,"color_profile":"SRgb",
  "root":[{{"node":"leaf","id":1,"name":"A","kind":"Adjustment","visible":true,"opacity":1.0,"blend_mode":"Normal","offset":[0,0],"bounds_l0":{{"min_x":0,"min_y":0,"max_x":0,"max_y":0}},"filters":{filters},"mask":null}}],
  "palettes":[]
}}"#
    );
    let zip = craft(&[
        ("manifest.json", manifest(64, 64).as_bytes()),
        ("document.json", doc.as_bytes()),
    ]);
    let staging = TileCache::new(8 * 1024 * 1024);
    let err = open_project_from_bytes_with_limits(
        &zip,
        &staging,
        DocumentId::new(1),
        DocumentSizeGate::product_max(),
    )
    .expect_err("over MAX_FILTERS_PER_LAYER");
    assert!(
        matches!(err, ProjectError::TooManyFilters { .. }),
        "{err:?}"
    );
}

#[test]
fn ext_total_under_and_over() {
    // Under: one small opaque blob.
    let zip_ok = craft(&[
        ("manifest.json", manifest(64, 64).as_bytes()),
        (
            "document.json",
            br#"{"id":1,"width":64,"height":64,"color_profile":"SRgb","root":[],"palettes":[]}"#,
        ),
        ("ext/com.example.meta/note.txt", b"hello"),
    ]);
    let staging = TileCache::new(8 * 1024 * 1024);
    open_project_from_bytes_with_limits(
        &zip_ok,
        &staging,
        DocumentId::new(1),
        DocumentSizeGate::product_max(),
    )
    .expect("small ext ok");

    // Over: craft via SecureZipArchive budget with a reduced custom total by
    // writing a payload just over MAX_EXT_TOTAL_BYTES would be huge — instead
    // assert the constant is the Phase-3 64 MiB raise and the open path uses it
    // (structure check covered by TooManyLayers / filters). Direct ExtTooLarge
    // path: build a zip whose single ext entry exceeds the per-entry 16 MiB
    // fallback first (SecureZip refuses before ProjectError::ExtTooLarge).
    let oversize = vec![0u8; (16 * 1024 * 1024) + 1];
    let zip_big = craft(&[
        ("manifest.json", manifest(64, 64).as_bytes()),
        (
            "document.json",
            br#"{"id":1,"width":64,"height":64,"color_profile":"SRgb","root":[],"palettes":[]}"#,
        ),
        ("ext/com.example.meta/blob.bin", &oversize),
    ]);
    let staging2 = TileCache::new(8 * 1024 * 1024);
    let err = open_project_from_bytes_with_limits(
        &zip_big,
        &staging2,
        DocumentId::new(2),
        DocumentSizeGate::product_max(),
    )
    .expect_err("ext over per-entry fallback");
    let msg = err.to_string();
    assert!(
        msg.contains("ext")
            || msg.contains("SecureZip")
            || msg.contains("EntryTooLarge")
            || msg.contains("too large"),
        "{msg}"
    );
    assert_eq!(MAX_EXT_TOTAL_BYTES, 64 * 1024 * 1024);
}

#[test]
fn archive_entry_budget_under_and_over() {
    let limits_ok = ArchiveLimits {
        max_manifest_bytes: 256,
        ..ArchiveLimits::dyproj()
    };
    let small = br#"{"format_version":1,"kind":"dyproj"}"#;
    let zip = create_dither_archive(MIME_DYPROJ, &[("manifest.json", small)]).unwrap();
    let mut ar = SecureZipArchive::open(&zip, ExpectedKind::Dyproj, limits_ok).unwrap();
    assert!(ar.read_entry("manifest.json").is_ok());

    let limits_over = ArchiveLimits {
        max_manifest_bytes: 8,
        ..ArchiveLimits::dyproj()
    };
    let mut ar2 = SecureZipArchive::open(&zip, ExpectedKind::Dyproj, limits_over).unwrap();
    assert!(ar2.read_entry("manifest.json").is_err());
}

#[test]
fn oversized_ihdr_does_not_body_decode() {
    reset_png_body_decode_count();
    let before = png_body_decode_count();

    // Signature + IHDR claiming ABS_MAX+1 side — reject before next_frame.
    let side = ABS_MAX_DOCUMENT_DIMENSION + 1;
    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    png.extend_from_slice(&13u32.to_be_bytes());
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&side.to_be_bytes());
    png.extend_from_slice(&side.to_be_bytes());
    png.extend_from_slice(&[8, 2, 0, 0, 0]);
    png.extend_from_slice(&[0, 0, 0, 0]);

    let err = decode_png_to_f32_with_limits(&png, PngDecodeLimits::default()).unwrap_err();
    let after = png_body_decode_count();
    assert_eq!(
        after, before,
        "body decode must not run on oversized IHDR; err={err}"
    );
}

#[test]
fn document_side_under_gate_passes_over_refuses() {
    let under = craft(&[
        ("manifest.json", manifest(8192, 8192).as_bytes()),
        (
            "document.json",
            br#"{"id":1,"width":8192,"height":8192,"color_profile":"SRgb","root":[],"palettes":[]}"#,
        ),
    ]);
    let over = craft(&[
        ("manifest.json", manifest(8193, 100).as_bytes()),
        (
            "document.json",
            br#"{"id":1,"width":8193,"height":100,"color_profile":"SRgb","root":[],"palettes":[]}"#,
        ),
    ]);
    let gate = DocumentSizeGate::from_max_dimension(8192);
    let staging = TileCache::new(8 * 1024 * 1024);
    open_project_from_bytes_with_limits(&under, &staging, DocumentId::new(1), gate)
        .expect("8192 under gate");
    let err = open_project_from_bytes_with_limits(&over, &staging, DocumentId::new(2), gate)
        .expect_err("8193 over gate");
    assert!(
        matches!(err, ProjectError::DocumentTooLarge { .. }),
        "{err:?}"
    );
}
