//! Format version + feature registry (SPEC §5.3).
//!
//! Writers record the **minimum** format version required by used features,
//! not the app's maximum. The registry is the source of truth for `FORMAT.md`.

use crate::document::Document;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// Semantic format version `{ major, minor }` (independent of app semver).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FormatVersion {
    pub major: u32,
    pub minor: u32,
}

impl FormatVersion {
    pub const V1_0: Self = Self { major: 1, minor: 0 };

    pub const fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }
}

impl PartialOrd for FormatVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FormatVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
    }
}

impl std::fmt::Display for FormatVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// One row in the feature registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureDef {
    pub id: &'static str,
    pub since: FormatVersion,
    /// If true, unknown id → refuse open; if false, safe to ignore.
    pub required: bool,
    pub description: &'static str,
}

/// Highest format version this build can open (major+minor).
///
/// Soft-proof settings in `.dyproj` use format `1.1`. GPU dither families
/// (`blocked-fs`, `blue-noise`, `dot-diffusion`) use format `1.2`. Non-default
/// `GamedevContext` uses format `1.3`. Canary drill features share the same
/// minor lane under `--features version-drill`.
pub const SUPPORTED_FORMAT: FormatVersion = FormatVersion::new(1, 3);

/// Highest format major this build can open (per kind still uses migrate ladders).
pub const SUPPORTED_FORMAT_MAJOR: u32 = SUPPORTED_FORMAT.major;

/// Registry of format features. Bump `since` only when on-disk schema needs it.
///
/// `tiled-layers` is reserved (SPEC §2) — not emitted by writers until implemented.
/// Canary rows exist only under `--features version-drill` (beta readiness Goal B).
pub fn feature_registry() -> &'static [FeatureDef] {
    #[cfg(feature = "version-drill")]
    {
        // DRILL-ONLY, remove or keep gated forever
        const REG: &[FeatureDef] = &[
            FeatureDef {
                id: "tiled-layers",
                since: FormatVersion::new(2, 0),
                required: true,
                description: "Reserved: per-layer tile stores instead of full-frame PNG",
            },
            FeatureDef {
                id: "soft-proof",
                since: FormatVersion::new(1, 1),
                required: true,
                description: "Per-document soft-proof settings in document.json",
            },
            FeatureDef {
                id: "blocked-fs",
                since: FormatVersion::new(1, 2),
                required: true,
                description: "Approximate blocked Floyd–Steinberg dither (params.mode blocked_fs)",
            },
            FeatureDef {
                id: "blue-noise",
                since: FormatVersion::new(1, 2),
                required: true,
                description: "Threshold-shift blue-noise dither (params.mode blue_noise)",
            },
            FeatureDef {
                id: "dot-diffusion",
                since: FormatVersion::new(1, 2),
                required: true,
                description: "Knuth dot-diffusion dither (params.mode dot_diffusion)",
            },
            FeatureDef {
                id: "gamedev-context",
                since: FormatVersion::new(1, 3),
                required: true,
                description: "Per-document GamedevContext (tile/cell/export workflow state)",
            },
            FeatureDef {
                id: "canary-optional",
                since: FormatVersion::new(1, 1),
                required: false,
                description: "DRILL-ONLY-CANARY-MARKER optional field canary_note",
            },
            FeatureDef {
                id: "canary-required",
                since: FormatVersion::new(1, 1),
                required: true,
                description: "DRILL-ONLY-CANARY-MARKER required canary-drill layer node",
            },
        ];
        REG
    }
    #[cfg(not(feature = "version-drill"))]
    {
        const REG: &[FeatureDef] = &[
            FeatureDef {
                id: "tiled-layers",
                since: FormatVersion::new(2, 0),
                required: true,
                description: "Reserved: per-layer tile stores instead of full-frame PNG",
            },
            FeatureDef {
                id: "soft-proof",
                since: FormatVersion::new(1, 1),
                required: true,
                description: "Per-document soft-proof settings in document.json",
            },
            FeatureDef {
                id: "blocked-fs",
                since: FormatVersion::new(1, 2),
                required: true,
                description: "Approximate blocked Floyd–Steinberg dither (params.mode blocked_fs)",
            },
            FeatureDef {
                id: "blue-noise",
                since: FormatVersion::new(1, 2),
                required: true,
                description: "Threshold-shift blue-noise dither (params.mode blue_noise)",
            },
            FeatureDef {
                id: "dot-diffusion",
                since: FormatVersion::new(1, 2),
                required: true,
                description: "Knuth dot-diffusion dither (params.mode dot_diffusion)",
            },
            FeatureDef {
                id: "gamedev-context",
                since: FormatVersion::new(1, 3),
                required: true,
                description: "Per-document GamedevContext (tile/cell/export workflow state)",
            },
        ];
        REG
    }
}

