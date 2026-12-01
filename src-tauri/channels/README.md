# Channel configs

Strict JSON only — `tauri-apps/tauri-action` parses these files with a JSON
parser that rejects comments.

**Why updater ACL is inlined in `direct.conf.json`:** do not move it to
`capabilities/updater.json`. Every file under `capabilities/` is validated at
build time against installed plugins; store channels omit `tauri-plugin-updater`,
so a sibling capability with `updater:default` fails `cargo check` / `tauri build`
for mas and msstore even when that capability is not selected. Inlining keeps
the permission direct-only.
