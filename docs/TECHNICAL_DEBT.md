# Technical debt

Living list of known debt and deferred work. Newest release-blocking items first.
Close an item by deleting it or moving a one-line note to `FORMAT_DECISIONS.md` /
`PERF_DECISIONS.md` when the decision is final.

Related: [`audit/RELEASE_PREP_FINAL.md`](./audit/RELEASE_PREP_FINAL.md),
[`audit/PHASE7_STABILITY_GATES.md`](./audit/PHASE7_STABILITY_GATES.md),
[`.local-doc/file-fix.md`](../.local-doc/file-fix.md) (local).

---

## P0 — Blocks store submit (owner / packaged builds)

These are not “nice to have”; file-fix Phase 7–8 require them recorded as
**passing** before MAS / MSIX upload.

| ID | What | How to clear | Owner | Status |
|---|---|---|---|---|
| TD-R1 | Late tiles (column x = 0) on 1920×1080 and ~12 MPix after CPU dither | Manual GUI; fill [`PHASE7_STABILITY_GATES.md`](./audit/PHASE7_STABILITY_GATES.md) §1 | Owner | **Open** — checklist blank |
| TD-R2 | Z3 zoom-during-CPU-recompute + zoom-out-after-CPU-dither: zero holes | Manual GUI; Phase 7 §2 (Z2/Z4–Z7 optional) | Owner | **Open** |
| TD-R3 | Journal H9 durability on **packaged** Windows (NTFS flush/rename, kill mid-write, recover on relaunch) | Run matrix on MSIX build, not only `cargo test` fail_tests | Owner | **Open** — unit fail_tests green in-repo; packaged unproven |
| TD-R4 | Confirm journal + blob paths inside macOS App Sandbox container and MSIX container | Inspect paths on real packages; app-data `journal/` | Owner | **Open** |
| TD-R5 | Pre-release fuzz: ≥30 min each on `fuzz_open_dyproj`, `fuzz_open_dyuki`, `fuzz_manifest`, `fuzz_png_limits`, `fuzz_migrate`, `fuzz_soft_proof_icc`, palette targets | Local or `workflow_dispatch` nightly; paste duration/executions/result into `FORMAT_DECISIONS.md` | Owner | **Open** — nightly 10 min/target wired; 30 min not recorded |
| TD-R6 | MAS atomic save smoke: Desktop, Documents, iCloud Drive, external disk (sandbox sibling-temp vs fallback) | Packaged MAS build; code has temp-dir fallback in `engine-io::atomic_write` | Owner | **Open** — code ready, package untested |
| TD-R7 | MSIX: file associations + icons; **verify** Explorer thumbnails (ShellEx may be blocked) | Partner Center package; if no ShellEx, icons-only and keep `PREVIEWS.md` note | Owner | **Open** |
| TD-R8 | Clean install / upgrade-from-last-beta / uninstall on both stores | Expect clear message for unsupported beta files, no crash | Owner | **Open** |
| TD-R9 | Store listing + privacy URLs; clear “beta” listing flag; signing identities | [`legal/STORE_ACCOUNT.md`](./legal/STORE_ACCOUNT.md) | Account holder | **Open** |

---

## P1 — Format / security follow-ups (post-2.0.6 OK)

From file-fix “explicitly deferred” and format trail. Do **not** sneak into
the 2.0.6 store binary unless product re-opens scope.

| ID | What | Notes | Status |
|---|---|---|---|
| TD-F1 | Embed original image store in `.dyproj` | Additive feature; must reuse PNG scrub; `include_original_images` still reserved no-op | Deferred |
| TD-F2 | Embed ICC in `.dyproj` | Rejected for this release (size + attack surface); profiles stay `icc/{sha256}.icc` | Deferred |
| TD-F3 | Shader / expression filters in `.dyuki` | Needs new threat model first; data-only rule stands | Deferred |
| TD-F4 | Ship FOGRA51/52 builtins + bump `BUILTIN_PROFILE_REVISION` when bytes change | Ids reserved (`builtin:fogra51/52`); not bundled | Deferred |
| TD-F5 | Soft-proof BPC / FOGRA52 product work | App-owned BPC exists; FOGRA52 not distinct in-tree | Deferred |
| TD-F6 | Streaming import into Raw tiles | Large-import UX; not format-blocking | Deferred |
| TD-F7 | FlexLayout IPC allowlist cleanup | Explicitly deferred this release | Deferred |
| TD-F8 | Linux builds | Out of scope | Deferred |
| TD-F9 | Windows journal durability matrix automation in CI | Today: fail_tests + ignored premerge harness; no NTFS-packaged CI | Open |
| TD-F10 | `dither-zip-safe` vs `engine-project` archive limit duplication | SYNC comments + mirrored numbers; tiny shared crate would be cleaner | Open |
| TD-F11 | Nightly fuzz corpus growth / crash → permanent regression tests | Process: every crash → `crates/engine-project/tests/` | Ongoing |

---

## P2 — Product / pipeline debt (known, non-blocking)

| ID | What | Pointer | Status |
|---|---|---|---|
| TD-P1 | GPU Post-from-Dithered after exact ED (P4) | Measured; deferred — [`post-lever-measurement.md`](./post-lever-measurement.md) | Deferred |
| TD-P2 | Adaptive RAM budget not proven as 4K/8K fix | README honesty note | Open |
| TD-P3 | Killable subprocess for untrusted ICC import | [`soft-proof-cmyk.md`](./soft-proof-cmyk.md) | Open |
| TD-P4 | FlexLayout automated e2e harness | [`FLEXLAYOUT_DOCKING.md`](./FLEXLAYOUT_DOCKING.md) | Open |
| TD-P5 | ED wrap / `pixel_size>1` residual margin follow-up | [`architecture.md`](./architecture.md) | Open |
| TD-P6 | Grapheme-aware string trim if product requires it | Format sanitize trail | Open |
| TD-P7 | Direct-channel self-signed Gatekeeper UX until Developer ID always on | [`SIGNING_ALPHA.md`](./SIGNING_ALPHA.md) | Open |

---

## Cleared in the 2.0.6 format pass (do not reopen without cause)

Kept here so “debt” searches do not resurrect finished work.

- Format contract + goldens 1.0–1.3; `app_version_min` writers removed
- Open migrate / read-only state machine; no sibling `.bak`
- Unified raise-only limits; IHDR before body decode; soft open size warning
- Soft-proof missing-profile UX; no ICC in archive
- Preview caches soft-verify; PNG scrub on Save / Share
- Nightly cargo-fuzz job + seed corpora
- App version `2.0.6`; About shows format `1.x`; sandbox atomic fallback

---

## How to add debt

1. Give an `TD-*` id and a clear “How to clear” / pointer.
2. Prefer linking an existing as-built or checklist over duplicating prose.
3. Release blockers stay in **P0** until the Phase 7 checklist row is signed off.
