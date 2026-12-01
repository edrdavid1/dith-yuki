# Format decisions log

Journal of findings and choices while implementing
`.local-doc/SPEC_dither_file_format.md`. Newest entries first.

---

## 2026-11-26 — Phase 7–8 packaging prep

**In-repo Phase 8 prep completed:** app version later bumped to **3.0.0** (no
`-beta`); Help shows format **1.x**; `atomic_write` sandbox temp-dir fallback;
UTIs already in `tauri.conf.json`; QL appex embedded via `tauri.macos.conf.json`;
user docs `FILE_TYPES.md` + `site/formats.html`; privacy/README/changelog
updated; MSIX thumbnail uncertainty noted in `PREVIEWS.md`.

**Still owner-only:** see filled backlog [`docs/TECHNICAL_DEBT.md`](./TECHNICAL_DEBT.md)
(P0 TD-R1…TD-R9). GUI checklist: `docs/audit/PHASE7_STABILITY_GATES.md`. Final
summary: `docs/audit/RELEASE_PREP_FINAL.md`.

---

## 2026-11-26 — Phase 6 fuzzing in CI

Source: `.local-doc/file-fix.md` Phase 6.

- Nightly job `fuzz` in `.github/workflows/nightly.yml`: matrix over all
  `fuzz/fuzz_targets/*`, `cargo-fuzz` on nightly, **600s** per target,
  corpus cache + crash artifact upload.
- Seed corpora committed under `fuzz/corpus/<target>/` (gitignore allowlist).
- Pre-release DoD: run format-facing targets ≥30 min locally / workflow_dispatch
  and record duration / result here before ship (still pending owner run).
- ICC: `fuzz_soft_proof_icc` included in the matrix (Phase 4 acceptance).

---

## 2026-11-26 — Phase 5 preview caches

Source: `.local-doc/file-fix.md` Phase 5.

- `composite.png` / `thumbnail.png` are caches: soft integrity on open; IHDR
  mismatch with document dims drops the cache entry; never refuses load.
- PNG scrub already on ordinary Save / Share / Save As (same write path);
  Share Copy scrub covered by `phase5_preview_caches` + `save_png_scrub`.
- OS preview still reads only the saved thumbnail.

---

## 2026-11-26 — Phase 4 soft-proof robustness

Source: `.local-doc/file-fix.md` Phase 4.

### Decisions

1. **Imported profiles:** `import:{sha256}` only — no profile version field in
   `document.json` (content-addressed).
2. **Built-ins:** stable ids `builtin:fogra51` / `builtin:fogra52` plus
   `BUILTIN_PROFILE_REVISION` (code constant, bumped if bundled ICC bytes ever
   change). Not shipped this release; legacy files referencing them are treated
   as missing profiles.
3. **No ICC in `.dyproj`:** profile bytes stay in app data `icc/{sha256}.icc`.
   Embedding would enlarge the archive attack surface; deferred past this
   release.
4. **Missing profile:** open never fails. App `sanitize_config` clears
   `enabled`, keeps `profile_id` + `profile_display_name`, surfaces
   name + short hash (“Soft proof is off… Import the ICC…”).
5. **ICC fuzz:** `fuzz_soft_proof_icc` exists; CI wiring is Phase 6 (nightly
   cargo-fuzz job). Acceptance for “runs in CI” closes with Phase 6.

### Tests

`engine-color` builtin/message unit tests; `soft_proof_missing.rs` open +
round-trip.

---

## 2026-11-26 — Phase 3 limits (raise-only)

Source: `.local-doc/file-fix.md` Phase 3.

### Measured realistic heavy project (analytical)

| Metric | Realistic max | Basis |
|---|---|---|
| Document side | 32 768 | `compute_max_document_dimension` @ ≥32 GiB RAM; ABS_MAX |
| Raster layers | ~64 interactive / SPEC 1000 | Product judgment + SPEC §7 array cap |
| One layer PNG | ~4 GiB | 32768² RGBA8 uncompressed |
| Uncompressed payload | ~32 GiB | 8×32K or 32×16K layers |
| Zip entries | ≪ 20 000 | meta + layers + assets + previews |
| `document.json` | ≪ 64 MiB | tens of layers with filter stacks |
| `ext/` | unused in product | per-entry fallback was 16 MiB |

### Chosen ceilings (≈4× measured; never below prior)

| Limit | Prior | New |
|---|---|---|
| `.dyproj` archive bytes | 16 GiB | **64 GiB** |
| `.dyproj` total uncompressed | 32 GiB | **128 GiB** |
| Single PNG / entries / JSON | (already ≥4×) | **unchanged** |
| `MAX_LAYERS` | (unenforced) | **1000** |
| `MAX_FILTERS_PER_LAYER` | (unenforced) | **256** |
| `MAX_EXT_TOTAL_BYTES` | (unenforced) | **64 MiB** |

### Rule

Raising a limit later is allowed; **lowering is not**. Single module:
`crates/engine-project/src/serialize/limits.rs` (mirrored archive numbers in
`dither-zip-safe`). IHDR / size gate before body decode; test hook
`png_body_decode_count`. Soft open warning + existing save / `memory-warning`.
GPU: default wgpu 2D texture 8192; docs note tile-based editing vs ABS_MAX.

### Tests

`phase3_limits.rs`, existing `security_zip` / `document_size_gate` /
`security_json_png`.

---

## 2026-11-26 — Phase 2 open/save state machine

Source: `.local-doc/file-fix.md` Phase 2.

### Behavior

- `OpenProjectResult { migrated, read_only }` (+ session flags).
- Same-major unknown `features_required` / newer `min_reader` minor → **read-only
  open** (was hard refuse). Major above own still refuses.
- `.dyuki` import still maps soft-gate reasons back to hard errors (cannot
  view-only a pattern pack the same way).
- UI: toast on migrated / read-only open; `FormatMigrateSaveDialog` before
  overwrite Save; Save/Save As blocked when read-only.
- No sibling `.bak` (sandbox-safe default).