/// Legacy alias — prefer [`feature_registry`].
pub static FEATURE_REGISTRY: &[FeatureDef] = &[FeatureDef {
    id: "tiled-layers",
    since: FormatVersion::new(2, 0),
    required: true,
    description: "Reserved: per-layer tile stores instead of full-frame PNG",
}];

/// Document.json key for the optional canary field (version-drill only).
#[cfg(feature = "version-drill")]
pub const CANARY_NOTE_KEY: &str = "canary_note";

/// Marker stored on a runtime leaf that round-trips as `node: "canary-drill"`.
#[cfg(feature = "version-drill")]
pub const CANARY_DRILL_EXTRA_KEY: &str = "__canary_drill";

/// Zip/JSON node tag for the required canary layer type.
#[cfg(feature = "version-drill")]
pub const CANARY_DRILL_NODE: &str = "canary-drill";

/// Look up a feature by id.
pub fn feature_by_id(id: &str) -> Option<&'static FeatureDef> {
    feature_registry().iter().find(|f| f.id == id)
}

/// Features actually used by a document that affect the written `format` version.
pub fn required_version_for_features<'a>(used: impl IntoIterator<Item = &'a str>) -> FormatVersion {
    let mut best = FormatVersion::V1_0;
    for id in used {
        if let Some(f) = feature_by_id(id) {
            if f.since > best {
                best = f.since;
            }
        }
    }
    best
}

/// Computed `format` (any used feature) and `min_reader` (required used only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsedFormatVersions {
    pub format: FormatVersion,
    pub min_reader: FormatVersion,
}

/// Derive write-time versions from feature id lists already collected from a doc.
pub fn format_versions_for_used_features(
    features_required: &[String],
    features_optional: &[String],
) -> UsedFormatVersions {
    let format = required_version_for_features(
        features_required
            .iter()
            .chain(features_optional.iter())
            .map(|s| s.as_str()),
    );
    let min_reader = required_version_for_features(features_required.iter().map(|s| s.as_str()));
    UsedFormatVersions { format, min_reader }
}

/// Scan a live document for format features that must be declared on Save.
///
/// Writers emit the **minimum** version needed (§2.6). Soft-proof is declared
/// only when settings differ from the default (disabled, empty `profile_id`,
/// Relative+BPC).
pub fn collect_used_format_features(doc: &Document) -> (Vec<String>, Vec<String>) {
    let mut required = Vec::new();
    if doc.soft_proof.requires_format_feature() {
        required.push("soft-proof".into());
    }
    if doc.gamedev.requires_format_feature() {
        required.push("gamedev-context".into());
    }
    collect_gpu_dither_features(&doc.root, &mut required);
    #[cfg(feature = "version-drill")]
    {
        let mut optional = Vec::new();
        if doc
            .extra
            .get(CANARY_NOTE_KEY)
            .and_then(|v| v.as_str())
            .is_some()
        {
            optional.push("canary-optional".into());
        }
        if root_has_canary_drill(&doc.root) {
            required.push("canary-required".into());
        }
        return (required, optional);
    }
    #[cfg(not(feature = "version-drill"))]
    {
        (required, Vec::new())
    }
}

fn collect_gpu_dither_features(nodes: &[crate::layer::LayerNode], required: &mut Vec<String>) {
    use crate::filter::{DitherModeV2, FilterParams};
    use crate::layer::LayerNode;
    for node in nodes {
        match node {
            LayerNode::Leaf(layer) => {
                for filter in &layer.filters {
                    if let FilterParams::DitherV2(p) = &filter.params {
                        match p.mode {
                            DitherModeV2::BlockedFs => {
                                if !required.iter().any(|s| s == "blocked-fs") {
                                    required.push("blocked-fs".into());
                                }
                            }
                            DitherModeV2::BlueNoise
                                if !required.iter().any(|s| s == "blue-noise") =>
                            {
                                required.push("blue-noise".into());
                            }
                            DitherModeV2::DotDiffusion
                                if !required.iter().any(|s| s == "dot-diffusion") =>
                            {
                                required.push("dot-diffusion".into());
                            }
                            _ => {}
                        }
                    }
                }
            }
            LayerNode::Group(g) => collect_gpu_dither_features(&g.children, required),
        }
    }
}

