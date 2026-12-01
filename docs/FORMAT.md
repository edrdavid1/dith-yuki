# Dither file format

Living reference for `.dyproj` / `.dyuki`. **Source of truth for limits and
features:** `crates/engine-project/src/serialize/{limits,features}.rs`.
This document mirrors those constants; if they diverge, trust the code and
update this file.

Canonical product spec: `.local-doc/SPEC_dither_file_format.md`.  
Decisions log: [`FORMAT_DECISIONS.md`](./FORMAT_DECISIONS.md).  
Threat model / rules: [`SECURITY.md`](./SECURITY.md).  
JSON Schema: [`schema/`](./schema/).

## MIME and extensions

| Extension | MIME (write) | Legacy MIME (read) |
|---|---|---|
| `.dyproj` | `application/vnd.dither.project+zip` | `application/x-dither-project` |
| `.dyuki` | `application/vnd.dither.pattern+zip` | `application/x-dither-pattern` |

Kind can also be detected from the first zip entry `mimetype` (Stored ASCII).

## Archive layout

### `.dyproj`

```
mimetype                 # first entry, Stored, no newline
manifest.json            # second among named payload (writers sort: manifest, then lex)
document.json
composite.png            # required on write (filter-aware flat for previews; Raw-flat fallback)
thumbnail.png            # required on write, long side ≤ 1024, ≤ 3 MiB, critical chunks only
layers/{id}.png
assets/threshold_maps/{blake3-32hex}.png
ext/...                  # opaque forward-compat blobs
```

### `.dyuki`

```
mimetype
manifest.json
filters.json
palettes.json
assets/threshold_maps/{blake3-32hex}.png
thumbnail.png            # required on write (pattern applied to embedded sample)
```

### Deterministic write (Stage 4+)

- Entry order: `mimetype`, then `manifest.json`, then remaining names sorted.
- Fixed DOS mtime `1980-01-01 00:00:00`, unix mode `0o100644`.
- PNG / `mimetype` → Stored; JSON → Deflated; ZIP64 flag enabled.
- Saves use atomic replace (`engine_io::atomic_write`).

## Manifest

| Field | Required on write | Notes |
|---|---|---|
| `format_version` | yes | Legacy alias = `format.major` (still `1`) |
| `kind` | yes | `dyproj` \| `dyuki` |
| `format` | yes | `{ major, minor }` |
| `min_reader` | yes | Open gate on full `{major,minor}` |
| `features_required` / `features_optional` | yes (may be `[]`) | Canonical required-feature list (missing → `[]`) |
| `generator` | yes | `{ app: "Dither", version }` only |
| `files` | yes | `path → { size, sha256 }` |
| `document` / `width`/`height` | dyproj | |
| `name`, `description`, `author` | dyuki | display strings only |

**Removed from writers (Phase 1):** `app_version_min`. Readers still accept and
**ignore** it if present in older files. Compatibility is feature-based only.

Open algorithm (summary): secure zip → parse manifest → kind → open gate →
migrate → verify `files` hashes if present → load payload.

### Open gate (Phase 2)

| Condition | Result |
|---|---|
| `format.major` / `min_reader.major` above this app | **Refuse** (no partial load) |
| Same major, unknown `features_required` and/or `min_reader` minor above support | **Open read-only** (view + PNG export; Save / Save As disabled) |
| Migrate ladder ran ≥1 step | `migrated=true` → non-blocking warning; Save asks Save as new / Overwrite / Cancel (no sibling `.bak`) |
| Unknown optional JSON / `ext/` only | Open normally; preserve on save |

## Version matrix (major 1)

Three rules:

1. The app **reads all 1.x** while the format major is 1 (subject to
   `min_reader` / `features_required`).
2. The app **writes the minimum** `format` / `min_reader` needed by used features.
3. A **major above** the app’s own is rejected with a clear `NeedsNewerApp` /
   `UnsupportedVersion` message (no partial load).

