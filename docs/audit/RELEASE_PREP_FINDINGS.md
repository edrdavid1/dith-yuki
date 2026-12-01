# Release prep — Phase 0 findings

Source instruction: `.local-doc/file-fix.md`.  
Date: 2026-11-26. Code-only audit; no format changes in this phase.

When this document disagrees with later code, trust the code and amend this file.

---

## 1. Limits — where defined

**Mostly centralized, with a second copy and several adjacent caps.**

| Cap | Location |
|---|---|
| ZIP archive / entries / total uncompressed / JSON / PNG entry / compression ratio / path segments | `crates/engine-project/src/serialize/limits.rs` → `ArchiveLimits::{dyproj,dyuki}` |
| Same archive ceilings (duplicate for OS preview path) | `crates/dither-zip-safe/src/limits.rs` → `ArchiveLimits` + `ThumbLimits` |
| JSON nesting depth | `secure_json.rs` → `MAX_JSON_DEPTH = 64` |
| PNG decode (IHDR + decoder byte budget) | `pixels.rs` → `PngDecodeLimits` (default max side 65535, max pixels 32768²); threshold maps 4096² |
| Interactive document side / pixels | `src-tauri/src/memory_budget.rs` → `compute_max_document_dimension`; `serialize/size_gate.rs` → `DocumentSizeGate` |
| Soft size warning (estimate) | `pixels.rs` → `soft_size_warning` |

**Gaps vs SPEC / Phase 3 expectations:**

- No dedicated **layer-count** constant (SPEC suggested ≤1000).
- No dedicated **`ext/` total size** constant — unknown safe entries are ignored; allowlisted `ext/` entries use the generic per-entry fallback (`max_png_entry_bytes.min(16 MiB)`).
- Archive limits are duplicated between `engine-project` and `dither-zip-safe` (must stay in sync).

Current `.dyproj` defaults (product-raised for 32K): archive 16 GiB, entries 20 000, total uncompressed 32 GiB, manifest 1 MiB, primary JSON 64 MiB, single PNG 4 GiB, ratio 200:1.

---

## 2. `compute_max_document_dimension` vs PNG IHDR on load

**Relation:** device-adaptive open gate, separate from PNG decoder limits.

- `memory_budget::compute_max_document_dimension(ram)`: usable = RAM/2, `max_pixels = usable/16`, side = √ rounded **down to multiple of 1024**, clamp `[8192, 32768]`.
- Open path: `open_project_from_bytes_with_limits` → `peek_dimensions_from_reader` → `validate_document_size` **before** reading/decoding layer PNG bodies (`project.rs`).
- Peek order: `manifest` width/height → `document.json` width/height → **IHDR prefix only** (≤64 decompressed bytes) from `composite.png`, then first `layers/*.png`.
- Full decode (`decode_png_to_f32_with_limits`) still peeks IHDR again and refuses before allocating the pixel buffer.

**Answer:** yes — header/dimension validation runs before body/pixel decode on the interactive open path. The absolute PNG decoder ceiling (32768² / 65535 side) is independent of the RAM-derived gate; the app must pass the device gate into `with_limits`.

---

## 3. Unknown version / field / filter / major

| Case | Today |
|---|---|
| Unknown **minor** with `min_reader ≤ SUPPORTED_FORMAT` (1.3) | Opens (`check_open_gate` in `manifest.rs`). |
| `min_reader` **above** supported `{major,minor}` | Refuse `NeedsNewerApp` — **full reject**, not read-only. |
| Unknown entry in `features_required` | Refuse `UnsupportedFeatures` — **full reject**, not read-only. |
| `format_version` / major **above** supported | Refuse `UnsupportedVersion` / gate. |
| Unknown JSON fields on document/layer/filter | Preserved via `#[serde(flatten)] extra` maps (`document_dto.rs`). |
| Unknown **layer node** tag | `LayerNodeFile::Unknown(Value)` — stub + round-trip. |
| Unknown **filter algorithm_id** | Disabled `FilterKind::Placeholder` with raw params (`filter_from_file`) — **not rejection**. |
| Unknown `FilterParams` / dither mode deserialize failure | Same Placeholder path (best-effort). |
| Unknown ZIP entry (safe name, not allowlisted) | Ignored with warning (`secure_zip`). |
| `ext/` allowlisted entries | Loaded into `document.ext_blobs`, written back. |

**Diff vs Phase 2 intent:** unknown *required* features currently **refuse open**; Phase 2 wants **read-only + banner**. Unknown filters currently **Placeholder**, while Phase 1 principle says unknown filter types should **reject** (esp. for `.dyuki`).

---

## 4. Migration path and `migrated` flag

- `migrate_dyproj` / `migrate_dyuki` in `serialize/migrate.rs`: **identity for v1 only**; future major ladder stubbed.
- `OpenProjectResult` = `{ document, layer_remap }` only — **no `migrated` flag**, no `read_only` reason.
- Soft “migrations” elsewhere (e.g. `finalize_gamedev_migration`, algorithm `migrate_params`) are in-document lifts, not format-major steps and not surfaced to UI.

Phase 2 needs a new loader result state machine.

---

## 5. Soft-proof / FOGRA51 identity

- On-disk field: `document.json` → `soft_proof.profile_id: String`.
- Current product IDs: **`import:{sha256}`** (app data `icc/{sha256}.icc`).
- Legacy / constant form still in code: `builtin:fogra51` / `builtin:fogra52` (`BUILTIN_FOGRA51_ID` in `engine-color/src/soft_proof.rs`).
- Built-ins are **not shipped**; those ids are treated as **missing** (proof disabled until user import). CI keeps a FOGRA51 **test fixture** only.
- **No profile version / revision field.**
- Stale comment in `features.rs`: still says default is “disabled FOGRA51…”; actual `SoftProofConfig::default` uses empty `profile_id`.

