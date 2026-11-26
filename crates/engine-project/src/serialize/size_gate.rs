//! Early document-size validation for interactive open / import.
//!
//! Device-adaptive ceilings live in the app (`memory_budget`); this module owns
//! the shared gate type, checked arithmetic, and typed refuse errors.

use crate::serialize::migrate::ProjectError;

/// Absolute product ceiling (matches app `ABS_MAX_DOCUMENT_DIMENSION`).
pub const ABS_MAX_DOCUMENT_DIMENSION: u32 = 32768;

/// Interactive floor (matches app `MIN_DOCUMENT_DIMENSION`).
pub const MIN_DOCUMENT_DIMENSION: u32 = 8192;

/// Hard gate applied before decoding pixel payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentSizeGate {
    pub max_dimension: u32,
    pub max_pixels: u64,
}

impl DocumentSizeGate {
    /// Full product ceiling (no device scaling). Used by tests / CLI defaults.
    pub const fn product_max() -> Self {
        Self {
            max_dimension: ABS_MAX_DOCUMENT_DIMENSION,
            max_pixels: (ABS_MAX_DOCUMENT_DIMENSION as u64) * (ABS_MAX_DOCUMENT_DIMENSION as u64),
        }
    }

    /// Build from a max side; `max_pixels` is always `side²` in `u64`.
    pub fn from_max_dimension(max_dimension: u32) -> Self {
        let side = max_dimension.clamp(MIN_DOCUMENT_DIMENSION, ABS_MAX_DOCUMENT_DIMENSION);
        Self {
            max_dimension: side,
            max_pixels: (side as u64).saturating_mul(side as u64),
        }
    }
}

/// Validate document dimensions against a gate (checked `u64` arithmetic).
pub fn validate_document_size(
    width: u32,
    height: u32,
    gate: DocumentSizeGate,
) -> Result<(), ProjectError> {
    if width == 0 || height == 0 {
        return Err(ProjectError::DocumentTooLarge {
            width,
            height,
            max_side: gate.max_dimension,
            max_pixels: gate.max_pixels,
        });
    }
    if width > gate.max_dimension || height > gate.max_dimension {
        return Err(ProjectError::DocumentTooLarge {
            width,
            height,
            max_side: gate.max_dimension,
            max_pixels: gate.max_pixels,
        });
    }
    let pixels = (width as u64)
        .checked_mul(height as u64)
        .ok_or(ProjectError::DocumentTooLarge {
            width,
            height,
            max_side: gate.max_dimension,
            max_pixels: gate.max_pixels,
        })?;
    if pixels > gate.max_pixels {
        return Err(ProjectError::DocumentTooLarge {
            width,
            height,
            max_side: gate.max_dimension,
            max_pixels: gate.max_pixels,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_zero() {
        let g = DocumentSizeGate::product_max();
        assert!(matches!(
            validate_document_size(0, 100, g),
            Err(ProjectError::DocumentTooLarge { .. })
        ));
        assert!(matches!(
            validate_document_size(100, 0, g),
            Err(ProjectError::DocumentTooLarge { .. })
        ));
    }

    #[test]
    fn rejects_over_side() {
        let g = DocumentSizeGate::from_max_dimension(8192);
        assert!(matches!(
            validate_document_size(8193, 100, g),
            Err(ProjectError::DocumentTooLarge { max_side: 8192, .. })
        ));
    }

    #[test]
    fn panorama_passes_when_pixels_fit() {
        let g = DocumentSizeGate::product_max();
        assert!(validate_document_size(32768, 1000, g).is_ok());
    }

    #[test]
    fn rejects_pixel_count_even_if_sides_ok() {
        // side allows 10000, but max_pixels artificially low
        let g = DocumentSizeGate {
            max_dimension: 10000,
            max_pixels: 1_000_000,
        };
        assert!(matches!(
            validate_document_size(2000, 2000, g),
            Err(ProjectError::DocumentTooLarge { .. })
        ));
    }

    #[test]
    fn product_max_pixels_is_side_squared_u64() {
        let g = DocumentSizeGate::product_max();
        assert_eq!(g.max_pixels, 32768u64 * 32768u64);
    }
}
