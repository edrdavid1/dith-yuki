//! Track C Phase 1: process RAM tile-cache budget from system memory.
//! Also resolves the interactive document size ceiling from system RAM.

/// Current hardcoded floor (do not regress weak machines).
pub const MIN_RAM_BUDGET_BYTES: usize = 512 * 1024 * 1024;
/// Cap so a 64 GiB machine still leaves RAM for the OS and other apps.
pub const MAX_RAM_BUDGET_BYTES: usize = 4 * 1024 * 1024 * 1024;

/// Floor for the adaptive document side limit (matches the former fixed cap).
/// SYNC: `engine_project::serialize::limits::MIN_DOCUMENT_DIMENSION`.
pub const MIN_DOCUMENT_DIMENSION: u32 = engine_project::serialize::MIN_DOCUMENT_DIMENSION;
/// Absolute interactive / product ceiling (device-adaptive, never above this).
/// SYNC: `engine_project::serialize::limits::ABS_MAX_DOCUMENT_DIMENSION`.
pub const ABS_MAX_DOCUMENT_DIMENSION: u32 = engine_project::serialize::ABS_MAX_DOCUMENT_DIMENSION;
/// RGBA f32 bytes per pixel used for peak import sizing.
const F32_RGBA_BYTES: u64 = 16;

/// How the session RAM budget was chosen (diagnostics / T0.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RamBudgetSource {
    Adaptive,
    MinFallback,
    EnvOverride,
    TestOverride,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RamBudget {
    pub bytes: usize,
    pub source: RamBudgetSource,
    pub total_system_ram: u64,
}

/// Pure clamp: 25% of system RAM, bounded by MIN/MAX.
pub fn compute_ram_budget(total_system_ram: u64) -> usize {
    let share = total_system_ram / 4;
    (share as usize).clamp(MIN_RAM_BUDGET_BYTES, MAX_RAM_BUDGET_BYTES)
}

#[allow(dead_code)] // unit-tested; production uses resolve_ram_budget()
pub fn ram_budget_source(total_system_ram: u64, bytes: usize) -> RamBudgetSource {
    if (total_system_ram / 4) as usize <= MIN_RAM_BUDGET_BYTES {
        RamBudgetSource::MinFallback
    } else {
        // Both equal and unequal-to-clamp paths are Adaptive for diagnostics;
        // EnvOverride is only set via `resolve_ram_budget_from_env`.
        let _ = bytes;
        RamBudgetSource::Adaptive
    }
}

/// `DITHER_RAM_BUDGET_MIB` wins when set to a positive integer.
pub fn resolve_ram_budget_from_env(total_system_ram: u64) -> Option<RamBudget> {
    let raw = std::env::var("DITHER_RAM_BUDGET_MIB").ok()?;
    let mib: u64 = raw.parse().ok()?;
    if mib == 0 {
        return None;
    }
    Some(RamBudget {
        bytes: (mib as usize).saturating_mul(1024 * 1024),
        source: RamBudgetSource::EnvOverride,
        total_system_ram,
    })
}

pub fn resolve_ram_budget() -> RamBudget {
    let total = query_total_system_ram();
    if let Some(over) = resolve_ram_budget_from_env(total) {
        return over;
    }
    let bytes = compute_ram_budget(total);
    let source = if (total / 4) as usize <= MIN_RAM_BUDGET_BYTES {
        RamBudgetSource::MinFallback
    } else {
        RamBudgetSource::Adaptive
    };
    RamBudget {
        bytes,
        source,
        total_system_ram: total,
    }
}

/// How the interactive document size ceiling was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentLimitSource {
    Adaptive,
    MinFallback,
    EnvOverride,
    TestOverride,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSizeLimits {
    pub max_dimension: u32,
    pub max_pixels: u64,
    pub source: DocumentLimitSource,
    pub total_system_ram: u64,
}

impl DocumentSizeLimits {
    pub fn for_max_dimension(
        max_dimension: u32,
        source: DocumentLimitSource,
        total_system_ram: u64,
    ) -> Self {
        let side = max_dimension.clamp(MIN_DOCUMENT_DIMENSION, ABS_MAX_DOCUMENT_DIMENSION);
        // Always `u64` — never `u32`/`usize` square on 32-bit hosts.
        let max_pixels = (side as u64).saturating_mul(side as u64);
        Self {
            max_dimension: side,
            max_pixels,
            source,
            total_system_ram,
        }
    }

    pub fn for_tests() -> Self {
        Self::for_max_dimension(
            ABS_MAX_DOCUMENT_DIMENSION,
            DocumentLimitSource::TestOverride,
            0,
        )
    }
}

/// Pure adaptive side limit from system RAM.
///
/// Uses half of system RAM as the budget for one full-document RGBA f32 buffer
/// (the peak during decode / blank create before tiles settle). The raw
/// `⌊√max_pixels⌋` side is then rounded **down** to a multiple of 1024 and
/// clamped to `[MIN_DOCUMENT_DIMENSION, ABS_MAX_DOCUMENT_DIMENSION]`.
///
/// Examples: 2 GiB → 8192, 4 GiB → 11264, 8 GiB → 16384, 16 GiB → 22528,
/// 32 GiB+ → 32768.
pub fn compute_max_document_dimension(total_system_ram: u64) -> u32 {
    let usable = total_system_ram / 2;
    let max_pixels = usable / F32_RGBA_BYTES;
    let raw_side = isqrt_u64(max_pixels).min(u64::from(ABS_MAX_DOCUMENT_DIMENSION));
    // Round down to a multiple of 1024 (UI-friendly); keep all math in u64.
    let rounded = (raw_side / 1024) * 1024;
    let side = rounded as u32;
    side.clamp(MIN_DOCUMENT_DIMENSION, ABS_MAX_DOCUMENT_DIMENSION)
}

