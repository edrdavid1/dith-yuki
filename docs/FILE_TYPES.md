# Project and pattern files

User-facing summary of `.dyproj` and `.dyuki`. Technical contract:
[`FORMAT.md`](./FORMAT.md).

## `.dyproj` — Dither Project

Your working document: layers, filters, palettes, soft-proof settings, and Raw
layer pixels. Saved as a ZIP of JSON + PNG. Open only in Dither Yuki.

- Nothing in a project is uploaded. Files stay on the machine that opens them.
- Soft-proof ICC profiles are **not** stored inside the project; they live in
  app data after you import them.
- `composite.png` / `thumbnail.png` inside the archive are preview caches only.

## `.dyuki` — Dither Pattern

A shareable pack of filter / palette settings (data only — no shaders or
scripts). Import onto a layer in a project. Much smaller than a full project.

## Trust

Treat shared `.dyproj` / `.dyuki` like any other untrusted file: open them only
from people and sources you trust. The loader refuses unsafe ZIP tricks and
unknown required features, but it cannot judge social trust.
