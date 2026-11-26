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

Writers emit both legacy and new fields:

| Field | Required on write | Notes |
|---|---|---|
| `format_version` | yes | Legacy alias = `format.major` (still `1`) |
| `kind` | yes | `dyproj` \| `dyuki` |
| `format` | yes | `{ major, minor }` |
| `min_reader` | yes | Open gate on `major` |
| `features_required` / `features_optional` | yes (may be `[]`) | |
| `generator` | yes | `{ app: "Dither", version }` only |
| `files` | yes (Stage 4+) | `path → { size, sha256 }`; omit on legacy |
| `document` / `width`/`height` | dyproj | |
| `name`, `app_version_min`, … | dyuki | `app_version_min` **ignored** for gates |

Open algorithm (summary): secure zip → parse manifest → kind → `min_reader` /
features → migrate → verify `files` hashes if present → load payload.

## App → format support

| App release | Max format major (open) | Notes |
|---|---|---|
| 0.2.x … 0.3.0-alpha.* (pre–Stage 2 writers) | 1 | Legacy `format_version` only |
| Current (Stage 2–7) | 1 | Reads legacy + `format`/`min_reader`/`files`; writes Stage 4 container |

## Feature registry

| id | since | required | description |
|---|---|---|---|
| `tiled-layers` | 2.0 | yes | Reserved; not written yet |
| `canary-optional` | 1.1 | no | **DRILL-ONLY** (`--features version-drill`); not in release builds |
| `canary-required` | 1.1 | yes | **DRILL-ONLY** (`--features version-drill`); not in release builds |

Writers emit the **minimum** `format` / `min_reader` required by features
actually used in the document (not the app maximum). Resaving a v1.0 file
without new features keeps `{1, 0}` (§2.6 «минимальная версия»).

## Limits (from `ArchiveLimits`)

| Limit | `.dyproj` | `.dyuki` |
|---|---|---|
| Archive bytes | 16 GiB | 64 MiB |
| Entry count | 20 000 | 2 000 |
| Total uncompressed | 32 GiB | 256 MiB |
| `manifest.json` | 1 MiB | 1 MiB |
| Primary JSON | 64 MiB | 16 MiB |
| Single PNG entry | 4 GiB | 64 MiB |
| Compression ratio (non-PNG) | 200 | 200 |
| Path segments / name bytes | 4 / 200 | 4 / 200 |

PNG decode caps pixels at **32768²** for document layers (4096² threshold maps).  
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