| Minor | Features that raise `min_reader` | Minimum app that understands them |
|---|---|---|
| **1.0** | (none) | All Stage-2+ writers/readers |
| **1.1** | `soft-proof` | Soft-proof capable builds |
| **1.2** | `blocked-fs`, `blue-noise`, `dot-diffusion` | GPU dither-family builds |
| **1.3** | `gamedev-context` | Gamedev workspace builds |

Goldens: `tests/fixtures/dyproj/v1/minimal.dyproj` (1.0),
`v1.1/soft-proof.dyproj`, `v1.2/blocked-fs.dyproj`, `v1.3/gamedev.dyproj`.

## Feature registry

| id | since | required | description |
|---|---|---|---|
| `soft-proof` | 1.1 | yes | Soft-proof settings in `document.json` |
| `blocked-fs` | 1.2 | yes | Approximate blocked Floyd–Steinberg |
| `blue-noise` | 1.2 | yes | Threshold-shift blue-noise dither |
| `dot-diffusion` | 1.2 | yes | Knuth dot-diffusion dither |
| `gamedev-context` | 1.3 | yes | Non-default `GamedevContext` |
| `tiled-layers` | 2.0 | yes | Reserved; not written yet |
| `canary-optional` | 1.1 | no | **DRILL-ONLY** (`--features version-drill`) |
| `canary-required` | 1.1 | yes | **DRILL-ONLY** (`--features version-drill`) |

Writers emit the **minimum** `format` / `min_reader` required by features
actually used in the document (not the app maximum). Resaving a v1.0 file
without new features keeps `{1, 0}`.

## Preview caches

`composite.png` and `thumbnail.png` are **processed preview caches**, not the
editing source. On open they are integrity-checked best-effort only: a hash,
size, or composite IHDR mismatch with `document.json` is **ignored** (load
continues); the next Save regenerates both. Layer PNGs remain the Raw pixels.
OS Finder / Explorer thumbnails use the saved `thumbnail.png`.

## Soft-proof profiles

`document.json` → `soft_proof`: `profile_id`, `intent`, `enabled`, `bpc`,
optional `profile_display_name`.

| Id form | Meaning |
|---|---|
| `import:{sha256}` | User ICC in app data `icc/{sha256}.icc` (content-addressed; no version field) |
| `builtin:fogra51` / `builtin:fogra52` | Stable reserved ids; not shipped this release. In-app bytes revision: `BUILTIN_PROFILE_REVISION` |

**ICC bytes are not embedded in `.dyproj`.** Missing local profile → open
succeeds, soft-proof forced off, UI shows display name + short hash until
import.

## Originals

There is **no** separate original-image store in this release. Imported pixels
are the Raw `layers/*.png`. Share Copy’s `include_original_images` is
**reserved** (no-op). A future additive feature may embed an original under a
reserved path / feature id and **must** reuse the same PNG scrub.

## Limits (from `serialize/limits.rs`)

**Raise-only:** raising a ceiling later is allowed; lowering is not (existing
files that fit must keep opening). Derivation notes:
`docs/FORMAT_DECISIONS.md` (Phase 3).

| Limit | `.dyproj` | `.dyuki` |
|---|---|---|
| Archive bytes | 64 GiB | 64 MiB |
| Entry count | 20 000 | 2 000 |
| Total uncompressed | 128 GiB | 256 MiB |
| `manifest.json` | 1 MiB | 1 MiB |
| Primary JSON | 64 MiB | 16 MiB |
| Single PNG entry | 4 GiB | 64 MiB |
| Compression ratio (non-PNG) | 200 | 200 |
| Path segments / name bytes | 4 / 200 | 4 / 200 |
| Layer count (`document.json`) | 1000 | — |
| Filters per layer | 256 | — |
| `ext/` total payload | 64 MiB | — |

PNG decode caps side/pixels at **32768 / 32768²** for document layers (4096²
threshold maps). Header (IHDR) is checked before body decode.  
JSON depth default: `MAX_JSON_DEPTH` in `secure_json.rs`.

### Interactive size gate (open / import)

Before decoding layer PNGs to f32, open peeks dimensions from `manifest.json`
(`width`/`height` or `document.{width,height}`), then `document.json`, then a
PNG IHDR prefix. The app applies a **device-adaptive** side limit:

`usable = ⌊RAM/2⌋`, `max_pixels = ⌊usable/16⌋`, `side = clamp(⌊√max_pixels⌋
rounded down to a multiple of 1024, 8192, 32768)`.

| System RAM | Max side |
|---|---|
| 2 GiB | 8192 |
| 4 GiB | 11264 |
| 8 GiB | 16384 |
| 16 GiB | 22528 |
| 32 GiB+ | 32768 |

Override: `DITHER_MAX_DOCUMENT_DIMENSION`. Typed refuse:
`ProjectError::DocumentTooLarge`. No format-version bump — writers already emit
manifest dimensions.

The `/16` bytes-per-pixel divisor is the temporary peak-import heuristic for one
full-document RGBA f32 buffer (device adaptive). Soft open/save warning fires
when estimated uncompressed raster payload ≥ 256 MiB (`SOFT_SIZE_WARN_BYTES`);
pinned-tile pressure still emits `memory-warning` separately.

**GPU:** `wgpu::Limits::default()` typically caps `max_texture_dimension_2d` at
8192. Full-document editing is tile-based (not one 32K texture); GPU dither
pipelines use tile-sized textures. Interactive ABS_MAX 32768 is a CPU/tile
product ceiling, not a single GPU texture size.

## Privacy / Share Copy

Ordinary Save never writes absolute paths (CustomPng → content-hash basename),
machine names, or undo history. **Ordinary Save also scrubs every embedded
PNG** (`composite.png`, `thumbnail.png`, `layers/*`, `assets/threshold_maps/*`)
— dropping `tEXt` / `iTXt` / `zTXt` / `eXIf` / `iCCP` / `pHYs` and other
ancillary metadata — via chunk-stripping that does **not** re-encode pixels.
Preview content stays real (filter-aware full-res `composite.png`, thumbnail
≤1024 long side). Neutral thumbnail is Share Copy only.

Explicit **Share Copy** (`share_project_to_bytes`) remains the stricter mode:
omit author (default), optional compact JSON, optional neutral `thumbnail.png`.
PNG scrubbing is no longer Share-only.

Explicit **Export for older version** (`downgrade_project_to_bytes`): never
runs on normal Save; today only format `1.x` with empty loss reports.

## How to do the next real version bump

Template rehearsed by the `version-drill` canary (see
`docs/FORMAT_DECISIONS.md` «Beta readiness»). Steps:

1. **Freeze the old reader.** Tag the commit before the schema change
   (`pre-<feature>-bump`). CI builds `dyproj-cli` **without** new feature
   flags and uploads it as `reference-reader-vX.Y` (same pattern as
   `reference-reader-v1.0`).
2. **Register the feature** in `serialize/features.rs` with `since`,
   `required`, and a short description. Optional features bump `format`
   only; required features also bump `min_reader` and go in
   `features_required`.
3. **Detect usage** in `collect_used_format_features` so Save writes the
   minimum version that covers used features (never always-max).
4. **Add golden fixtures** under `tests/fixtures/dyproj/` for:
   feature-used, feature-unused (same build), plus keep prior vN goldens.
   Lock hashes in `SHA256SUMS`.
5. **Extend the matrix** (old reader opens optional / refuses required;
   new engine opens all; resave without feature stays at prior
   `format`/`min_reader`; `catch_unwind` / `catch_loader_panic` never
   panics). Keep prior matrix rows.
6. **Ship without the drill flag** in release/alpha product builds. Canary
   / rehearsal features stay behind cargo features forever or are removed
   only after a real replacement lands.

## Schemas and checklist

- JSON Schema drafts: [`docs/schema/`](./schema/)
- Format PR checklist: [`docs/FORMAT_PR_CHECKLIST.md`](./FORMAT_PR_CHECKLIST.md)

## System previews

Explorer and Quick Look read **only** `mimetype` and `thumbnail.png` (see
[`PREVIEWS.md`](./PREVIEWS.md) and [`SECURITY.md`](./SECURITY.md)). They do not
open `manifest.json`, layers, or other entries. Windows CLSIDs are frozen in
`platform/windows/dither-shell/src/registry_keys.rs`.