### Tests

`phase2_open_compat.rs`, `FormatMigrateSaveDialog.test.tsx`, version-drill
matrix updated for read-only required canary.

---

## 2026-11-26 — Phase 1 format contract (release prep)

Source: `.local-doc/file-fix.md` + `docs/audit/RELEASE_PREP_FINDINGS.md`.

### Decisions

1. **`features_required` stays the canonical name.** Phase 1 draft said
   `required_features`; code already had `features_required`. No second array.
   Missing field reads as `[]`.
2. **`app_version_min` removed from writers.** Still accepted and ignored on
   read. Dead helpers `check_app_version_min` / `min_app_version_for_filters`
   and `ProjectError::AppVersionTooOld` deleted. Compatibility is
   `min_reader` + `features_required` only. Owner: no beta-file compatibility
   required.
3. **`.dyuki` is data only.** Filters/palettes carry parameters, enums, ids,
   and display strings — never shaders, expressions, or executable content.
   Unknown filter *kinds* / modes must not best-effort execute; product policy
   for open is **reject** (Placeholder forward-compat remains for unknown
   *algorithm_id* stubs until Phase 2 hardens the open state machine — track
   that as Phase 2, do not expand executable surface).
4. **Originals:** no original-image store this release. Raw layer PNGs are the
   imported pixels. `include_original_images` remains a reserved no-op Share
   Copy flag. Future embed-original must be additive and reuse PNG scrub.
5. **Version matrix** documented in `FORMAT.md` (1.0–1.3). Goldens added under
   `tests/fixtures/dyproj/v1.{1,2,3}/`.

### Soft-proof ids

Product profiles: `import:{sha256}`. Legacy `builtin:fogra*` remain missing ids
(not shipped). No profile version field.

---

## 2026-09-29 — Clipboard fix (SPEC_dither_clipboard_fix)

Source: `.local-doc/SPEC_dither_clipboard_fix.md`.

### Diagnosis (§1) — code evidence

| Id | Symptom | Result |
|----|---------|--------|
| D1 | Global keydown steals Cmd/Ctrl+C/V/X | **Not confirmed.** `useAppShortcuts` / `bindings` have no C/V/X chords. `suppressBrowserChrome` only blocks Ctrl+Shift+C (inspect). Editable check already exists (`isEditableKeyboardTarget`). |
| D2 | Unconditional preventDefault on copy/cut/paste | **Not confirmed.** No `copy`/`cut`/`paste` document listeners. |
| D3 | Native Edit menu lacks / strips system Copy–Paste | **Confirmed (macOS).** `native_menu.rs` Edit submenu has custom Undo/Redo + “Copy ASCII *” only — no `PredefinedMenuItem::{cut,copy,paste,select_all}`. `strip_unwanted_edit_items` + `observe_edit_menu_for_system_items` remove every non-Undo/Redo item (including AppKit-injected Copy/Paste/Cut and our ASCII items) on menu open. On macOS, WKWebView text fields rely on those Edit roles for Cmd+C/V/X. Windows uses HTML `MenuBar` (no native Edit strip) — D3 N/A there. |
| D4 | Inherited `user-select: none` blocks field selection | **Partially confirmed.** No global `body { user-select: none }`, but panel chrome (Color Lab, Layers row, Preview, titlebars, etc.) sets `user-select: none` on ancestors; CSS inheritance can block selection in nested `input`/`textarea` unless fields opt back into `text`. |
| D5 | `clipboard-manager` missing | **Confirmed.** Not in `Cargo.toml`, not `.plugin(...)` in `main.rs`, no `@tauri-apps/plugin-clipboard-manager` in `frontend/package.json`. |
| D6 | No clipboard ACL | **Confirmed.** `capabilities/default.json` has no `clipboard-manager:*` permissions. |
| D7 | Wrong window capability scope | **N/A** once permissions land on `default` (`windows` already includes `main`, `panel-*`, `flex-popout-*`, `*`). |
| D8 | Swallowed clipboard errors | **Not confirmed for silent swallow.** `copyAsciiTextFn` uses try/catch and surfaces `notification`. Still used `navigator.clipboard.writeText` (webview API), not the Tauri plugin — failures are ACL/permission class once on the plugin path. |

**Live DevTools ACL string:** not captured in this pass (no interactive Copy ASCII run against a built app). Code path + missing plugin/ACL are sufficient to treat programmatic Copy ASCII as D5+D6; fix switches to `writeText` from the plugin with `clipboard-manager:allow-write-text` only (sole consumer is plain-text write).

**§7 product answers (from code, not owner):** no Cmd/Ctrl+C/V/X app shortcuts; no `readImage`/`writeImage` callers — text write only. Copyable non-input UI list left as open product question; added `.copyable-text` hook + field opt-in CSS only.

### Fix applied

- macOS Edit: Predefined Cut/Copy/Paste/Select All; strip allowlist keeps those (by action and/or title), separators, Undo/Redo, Copy ASCII *.
- Plugin + capability `allow-write-text`; frontend `copyTextToClipboard` → ASCII copy.
- `reset.css`: `input`/`textarea`/`[contenteditable]`/`.copyable-text` → `user-select: text`.
- `suppressBrowserChrome` reuses shared `isEditableKeyboardTarget`.

---

## 2026-09-27 — Ship macOS Finder content thumbnails

Product feedback: Space (Quick Look Preview) worked, but Finder icons stayed
type-only `.icns` with no content preview. Reverses the earlier Preview-only
shipping choice:

- `scripts/ci-prepare-macos-previews.sh` now builds with `--with-thumbnail`
- `tauri.macos.conf.json` embeds `DitherQuickLookThumbnail.appex`
- Docs (`PREVIEWS.md`, `ALPHA_PREVIEWS_MACOS.md`, Release notes) updated

Type icons remain as fallback when the Thumbnail extension is disabled.

---

## 2026-09-27 — Custom app icon (macOS Preferences gallery)

Source: `.local-doc/SPEC_dither_custom_app_icon.md`.

