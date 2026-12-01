# Fuzz targets for Dither archive loaders (SPEC §14.9)

Not a workspace member (cargo-fuzz profile conflicts). Run from repo root:

```bash
# once
rustup toolchain install nightly
cargo install cargo-fuzz

# seed corpora are committed under fuzz/corpus/<target>/
# 30 minutes per target (pre-release DoD); nightly CI uses 10 minutes
cargo +nightly fuzz run fuzz_open_dyproj -- -max_total_time=1800
cargo +nightly fuzz run fuzz_open_dyuki -- -max_total_time=1800
cargo +nightly fuzz run fuzz_manifest -- -max_total_time=1800
cargo +nightly fuzz run fuzz_png_limits -- -max_total_time=1800
cargo +nightly fuzz run fuzz_migrate -- -max_total_time=1800
cargo +nightly fuzz run fuzz_soft_proof_icc -- -max_total_time=1800
cargo +nightly fuzz run fuzz_palette_hex -- -max_total_time=1800
cargo +nightly fuzz run fuzz_palette_pal -- -max_total_time=1800
cargo +nightly fuzz run fuzz_journal_state -- -max_total_time=1800
cargo +nightly fuzz run fuzz_ed_wrap_padding -- -max_total_time=1800
```

Nightly workflow: `.github/workflows/nightly.yml` job `fuzz` (matrix per
target, corpus cache, crash artifact upload).

Any crash → copy the minimized artifact into `crates/engine-project/tests/` as a
regression case that expects a typed error (never panic). Record long runs in
`docs/FORMAT_DECISIONS.md`.

CI substitute without nightly: `cargo test -p engine-project --test fuzz_mutation`.
