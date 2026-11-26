//! Early size gate: oversized declared dims refuse before pixel decode.

use engine_project::serialize::archive::{create_dither_archive, MIME_DYPROJ};
use engine_project::serialize::{
    open_project_from_bytes_with_limits, peek_dyproj_dimensions, DocumentSizeGate, ProjectError,
};
use engine_project::types::DocumentId;
use engine_tiles::TileCache;
use std::time::Instant;

fn minimal_manifest(width: u32, height: u32) -> String {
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

fn document_json(width: u32, height: u32) -> String {
    format!(
        r#"{{
  "id": 1,
  "width": {width},
  "height": {height},
  "color_profile": "SRgb",
  "root": [],
  "palettes": []
}}"#
    )
}

fn craft_dyproj(width: u32, height: u32) -> Vec<u8> {
    let manifest = minimal_manifest(width, height);
    let document = document_json(width, height);
    create_dither_archive(
        MIME_DYPROJ,
        &[
            ("manifest.json", manifest.as_bytes()),
            ("document.json", document.as_bytes()),
        ],
    )
    .expect("zip")
}

#[test]
fn peek_reads_manifest_dimensions() {
    let zip = craft_dyproj(1920, 1080);
    let (w, h) = peek_dyproj_dimensions(&zip).expect("peek");
    assert_eq!((w, h), (1920, 1080));
}

#[test]
fn oversized_declared_dims_rejected_quickly() {
    // Declared 65535² — must refuse from manifest before any tile/f32 work.
    let zip = craft_dyproj(65535, 65535);
    let gate = DocumentSizeGate::from_max_dimension(8192);
    let staging = TileCache::new(8 * 1024 * 1024);
    let start = Instant::now();
    let err = open_project_from_bytes_with_limits(&zip, &staging, DocumentId::new(1), gate)
        .expect_err("must refuse");
    let elapsed = start.elapsed();
    assert!(
        matches!(
            err,
            ProjectError::DocumentTooLarge {
                width: 65535,
                height: 65535,
                max_side: 8192,
                ..
            }
        ),
        "{err:?}"
    );
    assert!(
        elapsed.as_millis() < 2_000,
        "oversized refuse took {elapsed:?} (expected quick header path)"
    );
    assert!(
        staging.entries.is_empty(),
        "must not allocate Raw tiles on refuse"
    );
}

#[test]
fn legacy_manifest_without_dims_uses_document_json() {
    let document = document_json(64, 48);
    let manifest = r#"{
  "format_version": 1,
  "kind": "dyproj",
  "app_version": "0.2.0",
  "created_at": "t",
  "modified_at": "t"
}"#;
    let zip = create_dither_archive(
        MIME_DYPROJ,
        &[
            ("manifest.json", manifest.as_bytes()),
            ("document.json", document.as_bytes()),
        ],
    )
    .unwrap();
    let (w, h) = peek_dyproj_dimensions(&zip).expect("legacy peek");
    assert_eq!((w, h), (64, 48));
}

#[test]
fn panorama_within_gate_passes_validation_path() {
    let zip = craft_dyproj(32768, 1000);
    let gate = DocumentSizeGate::product_max();
    // Empty root → open succeeds without layer PNG decode.
    let staging = TileCache::new(8 * 1024 * 1024);
    let opened =
        open_project_from_bytes_with_limits(&zip, &staging, DocumentId::new(1), gate).unwrap();
    assert_eq!(opened.document.width, 32768);
    assert_eq!(opened.document.height, 1000);
}