### ПРОВЕРИТЬ results

1. **objc2 crate versions (§0):** crates.io at implement time → `objc2 0.6.4`,
   `objc2-app-kit 0.3.2`, `objc2-foundation 0.3.2`. Feature names
   `NSApplication` / `NSWorkspace` / `NSImage` / `NSBitmapImageRep` still match
   docs.rs. `NSWorkspace.setIcon_forFile_options` returns `bool`
   (false = soft failure). Clearing uses `None` for the image argument.
   `NSApplication::sharedApplication` requires `MainThreadMarker`.
   Kept legacy `cocoa`/`objc` for existing titlebar/menu code; new icon path
   uses objc2 only (no dual call sites for the same API).

2. **Icon asset pipeline (§3):** no `scripts/build-icons.*` in repo. Alt
   variant uses shipped `src-tauri/icons/app-icon-2.icns` copied to
   `icons/alt/alt2.icns` and bundled via `tauri.macos.conf.json`
   `bundle.resources` → `icons/alt/alt2.icns`. Id `alt2`, marked
   `TODO(design)`. UI thumbnails: 128² PNG under `frontend/public/app-icons/`.

3. **Settings store (§4):** Preferences UI prefs live in
   `localStorage` key `dither.shellPrefs` (`ShellContext`). Added field
   `appIconId`. Rust cannot read localStorage before the WebView, so
   `set_app_icon` also mirrors the id to `{app_data}/app_icon.json` for
   unconditional startup reapply (§5.2). Shell field remains the Preferences
   store; the mirror is not a second user-facing settings system.

4. **Finder refresh (§9.7):** call `NSWorkspace.noteFileSystemChanged(_:)`
   after a successful `setIcon`. Included prophylactically; packaged `.app`
   visual confirmation still recommended on device.

5. **codesign after setIcon (§7):** Ad-hoc (T0) experiment on a fresh
   `codesign --force --deep --sign -` copy of
   `target/release/bundle/macos/Dither Yuki.app`:
   - **Before** `setIcon`: `codesign --verify --deep --strict` → valid.
   - **After** `setIcon(alt2.icns)` (returns `true`): `--strict` fails with
     `resource fork, Finder information, or similar detritus not allowed`
     / `Disallowed xattr com.apple.FinderInfo` on the `.app` bundle root.
   - **`codesign --verify --deep` without `--strict`**: still accepts the
     bundle; `Contents/MacOS/<binary>` remains `--strict`-valid (custom icon
     is Finder metadata on the bundle, not a rewrite of signed `Contents/`).
   - **After** `setIcon(nil)` clear: `--strict` valid again.
   - Conclusion: Persistent path is **kept enabled**. The `--strict` failure
     is the normal Finder custom-icon xattr, same class of change Telegram
     uses; disabling Persistent would only leave Session Dock. T1/T2
     (Developer ID) still should be spot-checked on a real signed build when
     those identities are available — expected same FinderInfo pattern.
   - Stale local `Dither Yuki.app` without re-sign already failed verify both
     before and after (unrelated missing resources); not used as baseline.

6. **Dev-loop “app keeps closing” (2026-09-27 follow-up):**
   - Terminal showed `File src-tauri/icons/.DS_Store changed. Rebuilding
     application…` — Tauri `dev` watcher restarted the process whenever Finder
     touched `.DS_Store` under `icons/` (added with alt assets). Removed the
     `.DS_Store` files; root `.gitignore` already ignores them.
   - Hardened apply path: skip `NSWorkspace.setIcon` unless
     `bundlePath` ends in `.app` (avoids writing Finder icons onto
     `target/debug` during `tauri dev`); never pass `nil` to
     `setApplicationIconImage` (restore via `iconForFile`); wrap apply in
     `catch_unwind`.

### Implementation notes

- Commands: `list_app_icons`, `get_app_icon`, `set_app_icon` (macOS apply;
  Windows/Linux list empty / set errors).
- Preferences «App icon» section gated by `isMacOS()` — absent on Windows.
- Session Dock always applied; Persistent failure surfaces inline warning
  (English placeholder until §11.2 copy is finalized).

### Open questions (§11) — unchanged

1. Final variant count/designs. 2. Warning copy. 3. Beta flag vs ship now.
4. Mac App Store / sandbox implications for Persistent.

---

## 2026-09-27 — Beta readiness (`.dyproj` Save hygiene + version drill)

Source: `.local-doc/SPEC_dither_beta_readiness.md`.

### ПРОВЕРИТЬ results

1. **Threshold map path hash vs `manifest.files` (§0):**
   - `assets/threshold_maps/{hash}.png` basenames use **BLAKE3 truncated to 32 hex**
     (`serialize/assets.rs` → `content_hash`).
   - `manifest.files[*].sha256` uses **SHA-256** (`sha256_hex`). Different
     algorithms on purpose; do not conflate them.

2. **`.dyproj` `author` field (§1.2):**
   - `build_dyproj_manifest_json` does **not** write `author`.
   - `NormalizedManifest.author` exists for shared normalize (used by `.dyuki`).
   - Share Copy `include_author` is a no-op for `.dyproj` today
     (`let _ = opts.include_author` in `share.rs`). «Omit author» is meaningful
     for `.dyuki` / future dyproj File Info only.

3. **`.dyuki` PNG scrub (§4.4):**
   - Pattern pack previously embedded threshold PNGs as-is.
   - **Now** also runs `reencode_png_clean` on embeds (same hygiene as dyproj).
   - `thumbnail.png` for patterns is already critical-chunks-only via the
     thumbnail encoder.

### Goal A implemented

- `ProjectWriteOptions::normal().strip_png_metadata = true` (was Share-only).
- Ordinary Save scrub path:
  - **Imported embeds** (threshold maps): `strip_png_ancillary_chunks`
    (critical chunks only; preserves IHDR color type / grayscale).
  - **Self-encoded rasters** (layers / composite / thumbnail): also
    `strip_png_ancillary_chunks` only — **never** `reencode_png_clean`.
    Metadata scrub and preview quality are independent axes; re-encoding
    would replace the deterministic thumbnail encoder with the generic
    image-crate path. Normal Save keeps real ≤1024 preview + full-res
    filter-aware `composite.png` (Share Copy alone may opt into neutral thumb).