/// `DITHER_MAX_DOCUMENT_DIMENSION` wins when set to a positive integer.
pub fn resolve_document_limits_from_env(total_system_ram: u64) -> Option<DocumentSizeLimits> {
    let raw = std::env::var("DITHER_MAX_DOCUMENT_DIMENSION").ok()?;
    let side: u32 = raw.parse().ok()?;
    if side == 0 {
        return None;
    }
    Some(DocumentSizeLimits::for_max_dimension(
        side,
        DocumentLimitSource::EnvOverride,
        total_system_ram,
    ))
}

pub fn resolve_document_limits() -> DocumentSizeLimits {
    let total = query_total_system_ram();
    if let Some(over) = resolve_document_limits_from_env(total) {
        return over;
    }
    let side = compute_max_document_dimension(total);
    let source = if side == MIN_DOCUMENT_DIMENSION
        && (total / 2) / F32_RGBA_BYTES < (MIN_DOCUMENT_DIMENSION as u64).pow(2)
    {
        DocumentLimitSource::MinFallback
    } else {
        DocumentLimitSource::Adaptive
    };
    DocumentSizeLimits::for_max_dimension(side, source, total)
}

fn isqrt_u64(n: u64) -> u64 {
    if n == 0 {
        return 0;
    }
    let mut x = 1u64 << ((64 - n.leading_zeros() + 1) / 2);
    loop {
        let y = (x + n / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

fn query_total_system_ram() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.total_memory()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn two_gib_clamps_to_min() {
        // 25% of 2 GiB == 512 MiB == MIN
        assert_eq!(compute_ram_budget(2 * GIB), MIN_RAM_BUDGET_BYTES);
        assert_eq!(
            ram_budget_source(2 * GIB, MIN_RAM_BUDGET_BYTES),
            RamBudgetSource::MinFallback
        );
    }

    #[test]
    fn eight_gib_is_quarter() {
        assert_eq!(compute_ram_budget(8 * GIB), 2 * GIB as usize);
        assert_eq!(
            ram_budget_source(8 * GIB, 2 * GIB as usize),
            RamBudgetSource::Adaptive
        );
    }

    #[test]
    fn thirty_two_gib_clamps_to_max() {
        // 25% of 32 GiB == 8 GiB → MAX 4 GiB
        assert_eq!(compute_ram_budget(32 * GIB), MAX_RAM_BUDGET_BYTES);
    }

    #[test]
    fn sixty_four_gib_clamps_to_max() {
        assert_eq!(compute_ram_budget(64 * GIB), MAX_RAM_BUDGET_BYTES);
    }

    #[test]
    fn document_dim_lookup_table() {
        assert_eq!(compute_max_document_dimension(2 * GIB), 8192);
        assert_eq!(compute_max_document_dimension(4 * GIB), 11264);
        assert_eq!(compute_max_document_dimension(8 * GIB), 16384);
        assert_eq!(compute_max_document_dimension(16 * GIB), 22528);
        assert_eq!(compute_max_document_dimension(32 * GIB), 32768);
        assert_eq!(compute_max_document_dimension(64 * GIB), 32768);
    }

    #[test]
    fn document_dim_weak_machine_still_offers_floor() {
        assert_eq!(
            compute_max_document_dimension(2 * GIB),
            MIN_DOCUMENT_DIMENSION
        );
        assert_eq!(compute_max_document_dimension(GIB), MIN_DOCUMENT_DIMENSION);
    }

    #[test]
    fn side_squared_computed_in_u64() {
        let g = DocumentSizeLimits::for_max_dimension(
            ABS_MAX_DOCUMENT_DIMENSION,
            DocumentLimitSource::TestOverride,
            0,
        );
        // 32768² still fits in u32, but the field/API is u64 so wider sides stay safe.
        assert_eq!(g.max_pixels, 32768u64.saturating_mul(32768));
        let wide = (u32::MAX as u64).saturating_mul(u32::MAX as u64);
        assert!(wide > u32::MAX as u64);
        assert!(g.max_pixels.checked_mul(16).is_some());
    }

    #[test]
    fn env_override_clamped_to_abs_range() {
        let over =
            DocumentSizeLimits::for_max_dimension(999_999, DocumentLimitSource::EnvOverride, 0);
        assert_eq!(over.max_dimension, ABS_MAX_DOCUMENT_DIMENSION);
        let under = DocumentSizeLimits::for_max_dimension(100, DocumentLimitSource::EnvOverride, 0);
        assert_eq!(under.max_dimension, MIN_DOCUMENT_DIMENSION);
    }

    #[test]
    fn isqrt_matches_perfect_squares() {
        assert_eq!(isqrt_u64(0), 0);
        assert_eq!(isqrt_u64(1), 1);
        assert_eq!(isqrt_u64(16384u64 * 16384), 16384);
        assert_eq!(isqrt_u64(32768u64 * 32768), 32768);
    }
}
