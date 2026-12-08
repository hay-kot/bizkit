# AGENTS.md

Guidance for coding agents working on bizkit v2 (branch `main-v2`).

The design lives in `docs/design/2026-12-08-bizkit-v2.md`. Read the sections that cover your change before you start. When the code needs to differ from the design, say so in the commit message.

## Before you finish

Run `mise run check`: formatting, clippy with warnings as errors (with and without the `test-hooks` feature), tests, docs, cargo-deny, cargo-shear, typos and the file-size cap. Everything stays local: commit to `main-v2`, never push.

## Lints

The lint set in `Cargo.toml` is strict on purpose. Fix the code rather than silencing the lint. When a lint is wrong for one spot, silence it there with a reason:

```rust
#[expect(clippy::cast_possible_truncation, reason = "value is checked to fit in u8 above")]
```

Never use `#[allow(...)]`, and never add a crate-level or `Cargo.toml` allow without asking.

## Conventions

- `main.rs` owns process concerns: parsing, logging setup, error reporting and the exit code. Commands never call `std::process::exit`.
- Commands write output to the `out: &mut impl Write` they are given, never with `println!`. Logs go to stderr through `tracing`.
- Library code returns `anyhow::Result` with context on every fallible call. Use `thiserror` when a caller needs to match on variants.
- No `unwrap`, `expect` or `panic!` outside tests.
- Rust files stay under 600 lines before their tests (`scripts/file-size.sh`). Split by concern: `domain/` (no `sqlx` or `axum`), `store/`, `ops/`, `public/`.
- Feature crates depend on `bizkit-core` only, never on each other. They talk through typed core events.
- Dependencies: pin versions that are at least 7 days old. bizkit `main`'s `Cargo.toml` and `Cargo.lock` hold vetted versions; reuse them where they fit.
- Unit tests go in a `#[cfg(test)] mod tests` block in the same file. Use `insta` snapshots for structured output.