- Share Copy exclusives unchanged: omit-author / neutral thumb / compact JSON.
- Tests: `tests/save_png_scrub.rs` (metadata absence + real preview dims).
- **Original-image storage (deferred):** when implemented, the same mandatory
  PNG ancillary scrub MUST apply to stored originals (SPEC §1.3 forward note).
  Prefer `strip_png_ancillary_chunks` when color type / pixels must be preserved.

### Goal B implemented

- Cargo feature `version-drill` on `engine-project` (off by default; must not
  be enabled in release/alpha product builds).
- Canary features `canary-optional` / `canary-required` + `canary-drill` layer
  node + `canary_note` document field — all `#[cfg(feature = "version-drill")]`,
  marked `DRILL-ONLY-CANARY-MARKER`.
- `check_open_gate` compares full `{major,minor}` against `SUPPORTED_FORMAT`.
- Writers compute `format` from any used feature and `min_reader` from
  **required** used features only (§2.6 minimum-version default).
- Thin CLI: `dyproj-cli open <path>` (`crates/engine-project/src/bin/dyproj-cli.rs`)
  — CI artifact name `reference-reader-v1.0` when built without `version-drill`.
- Fixtures: `tests/fixtures/dyproj/drill/{optional,required,neither}-used.dyproj`
  (v1.0 golden remains `dyproj/v1/minimal.dyproj`).
- Matrix tests: `version_drill_old_reader.rs` (default CI) +
  `version_drill.rs` (`--features version-drill`).

### §2.6 decision (awaits product owner confirmation)

**Implemented default: «минимальная версия»** — resave without new features
keeps `{1, 0}`. Alternative «always upgrade» is recorded as open question §4.2;
not treated as final without owner sign-off.

### Open questions status (§4)

1. dyproj `author` — none today; product to decide if File Info Author appears.
2. §2.6 — awaiting owner confirmation of minimum-version default.
3. Original-image scrub — pre-recorded requirement above.
4. dyuki scrub — closed: now shares the same re-encode path for embeds.

---

## 2026-09-22 — Windows NSIS installer branding

Source: `.local-doc/SPEC_dither_installer_branding.md`.

### Assets pipeline

- Source PNGs / ICO live in `src-tauri/icons/win-setup/` (design export).
- Converted to BMP3 24-bit BI_RGB via Pillow (ImageMagick not required on
  agent machine): `sidebarImage.bmp` 164×314, `headerImage.bmp` 150×57,
  `uninstallerHeaderImage.bmp` 150×57. Exact sizes matched source PNG;
  no forced resize/distort.
- `installerIcon.ico` already contains 16 / 32 / 48 / 256 (plus 64 / 128).
- Wired in `tauri.windows.conf.json` → `bundle.windows.nsis.*`.
- Validator: `scripts/validate-installer-assets.sh` (Python BMP/ICO header
  parse). Runs in `beforeBundleCommand` (Windows) and as an explicit step
  in `.github/workflows/release.yml` / `windows-release.yml` before NSIS
  build. Fail-loud; no auto-reconvert.

### Installer copy (product text, 2026-09-22)

Final English copy wired in `src-tauri/nsis/hooks.nsh` via `!define MUI_*`
(Welcome / License / Directory / Finish / Uninstall confirm). **No custom
`nsis.template`** — SPEC §0 forbids it; overrides work because hooks are
`!include`'d before `MUI_PAGE_*`.

End-user agreement: `docs/legal/USER_AGREEMENT.txt` (edit this). Software
license remains `LICENSE`. Installer license page shows the generated
`docs/legal/INSTALLER_ACCEPTANCE.txt` (agreement + LICENSE), rebuilt by
`scripts/build-installer-acceptance.sh` before Windows bundle / in CI.
`bundle.licenseFile` points at that generated file.

Corrections vs a draft that suggested a full `.nsi` fork:
- `nsis.license` is not a Tauri field — license page uses
  `bundle.licenseFile` (`../LICENSE`, FCL-1.0 text).
- Header bitmap is **150×57**, sidebar **164×314** (not 164×314 for header).
- `LangString` after `MUI_LANGUAGE` cannot drive Welcome/Finish in Tauri’s
  template (pages are inserted *before* language files). Direct `MUI_*`
  defines in hooks are the right mechanism.
- Do not hardcode `MUI_FINISHPAGE_RUN` to an `.exe` path — Cargo binary is
  `dither.exe`; Tauri already uses `RunMainBinary`.
- Welcome text uses `$${VERSION}` so version expands after Tauri’s
  `!define VERSION`, not as empty at hooks-include time.
- InstFiles subtitle from the copy sheet was **not** applied (global
  `MUI_PAGE_HEADER_*` would leak onto other pages).

Uninstall confirm explicitly states `.dyproj` / exports are kept.

### ПРОВЕРИТЬ — `installMode` (schema, `@tauri-apps/cli` 2.11.4)

Checked `node_modules/@tauri-apps/cli/config.schema.json` →
`definitions.NSISInstallerMode`:

| Value | Effect (from schema) |
|---|---|
| `currentUser` (default) | No admin; metadata under HKCU |
| `perMachine` | Admin; Program Files; HKLM |
| `both` | User chooses at install; **still requires admin** even for per-user |

**Interim choice:** `currentUser` (schema default + SPEC example). Earlier
previews note preferred per-machine for HKLM ShellEx; hooks already use
`SHCTX`, so HKCU registration works under currentUser. Final mode still
open (§6.4).

### ПРОВЕРИТЬ — Finish sidebar vs Welcome

Schema `NsisConfig.sidebarImage`: *“bitmap for the Welcome page and the
Finish page”* — single shared image. No separate Finish sidebar parameter
in CLI 2.11.4. Confirmed in upstream `installer.nsi`: one
`MUI_WELCOMEFINISHPAGE_BITMAP`.