---

## 6. `manifest.json` contents (writers today)

**`.dyproj`** (`build_dyproj_manifest_json`):

- `format_version`, `kind`, `app_version`, `created_at`, `modified_at`, `width`, `height`
- `format` / `min_reader` `{major,minor}`
- `features_required` / `features_optional` (already present — Phase 1 name `required_features` would **duplicate** unless aliased)
- `generator` `{app, version}`
- `document` `{width, height}`
- `files` → path → `{size, sha256}`

**`.dyuki`** (`build_dyuki_manifest_json`): same version/feature/`files` block, plus `name`, optional `description`/`author`, and still writes legacy **`app_version_min`** (ignored by `check_open_gate`).

No top-level `ext` map in the manifest; opaque blobs are ZIP entries under `ext/`.

---

## 7. Atomic Save temp location

`engine_io::atomic_write` (`crates/engine-io/src/atomic_write.rs`):

- Temp file is created **in the same parent directory** as the target: `.{filename}.tmp-{pid}-{nanos}`.
- Then `fsync` → `rename` (POSIX) / `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)` (Windows).
- **Requires write access to the target’s directory**, not only to the file.

**Sandbox risk (Phase 8):** under App Sandbox + user-selected file RW, sibling temp+rename can fail when the directory is not writable (common for security-scoped bookmarks). Needs a sandbox-safe path (container temp + coordinated replace, or NSFileCoordinator).

---

## 8. PNG metadata scrub on save paths

Single writer core: `write_project_to_bytes` (`share.rs`).

| Path | Scrub? |
|---|---|
| Normal Save / Save As (`ProjectWriteOptions::normal`, `strip_png_metadata: true`) | Layers, composite, thumbnail, and CustomPng embeds all run `strip_png_ancillary_chunks` |
| Share Copy (`share` opts) | Same strip path; defaults also omit author / may use neutral thumb |
| `.dyuki` pack | Threshold embeds stripped (`pattern.rs`) |

Self-encoded rasters are **chunk-stripped**, not `reencode_png_clean` (preserves encoder / color type). No separate Save As writer that bypasses scrub.

---

## 9. What `nightly.yml` runs

`.github/workflows/nightly.yml` (cron 06:00 UTC + dispatch), **macos-latest**:

1. Exhaustive `linear_to_srgb` f32 unit-interval identity (ignored release test).
2. Z9 ×50 soak (`z9_rapid_param_50_series`).
3. `srgb_to_linear` LUT vs reference (all 256).

**Does not** install or run `cargo-fuzz`. No format/security fuzz job yet (Phase 6 gap).

PR CI (`ci.yml`) covers fmt/clippy/workspace tests, Z9 smokes, GPU parity quick, hostile ICC + palette mutation, version-drill, frontend lint/typecheck/vitest. Format fuzz substitute is via normal `cargo test` (`fuzz_mutation`, `security_*`), not libFuzzer.

---

## 10. Entitlements, associations, UTI / ProgID

**macOS**

- MAS entitlements template: `src-tauri/entitlements/mas.entitlements` — App Sandbox + `files.user-selected.read-write` (TEAMID placeholders).
- Default `tauri.conf.json` `macOS.hardenedRuntime: false` (MAS build path turns this on separately via prepare scripts).
- File associations in `tauri.conf.json`: `.dyproj` / `.dyuki`, MIME `application/vnd.dither.*+zip`, exported UTIs `com.dither.app.project` / `.pattern`, conforms to `public.data` + `com.pkware.zip-archive`.
- Per-type icons + UTTypeExported declarations: `src-tauri/Info.plist`.
- Quick Look Preview + Thumbnail appex bundled via `tauri.macos.conf.json`.

**Windows**

- Associations declared in Tauri `fileAssociations` (NSIS installer path via `tauri.windows.conf.json` + `dither_shell.dll` thumbnails).
- **MSIX Store packaging is not implemented:** `scripts/package-msix.ps1` exits with error (“not implemented yet”). No AppxManifest ProgID verified in-repo.
- Store account inputs still incomplete per `docs/legal/STORE_ACCOUNT.md`.

---

## Cross-cutting deltas for later phases

1. Phase 1 `required_features` vs existing `features_required` — prefer keeping the current name or alias; do not invent a second parallel array.
2. Phase 2 read-only-on-unknown-required-feature ≠ today’s hard refuse.
3. Phase 1 “reject unknown filters” ≠ today’s Placeholder forward-compat (especially sensitive for `.dyuki`).
4. No `migrated` / `read_only` on open result yet.
5. Atomic save sibling-temp is a **confirmed MAS sandbox risk**.
6. Limits not fully unified; layer count / `ext/` budget missing; zip-safe duplicate.
7. MSIX + Windows Store associations are **release blockers** independent of format code.
8. H9 journal is implemented; Windows durability matrix still an open Phase 7 item.
9. Owner decision: **no beta file compatibility required** — simplifies removing `app_version_min` write path and Placeholder-vs-reject policy.

---

## Phase 0 status

**Complete.** Phase 1 proceeded with defaults: keep `features_required`, drop
`app_version_min` writes, document `.dyuki` data-only + originals reserved;
unknown-filter hard-reject deferred to Phase 2 open state machine.
