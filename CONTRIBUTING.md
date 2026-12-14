# Contributing to Contexa

Thanks for your interest in improving Contexa. This document describes how to
set up a development environment and what we expect in pull requests.

## Ground rules

- By participating you agree to abide by our [Code of Conduct](CODE_OF_CONDUCT.md).
- Contexa is intentionally dependency-light: the runtime crates are only
  `ratatui`, `crossterm`, `dirs`, `serde` and `serde_json`. Please do not add
  new dependencies without discussing the change in an issue first.
- Everything except the optional GitHub Releases update check stays local:
  no telemetry, no network calls in normal operation, token logs are only read.
- UI strings are localized in 5 languages (EN/PL/ES/DE/FR). New user-facing
  strings must be added to all five `Strings` tables in `src/app.rs`; CLI
  output stays English on purpose (machine interface).
- No icon/glyph rendering in the UI — plain text and colour only (see the
  history in `CHANGELOG.md` for why).

## Development setup

Requires a stable Rust toolchain (edition 2021). Windows, macOS and Linux are
all supported.

```powershell
cargo build --release   # Windows (on macOS/Linux: ./target/release/contexa)
cargo test --release
cargo clippy --release --all-targets
```

Notes:

- The test suite must pass and clippy must be clean (`--all-targets`).
  Tests should be hermetic: they must also pass on a clean machine with no
  existing `settings.json` (the TUI starts on the welcome screen there).
- Modules: `src/main.rs` (event loop, key handling, CLI, editor), `src/app.rs`
  (state, navigation, languages/themes, pane contents), `src/ui.rs`
  (rendering), `src/scanner.rs` (disk scanning, token-log parsers),
  `src/updater.rs` (release check/download/verify).
- Only `KeyEventKind::Press` **and** `Repeat` are handled for keys; `Release`
  is ignored (Windows terminals emit it per press and handling it would
  double-step navigation).
- If you change anything visible, regenerate the screenshots:
  `cargo test --release screenshot_export -- --ignored`, then
  `python scripts/render_screenshots.py` (needs Pillow), and update the
  README controls/features if behaviour changed.

## Pull requests

1. Fork the repository and branch from `main`.
2. Keep changes focused: one issue or one logical change per pull request.
3. Add or update tests for behaviour changes (in the module's `#[cfg(test)]`
   tests in `src/app.rs`, `src/scanner.rs`, `src/ui.rs` or `src/main.rs`).
4. Run `cargo test --release` and `cargo clippy --release --all-targets`.
5. Update `README.md` and `CHANGELOG.md` (under `[Unreleased]`) when behaviour
   changes.
6. Describe what changed and why, and how you tested it. Screenshots help for
   UI changes.

## Releases

Maintainers bump the version in `Cargo.toml`, move the `[Unreleased]` changelog
section to the new version, then tag `vX.Y.Z`. The Release workflow builds
Windows/macOS/Linux assets (x64 and ARM64) and publishes the GitHub Release.

## Reporting bugs and vulnerabilities

- Bugs: use the issue templates (`.github/ISSUE_TEMPLATE/`).
- Vulnerabilities: see [SECURITY.md](SECURITY.md) — please do not open a
  public issue for security problems.