### ПРОВЕРИТЬ — `installerHooks` vs MUI copy overrides

Upstream template (`tauri` `installer.nsi`): `!include "{{installer_hooks}}"`
runs **before** `!define PRODUCTNAME` / `VERSION` and before
`!insertmacro MUI_PAGE_*`. Static `!define MUI_WELCOMEPAGE_*` /
`MUI_FINISHPAGE_*` in `hooks.nsh` apply. Product copy is now set there
(see above). `NSIS_HOOK_*` macros remain for install/uninstall side effects
only.

### ПРОВЕРИТЬ — macOS `cargo-xwin` vs `windows-latest` identity

Not verified this session (no release build / binary compare). Release
artifacts MUST continue to come from `windows-latest` jobs; macOS
cross-compile remains optional for local iteration only.

### §6 status

1. Welcome / Finish / License / Directory / Uninstall copy — **set**.
2. Publisher/copyright — `vasdas` in `tauri.conf.json`.
3. License page — **on** via `bundle.licenseFile` →
   `docs/legal/INSTALLER_ACCEPTANCE.txt` (USER_AGREEMENT + LICENSE).
4. `installMode` — interim `currentUser` (still confirm).
5. Languages — interim `["English"]`, selector off.
6. Assets — `win-setup` BMPs/ICO.
7. Finish sidebar — shared with Welcome.

### §5.3 checklist

Not run this session (no Wine / Windows VM pass). DoD incomplete until
VM checklist is documented.

---

## 2026-09-21 — Previews SPEC: Stage A + early ПРОВЕРИТЬ

Source: `.local-doc/SPEC_dither_previews_full.md`.

### §3.4 — Will old loaders reject `thumbnail.png`?

**Checked in current tree (this repo, Stage 4+ loader):**
- `thumbnail.png` is already on the semantic allowlist
  (`secure_zip::is_allowlisted_entry`).
- Unknown *safe* names are ignored with a warning, not a hard error
  (`EntryClass::Unknown` → warning).
- Missing `thumbnail.png` does not block open; hash mismatch on `files`
  is a warning path for integrity, not a refuse-to-open for thumb alone.

**Public / shipped binaries:** no separate released “strict allowlist that
rejects unknown entries” build was found in-repo. Product Q §18.8 remains
open if any older external builds exist; until then writing `thumbnail.png`
is safe for current readers. Result: **proceed with Stage A**.

### Thumbnail encode contract (§3.1)

| Decision | Choice |
|---|---|
| Max long side | 1024 (was 512) |
| Resize filter | `image::Lanczos3` |
| Color / gamma | Resize in the `image` crate working space (approx. gamma); **not** a linear light pipeline. Same path on all platforms via Rust. |
| PNG encoder | `png` crate: `Compression::Fast`, `FilterType::Sub`, `AdaptiveFilterType::NonAdaptive`, RGBA8 only, no ancillary chunks |
| Size budget | ≤ 3 MiB; step-down sides 1024→768→512→384 |
| Failure | Never blocks save; log warning (no paths); write 1×1 transparent placeholder |
| Cache | Process LRU (8) keyed by blake3 of source RGBA |
| `.dyuki` | MUST write `thumbnail.png` = pattern applied to temporary sample 1024×768 (`TODO(design)`) |
| Share Copy | New `include_preview` (default true); false → neutral placeholder |

### Product defaults for open Qs (§18) until owner answers

| Q | Interim |
|---|---|
| Min macOS | `10.15` from `tauri.conf.json`. Space preview API needs 12+ → use data-based `QLPreviewProvider` with deployment target 12.0 for Preview appex; Thumbnail appex can stay 10.15. |
| Min Windows | Windows 10 (align with Tauri when verified). |
| Alpha signing | Existing `scripts/macos-self-sign-cert.sh` (T1 self-signed). |
| Installer mode | TBD — prefer per-machine HKLM; fall back HKCU if Tauri per-user. |
| Phase 2 Peek | After phase 1 + security review. |

### Stage C — icons / UTI (2026-09-21)

- Per-type icons already shipped (`proj-icon` / `pattern-icon` icns+ico) via
  `tauri.*.conf.json` resources + `Info.plist` / NSIS hooks.
- Legacy MIME aliases (`application/x-dither-project|pattern`) added to
  `UTExportedTypeDeclarations` as a string array (Tauri `fileAssociations`
  only carries one `mimeType`; merge plist is the source of truth for tags).
- Tauri ProgIDs remain spaced (`Dither Project` / `Dither Pattern`) — ShellEx
  binds to those names, not `Dither.Project` from the SPEC appendix.

### Stage D — macOS Quick Look wired to `dt_extract`

- Swift `DitherThumb` + bridging header; Preview/Thumbnail call Rust.
- `scripts/build-quicklook.sh` builds universal `libdither_thumb_ffi.a`.
- **Product (2026-09-21):** ship **Preview only**. Finder keeps document-type
  `.icns`; Space / `qlmanage -p` show `thumbnail.png`. Thumbnail appex is not
  embedded (opt-in via `--with-thumbnail` for experiments).

### Stage E — Windows thumbnail provider

- `platform/windows/dither-shell` COM DLL (`IInitializeWithStream` +
  `IThumbnailProvider`), CLSID `{BC7D0A00-220F-46DD-AAA8-C754864EE648}`.
- Cross-checked with `cargo check --target x86_64-pc-windows-gnu`.
- NSIS hooks register ShellEx + versioned DLL folder.
- Release stages `dither_shell.dll` via `tauri.windows.conf.json` resources /
  `scripts/ci-prepare-windows-previews.sh`.
- Autotest via `IShellItemImageFactory` on `windows-latest`: still TODO.

---

