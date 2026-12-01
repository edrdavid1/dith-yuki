//! Fuzz: secure JSON parse + manifest normalize + size gate (SPEC §14.9).

#![no_main]
use engine_project::serialize::{
    normalize_manifest_value, parse_json_value, validate_document_size, DocumentSizeGate,
    MAX_JSON_DEPTH,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() > 256 * 1024 {
        return;
    }
    let Ok(value) = parse_json_value(data, MAX_JSON_DEPTH) else {
        return;
    };
    let Ok(manifest) = normalize_manifest_value(value) else {
        return;
    };
    if let (Some(w), Some(h)) = (manifest.document.width, manifest.document.height) {
        let _ = validate_document_size(w, h, DocumentSizeGate::product_max());
    }
});
