//! Phase 5: composite/thumbnail are caches — dim/hash mismatch must not refuse open.

use engine_project::serialize::archive::{create_dither_archive, MIME_DYPROJ};
use engine_project::serialize::{
    find_forbidden_png_chunk, inject_png_text_chunk, open_project_from_bytes_with_limits,
    share_project_to_bytes, DocumentSizeGate, ShareCopyOptions,
};
use engine_project::types::DocumentId;
use engine_tiles::TileCache;

fn tiny_png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let row = vec![0u8; (w * 4) as usize];
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..h {
            data.extend_from_slice(&row);
        }
        writer.write_image_data(&data).unwrap();
    }
    out
}

fn manifest_with_files(width: u32, height: u32, files_json: &str) -> String {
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
  "document": {{ "width": {width}, "height": {height} }},
  "files": {files_json}
}}"#
    )
}

#[test]
fn mismatched_composite_dims_still_opens() {
    let doc_w = 64u32;
    let doc_h = 48u32;
    let composite = tiny_png(16, 16); // wrong vs document
    let document = format!(
        r#"{{"id":1,"width":{doc_w},"height":{doc_h},"color_profile":"SRgb","root":[],"palettes":[]}}"#
    );
    // Wrong size+hash for the stale composite — preview soft-verify must not refuse.
    let files = format!(
        r#"{{ "composite.png": {{ "size": 1, "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb" }} }}"#
    );
    let zip = create_dither_archive(
        MIME_DYPROJ,
        &[
            (
                "manifest.json",
                manifest_with_files(doc_w, doc_h, &files).as_bytes(),
            ),
            ("document.json", document.as_bytes()),
            ("composite.png", composite.as_slice()),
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
    .expect("stale composite must not refuse open");
    assert_eq!(
        (opened.document.width, opened.document.height),
        (doc_w, doc_h)
    );
}

#[test]
fn share_copy_scrubs_all_png_families() {
    use engine_project::document::Document;
    use engine_project::layer::{Layer, LayerNode};
    use engine_project::serialize::archive::ZipArchiveReader;
    use engine_project::types::{LayerId, LayerKind};
    use engine_tiles::decompose::decompose_image_to_tiles;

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

    let saved = share_project_to_bytes(
        &doc,
        &cache,
        "0.3.0",
        |_| unreachable!(),
        &ShareCopyOptions::default(),
    )
    .expect("share");
    let mut reader = ZipArchiveReader::open(&saved.zip_bytes).unwrap();
    for name in reader.entry_names() {
        if !name.ends_with(".png") {
            continue;
        }
        let png = reader.read_entry(&name).unwrap();
        assert!(
            find_forbidden_png_chunk(&png).is_none(),
            "{name} still has forbidden ancillary after Share Copy"
        );
        // Inject-check: scrub would have removed tEXt family.
        let dirty = inject_png_text_chunk(&png, "Comment", "leak").unwrap();
        assert!(find_forbidden_png_chunk(&dirty).is_some());
    }
}
