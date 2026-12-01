# Release prep — final agent report

Source instruction: `.local-doc/file-fix.md`. Date: 2026-11-26.
App version prepared: **3.0.0** (was 2.0.6 at Phase 8 close). Format major: **1** (minors 1.0–1.3).

## Done in-repo (Phases 0–6 + packaging prep)

| Phase | Status | Evidence |
|---|---|---|
| 0 Verify | Done earlier | `docs/audit/RELEASE_PREP_FINDINGS.md` |
| 1 Format contract | Done | `FORMAT.md`, goldens v1.0–1.3, `features_required` |
| 2 Open/save state machine | Done | migrate / read-only / UI dialog |
| 3 Limits | Done | `serialize/limits.rs`, `phase3_limits.rs` |
| 4 Soft-proof | Done | builtin revision, missing UX, no ICC in archive |
| 5 Preview caches | Done | soft verify, scrub tests |
| 6 Fuzz CI | Done | nightly matrix + seed corpora |
| 8 Packaging prep | Done (code/docs) | version now 3.0.0, UTI already in `tauri.conf.json`, QL appex in macos conf, sandbox atomic fallback, About format line, FILE_TYPES + site pages, changelog, README soft-proof |

## Deferred / owner-only (must pass before store submit)

Canonical filled list with IDs: **[`docs/TECHNICAL_DEBT.md`](../TECHNICAL_DEBT.md)** (P0: TD-R1…TD-R9).
Checklist for GUI/journal rows: [`PHASE7_STABILITY_GATES.md`](./PHASE7_STABILITY_GATES.md).

## Explicitly out of release (per instruction)

Originals-in-project, embed ICC, shader/expression filters, FOGRA52 shipping, streaming Raw import, FlexLayout IPC cleanup, Linux.

## Privacy confirmation (code)

Store channels have no project-upload client. Direct channel may send a **user-initiated** bug report (text + version + OS) via Web3Forms — not images or `.dyproj` bytes. Stated in `site/privacy.html` and `docs/FILE_TYPES.md`.

## Suggested next owner actions

1. Fill `PHASE7_STABILITY_GATES.md`.
2. `npm run build:mas` / `build:msstore` with store secrets; run save/open on Desktop + Documents + external volume.
3. Dispatch nightly fuzz or run 30‑min format targets; paste results into `FORMAT_DECISIONS`.
4. Submit 3.0.0 packages; confirm beta listing flag is cleared in Connect.
