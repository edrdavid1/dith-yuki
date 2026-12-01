//! Single source of truth for archive / document resource ceilings (SPEC §6.1).
//!
//! # Raise-only rule
//!
//! Raising a limit later is allowed. **Lowering is not** — existing files that
//! fit today's ceilings must keep opening. Record any raise in
//! `docs/FORMAT_DECISIONS.md`.
//!
//! # How the numbers were derived (Phase 3)
//!
//! Realistic heavy project (analytical, from product ceilings):
//! - Side: [`ABS_MAX_DOCUMENT_DIMENSION`] (32 768) on ≥32 GiB RAM via
//!   `compute_max_document_dimension` (RAM/2 ÷ 16 bytes/pixel, √ rounded down
//!   to a multiple of 1024).
//! - Layers: ~64 raster leaves is a heavy interactive stack; SPEC array cap is
//!   1000 → [`MAX_LAYERS`].
//! - One 32 768² RGBA8 PNG ≈ 4 GiB uncompressed → [`ArchiveLimits::dyproj`]
//!   `max_png_entry_bytes`.
//! - 8× full-size layers (or 32× 16 K) ≈ 32 GiB uncompressed payload.
//! - 4× that payload → 128 GiB total / 64 GiB archive (deflate headroom).
//! - `ext/` has no measured product use; per-entry fallback was 16 MiB →
//!   [`MAX_EXT_TOTAL_BYTES`] = 64 MiB (4×).
//!
//! Existing entry-count / JSON ceilings already exceed 4× of the measured
//! realistic maxima and were **kept** (never lowered).

use std::cell::Cell;

/// Per-archive resource ceilings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveLimits {
    /// Maximum compressed archive byte length.
    pub max_archive_bytes: u64,
    /// Maximum number of zip entries (central directory).
    pub max_entries: u32,
    /// Cap on sum of actually decompressed entry payloads.
    pub max_total_uncompressed: u64,
    /// Cap for `manifest.json` uncompressed bytes.
    pub max_manifest_bytes: u64,
    /// Cap for primary JSON payloads (`document.json` / `filters.json` / `palettes.json`).
    pub max_json_payload_bytes: u64,
    /// Cap for a single PNG entry's uncompressed stream.
    pub max_png_entry_bytes: u64,
    /// Max `read_bytes / compressed_size` for non-PNG entries (integer ratio).
    pub max_compression_ratio: u64,
    /// Max `/`-separated path segments in an entry name.
    pub max_path_segments: u32,
    /// Max UTF-8 byte length of an entry name.
    pub max_entry_name_bytes: usize,
}

impl ArchiveLimits {
    /// Default `.dyproj` ceilings (Phase 3: 4× realistic peak, raise-only).
    pub const fn dyproj() -> Self {
        Self {
            max_archive_bytes: 64 * GIB,
            max_entries: 20_000,
            max_total_uncompressed: 128 * GIB,
            max_manifest_bytes: MIB,
            max_json_payload_bytes: 64 * MIB,
            // Near-uncompressed 32K² RGBA PNG can approach 4 GiB.
            max_png_entry_bytes: 4 * GIB,
            max_compression_ratio: 200,
            max_path_segments: 4,
            max_entry_name_bytes: 200,
        }
    }

    /// Default `.dyuki` ceilings (pattern packs stay small; raise-only vs SPEC).
    pub const fn dyuki() -> Self {
        Self {
            max_archive_bytes: 64 * MIB,
            max_entries: 2_000,
            max_total_uncompressed: 256 * MIB,
            max_manifest_bytes: MIB,
            max_json_payload_bytes: 16 * MIB,
            max_png_entry_bytes: 64 * MIB,
            max_compression_ratio: 200,
            max_path_segments: 4,
            max_entry_name_bytes: 200,
        }
    }

    /// Per-entry uncompressed budget by known name (fallback = png budget).
    pub fn max_uncompressed_for_entry(&self, name: &str) -> u64 {
        match name {
            "mimetype" => 128,
            "manifest.json" => self.max_manifest_bytes,
            "document.json" | "filters.json" | "palettes.json" => self.max_json_payload_bytes,
            _ if name.ends_with(".png") => self.max_png_entry_bytes,
            _ if name.starts_with("ext/") => self.max_png_entry_bytes.min(16 * MIB),
            _ => self.max_png_entry_bytes.min(16 * MIB),
        }
    }
}

