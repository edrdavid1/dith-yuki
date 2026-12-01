//! Golden fixtures for format minors 1.0–1.3 (Phase 1 release contract).
//!
//! - `dyproj/v1/minimal.dyproj` remains the locked 1.0 golden (see `golden_v1.rs`).
//! - New minors live under `dyproj/v1.{1,2,3}/` and are hashed in `SHA256SUMS`.
//!
//! Generate once:
//! `GENERATE_GOLDEN_MINORS=1 cargo test -p engine-project --test golden_minors generate_golden_minor_fixtures -- --ignored --nocapture`

use engine_color::{SoftProofConfig, SoftProofIntent};
use engine_project::document::Document;
use engine_project::filter::{
    DitherModeV2, DitherParamsV2, FilterInstance, FilterKind, FilterParams,
};
use engine_project::gamedev::{GamedevContext, GamedevJob};
use engine_project::layer::{Layer, LayerNode};
use engine_project::serialize::archive::ZipArchiveReader;
use engine_project::serialize::{
    open_project_from_bytes, write_project_to_bytes, FormatVersion, ProjectError,
    ProjectWriteOptions,
};
use engine_project::types::{DocumentId, LayerId, LayerKind};
use engine_tiles::decompose::decompose_image_to_tiles;
use engine_tiles::TileCache;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

const FIXED_TS: &str = "2026-11-26T00:00:00Z";
const APP_VERSION: &str = "2.0.6";

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn base_doc_and_cache() -> Result<(Document, TileCache), ProjectError> {
    let w = 32u32;
    let h = 24u32;
    let mut rgba = vec![0.0f32; (w * h * 4) as usize];
    for i in 0..(w * h) as usize {
        let t = (i as f32) / (w * h) as f32;
        rgba[i * 4] = t;
        rgba[i * 4 + 1] = 0.25;
        rgba[i * 4 + 2] = 1.0 - t;
        rgba[i * 4 + 3] = 1.0;
    }
    let cache = TileCache::new(50_000_000);
    decompose_image_to_tiles(&rgba, w, h, 1, 1, &cache)
        .map_err(|e| ProjectError::Codec(format!("decompose: {e}")))?;

    let mut doc = Document::new(DocumentId::new(1), w, h);
    let mut layer = Layer::new(LayerId::new(1), LayerKind::Raster, w, h);
    layer.name = "Background".into();
    doc.root.push(LayerNode::Leaf(layer));
    Ok((doc, cache))
}

fn write_opts() -> ProjectWriteOptions {
    let mut opts = ProjectWriteOptions::normal();
    opts.timestamp = Some(FIXED_TS.into());
    opts
}

fn save(doc: &Document, cache: &TileCache) -> Result<Vec<u8>, ProjectError> {
    let saved = write_project_to_bytes(
        doc,
        cache,
        APP_VERSION,
        |_| Err(ProjectError::Io("no custom png in golden minors".into())),
        &write_opts(),
    )?;
    Ok(saved.zip_bytes)
}

fn build_v1_1_soft_proof() -> Result<Vec<u8>, ProjectError> {
    let (mut doc, cache) = base_doc_and_cache()?;
    if let LayerNode::Leaf(layer) = &mut doc.root[0] {
        layer.filters.push(FilterInstance::new(
            FilterKind::Dither,
            FilterParams::DitherV2(DitherParamsV2 {
                mode: DitherModeV2::Bayer4x4,
                levels: 4,
                ..DitherParamsV2::default()
            }),
        ));
    }
    doc.soft_proof = SoftProofConfig {
        enabled: true,
        profile_id: "import:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
            .into(),
        intent: SoftProofIntent::Relative,
        bpc: true,
        profile_display_name: Some("Fixture ICC".into()),
    };
    save(&doc, &cache)
}

fn build_v1_2_blocked_fs() -> Result<Vec<u8>, ProjectError> {
    let (mut doc, cache) = base_doc_and_cache()?;
    if let LayerNode::Leaf(layer) = &mut doc.root[0] {
        layer.filters.push(FilterInstance::new(
            FilterKind::Dither,
            FilterParams::DitherV2(DitherParamsV2 {
                mode: DitherModeV2::BlockedFs,
                levels: 2,
                ..DitherParamsV2::default()
            }),
        ));
    }
    save(&doc, &cache)
}

fn build_v1_3_gamedev() -> Result<Vec<u8>, ProjectError> {
    let (mut doc, cache) = base_doc_and_cache()?;
    if let LayerNode::Leaf(layer) = &mut doc.root[0] {
        layer.filters.push(FilterInstance::new(
            FilterKind::Dither,
            FilterParams::DitherV2(DitherParamsV2 {
                mode: DitherModeV2::Bayer4x4,
                levels: 4,
                ..DitherParamsV2::default()
            }),
        ));
    }
    doc.gamedev = GamedevContext {
        job: GamedevJob::Tile,
        ..GamedevContext::default()
    };
    save(&doc, &cache)
}