Scaffolding under `platform/macos/DitherQuickLook/` (fixed-image spike).
**Project generation:** XcodeGen (`project.yml`), not a committed `.xcodeproj`.
Full T1 quarantine PASS/FAIL on a clean Mac is **manual** — not claimed here.
`xcodegen` generates the project; full **Xcode.app** is required for
`xcodebuild` (Command Line Tools alone are not enough). Agent machine had
CLT only — appex compile is owner-side.

---

## 2026-09-21 — Fix: open panic on dangling dither `palette_id`

User file `te.dyproj` (format 1.0) saved with `palette_id: 1` and
`palettes: []`. Open panicked in `id_remap::remap_filter_params`
(`expect("dither palette_id mapped")`).

Cause: Color Lab persists `lastCreatedId` in localStorage; Effects sync
wrote that id onto a new document that had no palettes.

Fix:
- Remap heals dangling DitherV2 palette refs → `None` (no panic); orphan
  PaletteQuantize → Placeholder with raw params.
- Save sanitizes dangling dither palette ids in `DocumentFile::from_document`.
- Frontend: clear stale `lastCreatedId` when not in `listPalettes`; Effects /
  add-filter only bind ids present in the current document.

---

## 2026-09-21 — Review close-out: fuzz + lint:ipc + Share UI

Product review (SPEC attachment) rejected premature “DoD closed”: fuzz targets
and a first local run are in §17 now; nightly CI can wait. `lint:ipc` is
security-adjacent (§9.8). Share Copy needs UI + a parse-result defaults test.

### Done in this pass
- **Fuzz:** `fuzz/` crate (workspace-excluded) with
  `fuzz_open_dyproj`, `fuzz_open_dyuki`, `fuzz_manifest`, `fuzz_png_limits`,
  `fuzz_migrate`; corpus seeded from goldens. Smoke: ~60s dyproj (~953k exec,
  0 crashes) + ~10s each other target (0 crashes). Full 30 min × 5 local run
  started; recipe in `fuzz/README.md`.
- **CI substitute:** `crates/engine-project/tests/fuzz_mutation.rs` (mutate
  goldens + proptest) — 6/6 green; no panic.
- **lint:ipc:** audit in `frontend/src/shared/ipc/INVOKE_AUDIT.md`; baseline
  allowlist for FlexLayout/LayoutContext/PopoutTestWindow (no archive paths in
  args). `npm run lint:security` (= ipc + html) green; new raw invokes fail CI.
- **Share Copy UI:** `ShareCopyDialog` (SPEC §11 defaults) wired from File →
  Share Copy…; vitest checks default checkbox matrix. Engine
  `share_copy_defaults_have_no_privacy_leaks` parses the ZIP (paths, author,
  originals, PNG ancillary chunks).

### Definition of Done (§17) status

| Criterion | Status |
|---|---|
| v1 goldens open, SHA256SUMS locked | Done |
| Security corpus (zip/json/png) no panic | Done |
| Fuzz targets + local run (no crash) | Done smokes + mutation CI; 30 min×5 running |
| Fuzz nightly CI schedule | **Deferred** |
| Min format on write without new features | Done (`1.0`) |
| Round-trip + preservation | Done |
| Deterministic Share Copy | Done |
| No HTML sinks for file strings | Done (`lint:html`) |
| IPC via `shared/ipc` (new code) | Done (`lint:ipc` + baseline) |
| Share Copy privacy defaults (parse result) | Done |
| Docs §15 | Done |

### Still deferred / product
- Nightly CI job for 30 min × 5 fuzz targets
- Migrate FlexLayout raw invokes off the allowlist (tracker debt)
- OS thumbnails / QuickLook (§19.5)
- Product Qs in SPEC §19

---

## 2026-09-21 — Close-out: Share Copy IPC + DoD report

### Wired after Stage 7
- IPC `share_project_copy` + `DocumentService::share_project_copy` (export only;
  does not change project path / dirty).
- UI: File → **Share Copy…** (MenuBar + native macOS menu).
- Determinism: Share Copy uses fixed timestamp `"0"`; payload maps are
  `BTreeMap`-ordered; tests
  `share_copy_is_byte_identical_for_same_document` and
  `write_with_fixed_timestamp_is_deterministic` green.

### Definition of Done (§17) status (superseded by review close-out above)

| Criterion | Status |
|---|---|
| v1 goldens open, SHA256SUMS locked | Done |
| Security corpus (zip/json/png) no panic | Done (unit/integration) |
| Fuzz 30min nightly | Was deferred too aggressively — see review close-out |
| Min format on write without new features | Done (`1.0`) |
| Round-trip + preservation | Done |
| Deterministic Share Copy | Done |
| No HTML sinks for file strings | Done (`lint:html`) |
| Share Copy privacy defaults | Done (engine test + IPC) |
| Docs §15 | Done (`FORMAT.md`, `SECURITY.md`, schemas, checklist) |

### Still deferred / product (historical — updated above)
- `cargo-fuzz` targets + CI nightly
- `lint:ipc` still fails on pre-existing FlexLayout/raw invoke callers
- OS thumbnails / QuickLook
- Share Copy options UI (defaults only via IPC opts)
- Product Qs in SPEC §19

### Test snapshot (this close-out)
- `engine-project --lib`: 410 tests (incl. new determinism)
- `golden_v1` / `preservation_forward` / `security_*`: previously green
- `cargo check -p dither`: ok
- `npm run lint:html`: ok

---

## 2026-09-21 — Stage 7: docs close-out

- Expanded `docs/FORMAT.md` (layout, MIME, limits table, Share/downgrade).
- Added `docs/SECURITY.md`, `docs/FORMAT_PR_CHECKLIST.md`.
- Hand-written JSON Schema drafts under `docs/schema/` (schemars codegen
  deferred — avoid new deps; schemas document the on-disk shape).
- Fuzz targets / nightly still deferred (noted in SECURITY.md).

---

## 2026-09-21 — Stage 6: UI / IPC hardening

- `tauri.conf.json` CSP: `default-src 'self'`, `script-src 'self'` (no
  `unsafe-inline`/`unsafe-eval`), limited `img-src` (`tile:` + asset),
  `connect-src ipc:`. `style-src` keeps `'unsafe-inline'` for current CSS.