// --- Document structure / interactive ceilings --------------------------------

/// Absolute product / interactive document side ceiling.
pub const ABS_MAX_DOCUMENT_DIMENSION: u32 = 32768;

/// Interactive floor for the adaptive size gate (weak-machine clamp).
pub const MIN_DOCUMENT_DIMENSION: u32 = 8192;

/// Max leaf / unknown layer nodes in `document.json` (SPEC §7 string/array caps).
pub const MAX_LAYERS: usize = 1000;

/// Max filter instances on a single layer (SPEC §7).
pub const MAX_FILTERS_PER_LAYER: usize = 256;

/// Max palette count in a document (SPEC §7).
pub const MAX_PALETTES: usize = 256;

/// Max colors in one palette (SPEC §7).
pub const MAX_PALETTE_COLORS: usize = 4096;

/// Cap on the sum of all `ext/...` entry payloads in one archive.
pub const MAX_EXT_TOTAL_BYTES: u64 = 64 * MIB;

/// Soft warn threshold for estimated uncompressed raster payload (bytes).
/// Used on save and open — not a hard refuse.
pub const SOFT_SIZE_WARN_BYTES: u64 = 256 * MIB;

/// Document-layer PNG pixel cap (`ABS_MAX²`).
pub const MAX_DOCUMENT_PNG_PIXELS: u64 =
    (ABS_MAX_DOCUMENT_DIMENSION as u64) * (ABS_MAX_DOCUMENT_DIMENSION as u64);

/// Fallback max uncompressed bytes for a single non-PNG / non-JSON entry.
pub const MAX_OPAQUE_ENTRY_BYTES: u64 = 16 * MIB;

pub const KIB: u64 = 1024;
pub const MIB: u64 = 1024 * KIB;
pub const GIB: u64 = 1024 * MIB;

// --- PNG body-decode counter (tests: no decode before IHDR reject) ------------

thread_local! {
    static PNG_BODY_DECODE_COUNT: Cell<u64> = const { Cell::new(0) };
}

/// Reset the thread-local PNG body-decode counter (test hook).
pub fn reset_png_body_decode_count() {
    PNG_BODY_DECODE_COUNT.with(|c| c.set(0));
}

/// Current thread-local PNG body-decode count (increments on `next_frame` only).
pub fn png_body_decode_count() -> u64 {
    PNG_BODY_DECODE_COUNT.with(|c| c.get())
}

pub(crate) fn note_png_body_decode() {
    PNG_BODY_DECODE_COUNT.with(|c| c.set(c.get().saturating_add(1)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dyuki_stricter_than_dyproj_on_archive_size() {
        assert!(
            ArchiveLimits::dyuki().max_archive_bytes < ArchiveLimits::dyproj().max_archive_bytes
        );
        assert!(ArchiveLimits::dyuki().max_entries < ArchiveLimits::dyproj().max_entries);
    }

    #[test]
    fn dyproj_ceilings_at_least_phase3_4x_peak() {
        let l = ArchiveLimits::dyproj();
        // 4× of ~32 GiB realistic uncompressed / ~16 GiB archive.
        assert!(l.max_total_uncompressed >= 128 * GIB);
        assert!(l.max_archive_bytes >= 64 * GIB);
        assert_eq!(l.max_png_entry_bytes, 4 * GIB);
        assert!(l.max_entries >= 20_000);
        assert_eq!(MAX_LAYERS, 1000);
        assert_eq!(MAX_EXT_TOTAL_BYTES, 64 * MIB);
        assert_eq!(ABS_MAX_DOCUMENT_DIMENSION, 32768);
    }

    #[test]
    fn raise_only_png_entry_covers_abs_max_rgba8() {
        let rgba8 = MAX_DOCUMENT_PNG_PIXELS.saturating_mul(4);
        assert!(ArchiveLimits::dyproj().max_png_entry_bytes >= rgba8);
    }
}