fn read_manifest_format(zip: &[u8]) -> (FormatVersion, FormatVersion, Vec<String>) {
    let mut reader = ZipArchiveReader::open(zip).expect("zip");
    let man: serde_json::Value =
        serde_json::from_slice(&reader.read_entry("manifest.json").unwrap()).unwrap();
    let major = man
        .get("format")
        .and_then(|f| f.get("major"))
        .and_then(|v| v.as_u64())
        .or_else(|| man.get("format_version").and_then(|v| v.as_u64()))
        .unwrap() as u32;
    let minor = man
        .get("format")
        .and_then(|f| f.get("minor"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let format = FormatVersion { major, minor };
    let min_reader = match man.get("min_reader") {
        Some(mr) => FormatVersion {
            major: mr["major"].as_u64().unwrap() as u32,
            minor: mr["minor"].as_u64().unwrap_or(0) as u32,
        },
        None => format,
    };
    let features: Vec<String> = man
        .get("features_required")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    (format, min_reader, features)
}

#[test]
#[ignore = "run manually: GENERATE_GOLDEN_MINORS=1 cargo test -p engine-project --test golden_minors generate_golden_minor_fixtures -- --ignored --nocapture"]
fn generate_golden_minor_fixtures() {
    if std::env::var("GENERATE_GOLDEN_MINORS").ok().as_deref() != Some("1") {
        eprintln!("set GENERATE_GOLDEN_MINORS=1 to write fixtures");
        return;
    }
    let force = std::env::var("FORCE_GOLDEN_MINORS").ok().as_deref() == Some("1");
    let pairs = [
        (
            "dyproj/v1.1/soft-proof.dyproj",
            build_v1_1_soft_proof().expect("1.1"),
        ),
        (
            "dyproj/v1.2/blocked-fs.dyproj",
            build_v1_2_blocked_fs().expect("1.2"),
        ),
        (
            "dyproj/v1.3/gamedev.dyproj",
            build_v1_3_gamedev().expect("1.3"),
        ),
    ];
    for (rel, bytes) in pairs {
        let path = fixtures_root().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        if force || !path.exists() {
            fs::write(&path, &bytes).unwrap();
            eprintln!("wrote {} ({} bytes)", path.display(), bytes.len());
        } else {
            eprintln!("skip existing {}", path.display());
        }
    }
    append_sha256sums(&[
        "dyproj/v1.1/soft-proof.dyproj",
        "dyproj/v1.2/blocked-fs.dyproj",
        "dyproj/v1.3/gamedev.dyproj",
    ])
    .unwrap();
}

fn append_sha256sums(rels: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let sums_path = fixtures_root().join("SHA256SUMS");
    let mut text = fs::read_to_string(&sums_path).unwrap_or_else(|_| {
        "# SHA-256 of golden fixtures. Do not regenerate existing entries.\n# Format: <hash>  <path-relative-to-tests/fixtures>\n".into()
    });
    for rel in rels {
        if text.lines().any(|l| l.ends_with(rel)) {
            continue;
        }
        let bytes = fs::read(fixtures_root().join(rel))?;
        text.push_str(&format!("{}  {}\n", sha256_hex(&bytes), rel));
    }
    fs::write(&sums_path, text)?;
    eprintln!("updated {}", sums_path.display());
    Ok(())
}

#[test]
fn golden_v1_0_minimal_is_format_1_0() {
    let path = fixtures_root().join("dyproj/v1/minimal.dyproj");
    let bytes = fs::read(&path).expect("v1 golden");
    let (format, min_reader, features) = read_manifest_format(&bytes);
    assert_eq!(format, FormatVersion::new(1, 0));
    assert_eq!(min_reader, FormatVersion::new(1, 0));
    assert!(features.is_empty());
}

#[test]
fn golden_v1_1_soft_proof_opens() {
    let path = fixtures_root().join("dyproj/v1.1/soft-proof.dyproj");
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("missing {}: {e}", path.display()));
    let (format, min_reader, features) = read_manifest_format(&bytes);
    assert_eq!(format, FormatVersion::new(1, 1));
    assert_eq!(min_reader, FormatVersion::new(1, 1));
    assert!(features.iter().any(|f| f == "soft-proof"));

    let staging = TileCache::new(50_000_000);
    let opened = open_project_from_bytes(&bytes, &staging, DocumentId::new(1)).unwrap();
    assert!(opened.document.soft_proof.enabled);
    assert!(opened.document.soft_proof.profile_id.starts_with("import:"));
}

#[test]
fn golden_v1_2_blocked_fs_opens() {
    let path = fixtures_root().join("dyproj/v1.2/blocked-fs.dyproj");
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("missing {}: {e}", path.display()));
    let (format, min_reader, features) = read_manifest_format(&bytes);
    assert_eq!(format, FormatVersion::new(1, 2));
    assert_eq!(min_reader, FormatVersion::new(1, 2));
    assert!(features.iter().any(|f| f == "blocked-fs"));

    let staging = TileCache::new(50_000_000);
    let opened = open_project_from_bytes(&bytes, &staging, DocumentId::new(1)).unwrap();
    match &opened.document.root[0] {
        LayerNode::Leaf(layer) => match &layer.filters[0].params {
            FilterParams::DitherV2(p) => assert!(matches!(p.mode, DitherModeV2::BlockedFs)),
            other => panic!("unexpected {other:?}"),
        },
        other => panic!("expected leaf {other:?}"),
    }
}

#[test]
fn golden_v1_3_gamedev_opens() {
    let path = fixtures_root().join("dyproj/v1.3/gamedev.dyproj");
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("missing {}: {e}", path.display()));
    let (format, min_reader, features) = read_manifest_format(&bytes);
    assert_eq!(format, FormatVersion::new(1, 3));
    assert_eq!(min_reader, FormatVersion::new(1, 3));
    assert!(features.iter().any(|f| f == "gamedev-context"));

    let staging = TileCache::new(50_000_000);
    let opened = open_project_from_bytes(&bytes, &staging, DocumentId::new(1)).unwrap();
    assert_eq!(opened.document.gamedev.job, GamedevJob::Tile);
}