- Frontend `lint:html` / `lint:security` greps for `dangerouslySetInnerHTML` /
  `.innerHTML=` outside tests (alongside existing `lint:ipc`).
- `ipc_guard::catch_loader_panic` wraps `.dyproj` open; JoinError on
  `spawn_blocking` remains a second boundary.
- `sanitize_filename` already in engine (Stage 5); SVG `escape_xml` + export
  asserts no `<script>` / `foreignObject` / href hooks; GPL `Name:` strips
  newlines and formula prefixes.

---

## 2026-09-21 — Stage 5: Share Copy / downgrade / privacy

- `share_project_to_bytes` + `ShareCopyOptions` (strip metadata default on,
  author off, originals off, compact off). Strip = decode→re-encode PNG.
- `downgrade_project_to_bytes` / `plan_downgrade`: explicit only; today target
  must be format `1.x` and losses are empty (no live post-1.0 features).
- `sanitize_filename` for Save As suggestions (§9.8).
- `scan_archive_for_privacy_leaks` greps JSON/text for `/Users/`, `/home/`,
  drive letters, `file://`. Normal save already rewrites CustomPng to basenames.
- Ordinary Save goes through the same `write_project_to_bytes` core as Share.
- **UI:** File → Share Copy… → `share_project_copy` IPC (after Stage 7 close-out).

---

## 2026-09-21 — Stage 4: container / preview / hashes / MIME

- Writers emit `mimetype` first (Stored), then `manifest.json`, then
  lexicographic payload; fixed DOS mtime `1980-01-01`, unix `0o100644`,
  PNG Stored / JSON Deflated, `large_file(true)` for ZIP64 readiness.
- `.dyproj` save always writes `composite.png` + `thumbnail.png` (≤1024 long
  side for thumbnail). **2026-09-22:** both use a **filter-aware** render
  (enabled stacks applied per layer, then Porter-Duff over + opacity) so Space /
  Explorer previews match the viewport. Falls back to Raw-flat if filter apply
  fails. Non-Normal blend modes still deferred.
- `.dyuki` thumbnail deferred (no raster in pack); mimetype + `files` hashes
  still written.
- `manifest.files` holds sha256+size for every payload entry except
  `mimetype` / `manifest.json`. Legacy archives without `files` skip the check.
- Threshold map basenames remain 32-hex BLAKE3; `manifest.files` uses full
  SHA-256. Allowlist still accepts 32 or 64 hex names.
- MIME primary: `application/vnd.dither.{project,pattern}+zip` in
  `tauri.conf.json` / `Info.plist`. Reader also accepts legacy
  `application/x-dither-*`.
- `mimetype` remains optional on **read** (v1 goldens); required on **write**.

---

## 2026-09-21 — Stage 3: forward-compat

- File DTOs carry `#[serde(flatten)] extra` maps.
- Unknown `node` tags become invisible Adjustment stubs with
  `extra["__forward_compat_node"]` holding the original JSON; save emits the
  original object again.
- `Document.ext_blobs` holds allowlisted `ext/...` entries across open→save.
- Live compositor walks still only see Leaf/Group (stubs are non-visible).

---


- Open path uses `normalize_manifest_value` + `check_open_gate`
  (`min_reader.major`, `features_required`, then `format_version` migrate ladder).
- Writers emit both legacy fields and `format` / `min_reader` / `generator` /
  `features_*`. Documents without new features still write `format_version: 1`.
- `.dyuki` `app_version_min` is still **written** (old readers) and **accepted**
  with `#[serde(default)]`, but **not enforced** on unpack.
- `check_app_version_min` remains as a unit-tested helper for now; call sites in
  the open path removed.

---


Audited `FilterParams`, `DitherParamsV2`, `DitherModeV2`, palette payloads, and
`algorithm_id` wiring:

| Source field | Type | Executable? | Notes |
|---|---|---|---|
| All numeric filter params | `f32` / `u8` / `u16` / `u64` / bool | No | Validated ranges at apply-time |
| Enum modes (`DitherModeV2`, glitch, …) | closed enums | No | Unknown → deserialize error or Placeholder |
| `palette_id` | id | No | Remapped; missing → error |
| `CustomPng.path` | string | **Path data only** | On save rewritten to `{blake3}.png` basename; open materializes from zip into content-addressed cache — never executed, never shell’d |
| `algorithm_id` | string | **Whitelist** | Resolved via registry; unknown → disabled Placeholder, not dynamic load |
| `Placeholder.raw_params` | JSON | Opaque data | Not evaluated |
| Palette colors | linear RGB floats | No | |

**No** WGSL/GLSL shaders, expressions, scripts, plugin paths, or `dlopen` names
are accepted from files today. If a future filter adds code-like params, it MUST
be blocked at ingest (whitelist id only) and registered as a required feature.

---

## 2026-09-21 — Stage 1: secure_zip allowlist vs SPEC threshold hash length

SPEC §6.2 allowlist shows `assets/threshold_maps/[0-9a-f]{64}.png` (SHA-256).
**Current code** names threshold maps with **32 hex chars** (BLAKE3 truncated, see
`serialize/assets.rs`). Stage 1 allowlist accepts **32 or 64** hex so v1 goldens
and existing projects open; Stage 4 may migrate naming to full SHA-256 in
`manifest.files` without breaking the loader.

`mimetype` is validated when present but **not required** until Stage 4 (v1
archives omit it; loader records a warning).

Sanitize truncates by Unicode scalar count (not grapheme clusters); full
grapheme-aware trim is a follow-up if product requires it.

---

## 2026-09-21 — Stage 0: how released parsers treat the manifest (§5.1)

### Released app versions (public alpha)

- In-repo app version: `0.3.0-alpha.6` (`src-tauri/Cargo.toml`).
- Public releases documented from **0.2.0** (self-update), **0.3.0-alpha.\*** tags,
  and the then-current **1.0.x-beta** channel (`docs/RELEASE.md`, README).
  The app channel is **2.0.x-beta** as of November 2026; this paragraph is the September record.
