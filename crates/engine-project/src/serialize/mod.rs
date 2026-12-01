//! Shared project/pattern archive serialization (Track E0 + Track F).
//!
//! - [`archive`] — zip **write** helpers (read path is [`secure_zip`])
//! - [`secure_zip`] — sole ZIP read path with limits / allowlist (SPEC §6)
//! - [`limits`] — archive resource ceilings
//! - [`assets`] — threshold-map / cube-LUT content hashing, embed paths, synthetic materialize
//! - [`migrate`] — per-kind `format_version` gates (`dyproj` vs `dyuki`)
//! - [`pattern`] — `.dyuki` pack/unpack (placeholders; legacy `app_version_min` ignored)

pub mod archive;
pub mod assets;
pub mod document_dto;
pub mod features;
pub mod id_remap;
pub mod journal_state;
pub mod limits;
pub mod manifest;
pub mod migrate;
pub mod pattern;
pub mod pixels;
pub mod project;
pub mod sanitize;
pub mod secure_json;
pub mod secure_zip;
pub mod share;
pub mod size_gate;
pub mod thumbnail;

pub use archive::{
    detect_archive_kind_from_bytes, peek_mimetype, ArchiveError, ZipArchiveReader,
    ZipArchiveWriter, MIME_DYPROJ, MIME_DYPROJ_LEGACY, MIME_DYUKI, MIME_DYUKI_LEGACY,
};
pub use assets::{
    asset_cache_root, content_hash, cube_lut_basename, cube_lut_zip_entry, luts_cache_dir,
    materialize_cube_lut, materialize_cube_lut_with_hash, materialize_threshold_map,
    materialize_threshold_map_with_hash, parse_cube_basename, parse_threshold_basename, sha256_hex,
    threshold_map_basename, threshold_map_zip_entry, threshold_maps_cache_dir, AssetsError,
    LUTS_PREFIX, THRESHOLD_MAPS_PREFIX,
};
pub use document_dto::{filter_from_file, filter_to_file, DocumentFile, FilterInstanceFile};
pub use features::{
    collect_used_format_features, feature_by_id, feature_registry,
    format_versions_for_used_features, required_version_for_features, unknown_required_features,
    FeatureDef, FormatVersion, UsedFormatVersions, FEATURE_REGISTRY, SUPPORTED_FORMAT,
    SUPPORTED_FORMAT_MAJOR,
};
pub use id_remap::{remap_document_file, IdRemapTables, RemappedDocument};
pub use journal_state::{
    blob_sha256_hex, build_journal_state, decode_journal_state, encode_journal_state,
    layer_blob_filename, threshold_blob_filename, validate_journal_state, JournalBlobRef,
    JournalStateFile, JOURNAL_STATE_MAGIC, JOURNAL_STATE_VERSION,
};
pub use limits::{
    png_body_decode_count, reset_png_body_decode_count, ArchiveLimits, ABS_MAX_DOCUMENT_DIMENSION,
    MAX_DOCUMENT_PNG_PIXELS, MAX_EXT_TOTAL_BYTES, MAX_FILTERS_PER_LAYER, MAX_LAYERS,
    MAX_PALETTE_COLORS, MAX_PALETTES, MIN_DOCUMENT_DIMENSION, SOFT_SIZE_WARN_BYTES,
};
pub use manifest::{
    build_dyproj_manifest_json, build_dyuki_manifest_json, build_manifest_files, check_open_gate,
    OpenGateOutcome, ReadOnlyReason,
    normalize_manifest_value, verify_manifest_files, FileIntegrity, GeneratorInfo,
    ManifestDocumentInfo, ManifestFiles, NormalizedManifest,
};
pub use migrate::{
    check_format_version, migrate_dyproj, migrate_dyuki, ArchiveKind, Manifest, ProjectError,
    SUPPORTED_DYPROJ_VERSION, SUPPORTED_DYUKI_VERSION,
};
pub use pattern::{
    export_pattern_from_document, import_pattern_into_document, pack_pattern_to_bytes,
    peek_pattern_manifest,
    unpack_pattern_from_bytes, write_pattern_to_path, ImportPatternResult, PalettePayload,
    PatternExportMeta, PatternFilterFile, PatternManifest, UnpackedPattern,
};
pub use pixels::{
    assemble_layer_png, assemble_layer_png_fast, build_composite_png, build_composite_rgba8,
    build_processed_composite_rgba8, decode_png_to_f32, decode_png_to_f32_with_limits,
    encode_rgba8_png_fast, find_forbidden_png_chunk, inject_png_text_chunk, reencode_png_clean,
    soft_size_warning, strip_png_ancillary_chunks, threshold_map_png_limits, PngDecodeLimits,
    FORBIDDEN_PNG_ANCILLARY,
};
pub use project::{
    collect_cube_lut_embeds, collect_custom_png_embeds, open_project_from_bytes,
    open_project_from_bytes_with_limits, open_project_from_path, peek_dyproj_dimensions,
    read_cube_file, read_png_file, save_project_to_bytes, save_project_to_path, OpenProjectResult,
    SaveProjectResult,
};
pub use size_gate::{validate_document_size, DocumentSizeGate};
pub use sanitize::{sanitize_display_string, sanitize_display_string_or, sanitize_filename};
pub use secure_json::{parse_value as parse_json_value, SecureJsonError, MAX_JSON_DEPTH};
pub use secure_zip::{ExpectedKind, SecureZipArchive, SecureZipError};
pub use share::{
    downgrade_project_to_bytes, plan_downgrade, scan_archive_for_privacy_leaks,
    share_project_to_bytes, write_project_to_bytes, LossReport, ProjectWriteOptions,
    ShareCopyOptions,
};
pub use thumbnail::{
    build_pattern_thumbnail_png, build_thumbnail_png, build_thumbnail_png_cached,
    encode_thumbnail_png_deterministic, neutral_thumbnail_png, pattern_preview_sample_rgba8,
    render_pattern_preview_rgba, THUMBNAIL_MAX_BYTES, THUMBNAIL_MAX_SIDE,
};
