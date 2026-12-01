//! Phase 4: missing soft-proof profile never fails open; fields round-trip.

use engine_color::{SoftProofConfig, SoftProofIntent};
use engine_project::serialize::archive::{create_dither_archive, MIME_DYPROJ};
use engine_project::serialize::{
    open_project_from_bytes_with_limits, save_project_to_bytes, DocumentSizeGate,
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
  "format": {{ "major": 1, "minor": 1 }},
  "min_reader": {{ "major": 1, "minor": 1 }},
  "features_required": ["soft-proof"],
  "features_optional": [],
  "generator": {{ "app": "Dither", "version": "0.0.0-test" }},
  "document": {{ "width": {width}, "height": {height} }}
}}"#
    )
}

#[test]
fn open_with_unknown_import_profile_succeeds() {
    let profile_id =
        "import:deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef";
    let doc = format!(
        r#"{{
  "id": 1,
  "width": 64,
  "height": 64,
  "color_profile": "SRgb",
  "root": [],
  "palettes": [],
  "soft_proof": {{
    "enabled": true,
    "profile_id": "{profile_id}",
    "intent": "relative",
    "bpc": true,
    "profile_display_name": "Missing Fixture ICC"
  }}
}}"#
    );
    let zip = create_dither_archive(
        MIME_DYPROJ,
        &[
            ("manifest.json", manifest(64, 64).as_bytes()),
            ("document.json", doc.as_bytes()),
        ],
    )
    .unwrap();
    let staging = TileCache::new(8 * 1024 * 1024);
    let opened = open_project_from_bytes_with_limits(
        &zip,
        &staging,
        DocumentId::new(1),
        DocumentSizeGate::product_max(),
    )
    .expect("missing ICC must not refuse open");
    // Loader preserves the reference; app-layer sanitize clears `enabled`.
    assert_eq!(opened.document.soft_proof.profile_id, profile_id);
    assert_eq!(
        opened.document.soft_proof.profile_display_name.as_deref(),
        Some("Missing Fixture ICC")
    );
    assert!(opened.document.soft_proof.enabled);
}

#[test]
fn missing_profile_round_trips_on_save() {
    let staging = TileCache::new(8 * 1024 * 1024);
    let mut opened = {
        let profile_id =
            "import:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let doc = format!(
            r#"{{
  "id": 1,
  "width": 32,
  "height": 32,
  "color_profile": "SRgb",
  "root": [],
  "palettes": [],
  "soft_proof": {{
    "enabled": false,
    "profile_id": "{profile_id}",
    "intent": "perceptual",
    "bpc": false,
    "profile_display_name": "Offline Press"
  }}
}}"#
        );
        let zip = create_dither_archive(
            MIME_DYPROJ,
            &[
                ("manifest.json", manifest(32, 32).as_bytes()),
                ("document.json", doc.as_bytes()),
            ],
        )
        .unwrap();
        open_project_from_bytes_with_limits(
            &zip,
            &staging,
            DocumentId::new(7),
            DocumentSizeGate::product_max(),
        )
        .unwrap()
    };
    // Simulate app sanitize: proof off, keep id + display name.
    opened.document.soft_proof.enabled = false;
    assert_eq!(
        opened.document.soft_proof,
        SoftProofConfig {
            enabled: false,
            profile_id: "import:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                .into(),
            intent: SoftProofIntent::Perceptual,
            bpc: false,
            profile_display_name: Some("Offline Press".into()),
        }
    );

    let saved = save_project_to_bytes(&opened.document, &staging, "0.0.0-test", |_| {
        Err(engine_project::serialize::ProjectError::MissingEntry(
            "no threshold".into(),
        ))
    })
    .expect("save");
    let staging2 = TileCache::new(8 * 1024 * 1024);
    let again = open_project_from_bytes_with_limits(
        &saved.zip_bytes,
        &staging2,
        DocumentId::new(8),
        DocumentSizeGate::product_max(),
    )
    .expect("re-open");
    assert_eq!(
        again.document.soft_proof.profile_display_name.as_deref(),
        Some("Offline Press")
    );
    assert!(again
        .document
        .soft_proof
        .profile_id
        .starts_with("import:aaaaaaaa"));
    assert!(!again.document.soft_proof.enabled);
}