- On-disk format for both `.dyproj` and `.dyuki` is still **`format_version = 1`** only (`SUPPORTED_DYPROJ_VERSION` / `SUPPORTED_DYUKI_VERSION`).

### Manifest deserialize behavior (current code)

| Struct | Path | `deny_unknown_fields`? | Unknown JSON keys |
|---|---|---|---|
| `Manifest` | `serialize/migrate.rs` | **No** | Ignored by serde default |
| `PatternManifest` | `serialize/pattern.rs` | **No** | Ignored by serde default |
| `DocumentFile` / layer / filter DTOs | `serialize/document_dto.rs` | **No** | Ignored |

Implications for the Stage 2 manifest redesign:

1. **Safe to add** new optional/nested fields (`format`, `min_reader`, `features_*`, `files`, `generator`, …) to files that still ship `format_version: 1`. Older builds ignore unknown keys and keep opening the file.
2. **Not safe to bump** `format_version` above `1` in files that old builds must open: `check_format_version` rejects `found > supported` with `UnsupportedVersion`. Writers MUST keep writing the minimum major needed (SPEC §5.3).
3. **`format_version` remains required** on both manifests today (no `#[serde(default)]`). Keep writing the legacy alias forever for released parsers.
4. **`.dyuki` `app_version_min` is required** on `PatternManifest` (no default). Stage 2 will stop *using* it for compatibility gates but MUST still **accept** it when reading v1 files. New writers SHOULD omit it only after a soft transition that keeps a defaulted field on the reader (`#[serde(default)]` or `Option`). Decision for Stage 2 write path: omit after reader accepts absence; until then keep writing for byte-compat with current readers.
5. **Duplicate JSON keys** are not rejected (`serde_json` keeps the last value). Stage 1 MUST add an explicit duplicate-key rejector (SPEC §7.1 / T8).
6. **Kind check** is separate from version: `manifest.kind` must match open context (`KindMismatch`).
7. Zip I/O today (`serialize/archive.rs`) uses the `zip` crate with no entry allowlist, no compression-ratio limits, and allocates from declared `uncompressed_size` — Stage 1 `secure_zip` replaces this as the sole entry point.

### Safe Stage 2 migration path (chosen)

- Keep writing `format_version: 1` (legacy alias = `format.major`) for documents that only use v1 features.
- Add new fields alongside; old apps ignore them.
- Treat missing `format` / `min_reader` as derived from `format_version` (SPEC §5.2).
- Do **not** require new fields when reading v1 goldens.

### Open product questions (unchanged from SPEC §19)

Limits, Save-over-migrated behavior, original-image storage, shader/expression filters, OS thumbnails, exact public version matrix — deferred to product owner.

---

## 2026-09-21 — Stage 0: golden fixtures policy

- Location: `crates/engine-project/tests/fixtures/{dyproj,dyuki}/v1/`.
- Files are **immutable** after commit: CI locks SHA-256 via `SHA256SUMS`.
- Regeneration only with explicit `GENERATE_GOLDEN_V1=1` for *new* fixture names; existing hashes must not change.
- Snapshot assertions cover open success + structural fields (size, layer count, filter kinds), not full pixel dumps (pixels covered by existing unit round-trips).

---

## 2026-09-28 — Windows shell previews (SPEC_dither_windows_previews)

Code is in place. Items marked **ПРОВЕРИТЬ** were **not** run on a live Explorer. Do not treat them as verified.

| Item | Decision until a Windows run |
|---|---|
| Minimum Windows | Unchanged from the installer: Windows 10 and 11. Not re-probed. |
| HKCU thumbnail registration (§7.1) | Still `installMode: currentUser`, keys under `SHCTX` (HKCU). Whether Explorer loads an HKCU thumbnail provider is **unverified**. |
| ProgID (§6.1) | `Dither Project` / `Dither Pattern`, matching Tauri `fileAssociations[].name`. No `reg export` from an installed build in this pass. |
| `Shell Extensions\Approved` | Not written. Add only if a target machine refuses the provider without it. |
| No-preview HRESULT | `WTS_E_FAILEDEXTRACTION` (`0x8004B200`). `E_FAIL` / `E_NOTIMPL` were not compared on Explorer. |
| DIB orientation | Top-down (`biHeight < 0`). The calibration fixture's "F" is the check; it has not been opened in Explorer. |
| Preview `AppID` | `{6d2b5079-2f0b-48dd-ab7f-97cec514d30b}` (documented 64-bit `prevhost.exe`). Per-user `PreviewHandlers` under HKCU is written with `SHCTX` and is **unverified**. If `currentUser` cannot register the pane, the alpha pane stays unavailable. |
| Peek | Not tested. Unsupported until a Windows run shows that Peek uses the registered preview handler. |
| ARM64 DLL vs x64 app | Installer prefers `dither_shell_arm64.dll` / `dither_shell_x64.dll` when those files exist, otherwise the single bundled `dither_shell.dll`. A second ARM64 binary is not produced by the current CI script. |
| Control Flow Guard | `scripts/build-dither-shell.sh` passes `-C control-flow-guard=checks`. This rustc accepts the flag. A Windows link of the DLL with that flag was not run here. |
| `cargo xwin` / both MSVC targets | Not run. Host tests and `cargo check --target x86_64-pc-windows-gnu` were run. |
| `IShellItemImageFactory` on a runner without Explorer | Implemented as `dither-shell-diag shell-thumb`. Not executed. |

Geometry (R1): `dt_extract` does not upscale and does not pad. The Windows thumbnail bitmap is `bitmap.width × bitmap.height`. macOS `contextSize` is `bitmap pixels / scale`, drawn with `CGRect(origin: .zero, size: contextSize)` after correcting an identity CTM so the rect covers the pixel buffer.

CLSID preview (frozen): `{C8BC1EC9-FB9C-4374-9925-D82D2819A965}`. Thumbnail CLSID unchanged.