#[cfg(feature = "version-drill")]
fn root_has_canary_drill(nodes: &[crate::layer::LayerNode]) -> bool {
    use crate::layer::LayerNode;
    for node in nodes {
        match node {
            LayerNode::Leaf(layer) => {
                if layer
                    .extra
                    .get(CANARY_DRILL_EXTRA_KEY)
                    .and_then(|v| v.as_bool())
                    == Some(true)
                {
                    return true;
                }
            }
            LayerNode::Group(g) => {
                if root_has_canary_drill(&g.children) {
                    return true;
                }
            }
        }
    }
    false
}

/// Validate `features_required` from a manifest against the registry.
///
/// Returns unknown ids (caller maps to [`super::ProjectError::UnsupportedFeatures`]).
pub fn unknown_required_features(features_required: &[String]) -> Vec<String> {
    features_required
        .iter()
        .filter(|id| feature_by_id(id).is_none())
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_features_yield_v1() {
        assert_eq!(
            required_version_for_features(std::iter::empty::<&str>()),
            FormatVersion::V1_0
        );
    }

    #[test]
    fn tiled_layers_bumps_to_v2() {
        assert_eq!(
            required_version_for_features(["tiled-layers"]),
            FormatVersion::new(2, 0)
        );
    }

    #[test]
    fn unknown_required_detected() {
        let unk = unknown_required_features(&["nope".into(), "tiled-layers".into()]);
        assert_eq!(unk, vec!["nope".to_string()]);
    }

    #[test]
    fn optional_only_keeps_min_reader_at_v1() {
        let v = format_versions_for_used_features(&[], &["tiled-layers".into()]);
        // tiled-layers is required:true in registry, but when listed only as
        // "optional" bucket for this helper, min_reader stays V1_0.
        assert_eq!(v.min_reader, FormatVersion::V1_0);
        assert_eq!(v.format, FormatVersion::new(2, 0));
    }

    #[cfg(feature = "version-drill")]
    #[test]
    fn canary_optional_bumps_format_only() {
        let v = format_versions_for_used_features(&[], &["canary-optional".into()]);
        assert_eq!(v.format, FormatVersion::new(1, 1));
        assert_eq!(v.min_reader, FormatVersion::V1_0);
    }

    #[cfg(feature = "version-drill")]
    #[test]
    fn canary_required_bumps_min_reader() {
        let v = format_versions_for_used_features(&["canary-required".into()], &[]);
        assert_eq!(v.format, FormatVersion::new(1, 1));
        assert_eq!(v.min_reader, FormatVersion::new(1, 1));
    }

    #[cfg(not(feature = "version-drill"))]
    #[test]
    fn release_build_has_no_canary_ids() {
        assert!(feature_by_id("canary-optional").is_none());
        assert!(feature_by_id("canary-required").is_none());
        assert!(feature_by_id("soft-proof").is_some());
        assert!(feature_by_id("blocked-fs").is_some());
        assert!(feature_by_id("blue-noise").is_some());
        assert!(feature_by_id("dot-diffusion").is_some());
        assert!(feature_by_id("gamedev-context").is_some());
        assert_eq!(SUPPORTED_FORMAT, FormatVersion::new(1, 3));
    }

    #[test]
    fn gamedev_context_feature_bumps_to_v1_3() {
        assert_eq!(
            required_version_for_features(["gamedev-context"]),
            FormatVersion::new(1, 3)
        );
    }

    #[test]
    fn gpu_dither_features_bump_to_v1_2() {
        assert_eq!(
            required_version_for_features(["blocked-fs"]),
            FormatVersion::new(1, 2)
        );
        assert_eq!(
            required_version_for_features(["blue-noise"]),
            FormatVersion::new(1, 2)
        );
        assert_eq!(
            required_version_for_features(["dot-diffusion"]),
            FormatVersion::new(1, 2)
        );
    }

    #[test]
    fn soft_proof_feature_bumps_to_v1_1() {
        assert_eq!(
            required_version_for_features(["soft-proof"]),
            FormatVersion::new(1, 1)
        );
    }
}
