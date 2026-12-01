# Phase 7 — stability gates (owner checklist)

Release gates from `.local-doc/file-fix.md`. Fill results before store upload.
Tracked as **TD-R1…TD-R4** in [`docs/TECHNICAL_DEBT.md`](../TECHNICAL_DEBT.md).
Automated journal unit/fail tests already run in CI; the items below need a GUI
or packaged build.

## 1. Late tiles (x = 0)

| Check | 1920×1080 | ~12 MPix | Pass? | Notes |
|---|---|---|---|---|
| Leftmost column tiles appear after CPU dither | | | | |
| No permanent holes after pan/zoom settle | | | | |

## 2. Zoom during CPU recompute (Z-matrix)

Minimum for ship: **Z3** and zoom-out-after-CPU-dither show **zero holes**.

| Id | Scenario | Pass? | Notes |
|---|---|---|---|
| Z3 | Zoom during CPU recompute (before/after) | | |
| Zoom-out after CPU dither | | | |
| Z2 (optional) | | | |
| Z4–Z7 (optional) | | | |

## 3. Journal H9 durability

Harness pointers (dev build):

```bash
# Fail-injection / invariants (CI already covers a subset)
cargo test -p dither --features channel-direct journal::fail_tests

# Heavier premerge / soak (ignored release tests — run locally)
cargo test -p dither --features channel-direct --release journal_premerge_ \
  -- --ignored --nocapture --test-threads=1
```

| Check | Dev | Packaged MAS | Packaged MSIX | Pass? |
|---|---|---|---|---|
| Journal + blobs under app container only | | | | |
| Flush + rename survives kill mid-write | | | | |
| Recovery on next launch | | | | |
| `DITHER_JOURNAL=0` disables writes | | | | |

Journal paths: app data `…/journal/` (`{uuid}.state` + `{uuid}.blobs/`). Legacy
`.dyproj.journal` remains readable.

## Sign-off

| Role | Date | Initials |
|---|---|---|
| Owner | | |
