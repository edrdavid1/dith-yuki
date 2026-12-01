//! Phase 2 open/save state machine (file-fix.md).
//!
//! - New reader opens old goldens (1.0–1.3).
//! - Unknown optional fields preserved on round trip.
//! - Unknown required feature → open read-only (not refuse).
//! - Major too high → refuse, no partial load.

use engine_project::serialize::archive::{create_dither_archive, ZipArchiveReader};
use engine_project::serialize::MIME_DYPROJ;
use engine_project::serialize::{
    open_project_from_bytes, save_project_to_bytes, write_project_to_bytes, FormatVersion,
    ProjectError, ProjectWriteOptions, ReadOnlyReason, SUPPORTED_FORMAT,
};
use engine_project::types::DocumentId;
use engine_tiles::TileCache;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn open(bytes: &[u8]) -> Result<engine_project::serialize::OpenProjectResult, ProjectError> {
    let staging = TileCache::new(32 * 1024 * 1024);
    open_project_from_bytes(bytes, &staging, DocumentId::new(1))
}

#[test]
fn new_reader_opens_all_phase1_goldens() {
    let rels = [
        "dyproj/v1/minimal.dyproj",
        "dyproj/v1.1/soft-proof.dyproj",
        "dyproj/v1.2/blocked-fs.dyproj",
        "dyproj/v1.3/gamedev.dyproj",
    ];
    for rel in rels {
        let bytes = fs::read(fixtures_root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let opened = open(&bytes).unwrap_or_else(|e| panic!("{rel} must open: {e}"));
        assert!(
            !opened.migrated,
            "{rel} should not be migrated on v1 ladder"
        );
        assert!(
            opened.read_only.is_none(),
            "{rel} should be writable on current app"
        );
    }
}

#[test]
fn unknown_optional_field_preserved_on_round_trip() {
    let bytes = fs::read(fixtures_root().join("dyproj/v1/minimal.dyproj")).unwrap();
    let staging = TileCache::new(32 * 1024 * 1024);
    let opened = open_project_from_bytes(&bytes, &staging, DocumentId::new(1)).unwrap();

    let mut doc = opened.document;
    doc.extra
        .insert("phase2_canary_optional".into(), json!({"v": 1}));

    let mut opts = ProjectWriteOptions::normal();
    opts.timestamp = Some("2026-11-26T12:00:00Z".into());
    let saved = write_project_to_bytes(&doc, &staging, "2.0.6", |_| unreachable!(), &opts).unwrap();

    let staging2 = TileCache::new(32 * 1024 * 1024);
    let opened2 = open_project_from_bytes(&saved.zip_bytes, &staging2, DocumentId::new(2)).unwrap();
    assert_eq!(
        opened2.document.extra.get("phase2_canary_optional"),
        Some(&json!({"v": 1}))
    );
}

#[test]
fn unknown_required_feature_opens_read_only() {
    let base = fs::read(fixtures_root().join("dyproj/v1/minimal.dyproj")).unwrap();
    let mut reader = ZipArchiveReader::open(&base).unwrap();
    let mut man: serde_json::Value =
        serde_json::from_slice(&reader.read_entry("manifest.json").unwrap()).unwrap();
    man["features_required"] = json!(["totally-unknown-phase2"]);
    // Keep min_reader within support so the soft path is feature-based.
    man["format"] = json!({ "major": 1, "minor": 0 });
    man["min_reader"] = json!({ "major": 1, "minor": 0 });

    let document = reader.read_entry("document.json").unwrap();
    let mut entries: Vec<(String, Vec<u8>)> = vec![
        (
            "manifest.json".into(),
            serde_json::to_vec_pretty(&man).unwrap(),
        ),
        ("document.json".into(), document),
    ];
    for name in reader.entry_names() {
        if name == "manifest.json" || name == "document.json" || name == "mimetype" {
            continue;
        }
        if let Ok(b) = reader.read_entry(&name) {
            entries.push((name, b));
        }
    }
    let refs: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let zip = create_dither_archive(MIME_DYPROJ, &refs).unwrap();

    let opened = open(&zip).expect("must open read-only, not refuse");
    match opened.read_only {
        Some(ReadOnlyReason::UnknownRequiredFeatures(ids)) => {
            assert_eq!(ids, vec!["totally-unknown-phase2"]);
        }
        other => panic!("expected UnknownRequiredFeatures, got {other:?}"),
    }
    assert!(!opened.migrated);
    assert_eq!(opened.document.width, 32);
}

#[test]
fn major_too_high_refuses_without_partial_load() {
    let base = fs::read(fixtures_root().join("dyproj/v1/minimal.dyproj")).unwrap();
    let mut reader = ZipArchiveReader::open(&base).unwrap();
    let mut man: serde_json::Value =
        serde_json::from_slice(&reader.read_entry("manifest.json").unwrap()).unwrap();
    man["format_version"] = json!(9);
    man["format"] = json!({ "major": 9, "minor": 0 });
    man["min_reader"] = json!({ "major": 9, "minor": 0 });

    let document = reader.read_entry("document.json").unwrap();
    let man_bytes = serde_json::to_vec_pretty(&man).unwrap();
    let zip = create_dither_archive(
        MIME_DYPROJ,
        &[
            ("manifest.json", man_bytes.as_slice()),
            ("document.json", document.as_slice()),
        ],
    )
    .unwrap();

    let err = open(&zip).expect_err("major 9 must refuse");
    assert!(
        matches!(
            err,
            ProjectError::NeedsNewerApp { .. } | ProjectError::UnsupportedVersion { .. }
        ),
        "{err:?}"
    );
}

#[test]
fn newer_minor_same_major_is_read_only() {
    assert_eq!(SUPPORTED_FORMAT.major, 1);
    let base = fs::read(fixtures_root().join("dyproj/v1/minimal.dyproj")).unwrap();
    let mut reader = ZipArchiveReader::open(&base).unwrap();
    let mut man: serde_json::Value =
        serde_json::from_slice(&reader.read_entry("manifest.json").unwrap()).unwrap();
    let bump = SUPPORTED_FORMAT.minor + 1;
    man["format"] = json!({ "major": 1, "minor": bump });
    man["min_reader"] = json!({ "major": 1, "minor": bump });
    man["format_version"] = json!(1);

    let document = reader.read_entry("document.json").unwrap();
    let man_bytes = serde_json::to_vec_pretty(&man).unwrap();
    let mut entries: Vec<(String, Vec<u8>)> = vec![
        ("manifest.json".into(), man_bytes),
        ("document.json".into(), document),
    ];
    for name in reader.entry_names() {
        if name == "manifest.json" || name == "document.json" || name == "mimetype" {
            continue;
        }
        if let Ok(b) = reader.read_entry(&name) {
            entries.push((name, b));
        }
    }
    let refs: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let zip = create_dither_archive(MIME_DYPROJ, &refs).unwrap();

    let opened = open(&zip).expect("same-major newer minor opens read-only");
    assert!(matches!(
        opened.read_only,
        Some(ReadOnlyReason::NewerMinor {
            required: FormatVersion { major: 1, .. },
            ..
        })
    ));
}

#[test]
fn save_round_trip_clears_nothing_on_fresh_v1() {
    // Sanity: ordinary save of a writable open stays writable.
    let bytes = fs::read(fixtures_root().join("dyproj/v1.1/soft-proof.dyproj")).unwrap();
    let staging = TileCache::new(32 * 1024 * 1024);
    let opened = open_project_from_bytes(&bytes, &staging, DocumentId::new(1)).unwrap();
    assert!(opened.read_only.is_none());
    let saved = save_project_to_bytes(&opened.document, &staging, "2.0.6", |_| {
        Err(ProjectError::Io("n/a".into()))
    })
    .unwrap();
    let staging2 = TileCache::new(32 * 1024 * 1024);
    let again = open_project_from_bytes(&saved.zip_bytes, &staging2, DocumentId::new(2)).unwrap();
    assert!(again.read_only.is_none());
}
