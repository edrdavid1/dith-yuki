# Documentation (developers)

As-built notes for Dither Yuki. Product overview and install: [root README](../README.md).

**Canon (read these first):** [`architecture.md`](./architecture.md) · [`tile-pipeline.md`](./tile-pipeline.md) · [`FLEXLAYOUT_DOCKING.md`](./FLEXLAYOUT_DOCKING.md) · [`gpu-as-built.md`](./gpu-as-built.md) · [`crash-recovery.md`](./crash-recovery.md)

Working agent specs stay local only (not in this repo on GitHub).

## Dev

| Doc | Contents |
|---|---|
| [dev-setup.md](./dev-setup.md) | Setup, tests, conventions |
| [DESIGN_SYSTEM.md](./DESIGN_SYSTEM.md) | iced 0.14 UI handoff: windows, bevels, buttons, inputs (copy into Rust app) |
| [CONTROLS_DROPDOWN_SLIDER.md](./CONTROLS_DROPDOWN_SLIDER.md) | Dropdown + pointer to horizontal slider |
| [CONTROLS_HORIZONTAL_SLIDER.md](./CONTROLS_HORIZONTAL_SLIDER.md) | Horizontal slider: padding, carriage fit, value box |
| [CONTROLS_SCROLLBAR.md](./CONTROLS_SCROLLBAR.md) | Custom scrollbar: 13px track, beveled thumb, gutters |
| [CONTROLS_VERTICAL_SPIN.md](./CONTROLS_VERTICAL_SPIN.md) | Vertical spin number (up / value / down) look + behavior |
| [WINDOW_LAYERS.md](./WINDOW_LAYERS.md) | Layers panel: exact sizes, padding, header→footer |
| [WINDOW_EFFECTS.md](./WINDOW_EFFECTS.md) | Effect panel: chooser cards + settings layout |
| [WINDOW_TITLEBAR.md](./WINDOW_TITLEBAR.md) | Internal panel headers (20px ridges, docked/floating/dialog) |
| [RELEASE.md](./RELEASE.md) | Tags, updater secrets, notarization, alpha |
| [TECHNICAL_DEBT.md](./TECHNICAL_DEBT.md) | Open debt: store blockers, format deferrals, pipeline |
| [HOW_TO_ADD_ALGORITHM.md](./HOW_TO_ADD_ALGORITHM.md) | Built-in `FilterAlgorithm` checklist |
| [SIGNING_ALPHA.md](./SIGNING_ALPHA.md) | Alpha signing / Gatekeeper notes |

## As-built

| Doc | Contents |
|---|---|
| [architecture.md](./architecture.md) | Stack, crates, IPC, preview, cost model |
| [product-snapshot.md](./product-snapshot.md) | What’s real vs still beta (2.0.x) |
| [multi-doc-tabs.md](./multi-doc-tabs.md) | Tabs, sessions, shared cache, save/export |
| [crash-recovery.md](./crash-recovery.md) | Atomic save, journals, clean-exit, soft discard, roster |
| [tile-pipeline.md](./tile-pipeline.md) | 256×256 tiles, coords, ED, GPU routing |
| [gpu-as-built.md](./gpu-as-built.md) | Path B resident GPU, auto-dispatch |
| [ascii-as-built.md](./ascii-as-built.md) | ASCII effect (CPU path, export, preview toggle) |
| [haptics-as-built.md](./haptics-as-built.md) | macOS slider Taptic feedback |
| [FLEXLAYOUT_DOCKING.md](./FLEXLAYOUT_DOCKING.md) | Layers / Effect / Color Lab / Preview docking |
| [palette-dither.md](./palette-dither.md) | Bound palette vs dither filter |
| [color-lab.md](./color-lab.md) | Palettes, Oklab, Color Lab UI |
| [soft-proof-cmyk.md](./soft-proof-cmyk.md) | Soft proof: ICC CMYK preview, BPC, encode path |
| [print-export-cmyk.md](./print-export-cmyk.md) | CMYK TIFF print export (lcms2, pure-K, gamut report) |
| [gamedev-toolkit.md](./gamedev-toolkit.md) | Pattern Manager, ED wrap-padding, hex/jasc fuzz |
| [help/general/](./help/general/) | End-user General workspace guide |
| [help/gamedev/](./help/gamedev/) | End-user Gamedev guide (Tile · Sprites · Output) |
| [adr/ed-wrap-padding.md](./adr/ed-wrap-padding.md) | ADR: approximate ED wrap-padding |
| [adr/gamedev-pipeline-tile-f1.md](./adr/gamedev-pipeline-tile-f1.md) | ADR: Gamedev Pipeline Tile F1 (route, memory gate, seam metric) |
| [adr/gpu-dither-families.md](./adr/gpu-dither-families.md) | ADR: approximate `blocked_fs` / `blue_noise` |
| [adr/explicit-doc-id-mutations.md](./adr/explicit-doc-id-mutations.md) | ADR: mutating IPC takes explicit `doc_id` |

## Formats, previews, security

| Doc | Contents |
|---|---|
| [FORMAT.md](./FORMAT.md) | `.dyproj` / `.dyuki` on-disk contract |
| [FORMAT_DECISIONS.md](./FORMAT_DECISIONS.md) | Format ADR trail |
| [FORMAT_PR_CHECKLIST.md](./FORMAT_PR_CHECKLIST.md) | PR checklist for format changes |
| [schema/](./schema/) | JSON Schema for manifest / document / filters / palettes |
| [PREVIEWS.md](./PREVIEWS.md) | Quick Look / Explorer thumbnail architecture |
| [ALPHA_PREVIEWS_MACOS.md](./ALPHA_PREVIEWS_MACOS.md) | macOS preview QA |
| [ALPHA_PREVIEWS_WINDOWS.md](./ALPHA_PREVIEWS_WINDOWS.md) | Windows shell preview QA |
| [SECURITY.md](./SECURITY.md) | Zip / PNG / preview threat model |

## Performance notes

| Doc | Contents |
|---|---|
| [PERF_DECISIONS.md](./PERF_DECISIONS.md) | Perf ADRs |
| [PERF_RESIZE_BASELINE.md](./PERF_RESIZE_BASELINE.md) | Windows live-resize procedure. Not run |
| [post-barrier-roadmap.md](./post-barrier-roadmap.md) | Shipped Dithered-cache / Post barrier contract |
| [post-processing-levers.md](./post-processing-levers.md) | Shipped Post scrub levers; P4 GPU deferred |
| [post-lever-measurement.md](./post-lever-measurement.md) | Measurement that deferred P4 |

## Legal

| Doc | Contents |
|---|---|
| [legal/USER_AGREEMENT.txt](./legal/USER_AGREEMENT.txt) | End-user agreement |
| [legal/STORE_ACCOUNT.md](./legal/STORE_ACCOUNT.md) | Account data for a Mac App Store upload |
| [legal/INSTALLER_ACCEPTANCE.txt](./legal/INSTALLER_ACCEPTANCE.txt) | Installer acceptance text |
| [legal/flexlayout-license-snapshot.md](./legal/flexlayout-license-snapshot.md) | MIT snapshot for flexlayout-react 0.7.15 |
