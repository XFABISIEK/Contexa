# Changelog

All notable changes to Contexa are documented here.
Versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

### Changed
- Minimalist look: the Dashboard summary boxes are gone (the body text
  already carries the numbers), sidebar configs are one-line entries
  (brand-coloured monogram, tool name, dimmed file name truncated to the
  pane), and the footer hint bar is shorter (the rest stays in `?`).
- Token usage loads on a background thread instead of blocking the first
  Dashboard/Tokens draw (the event loop ticks while it runs and installs
  the report when ready); CLI commands load it synchronously.

### Added
- Three new themes: Rosé Pine, Kanagawa and Everforest (13 total).

### Performance
- File-tree `has_children` is computed from a parent-path set (built
  once) instead of an O(n²) scan on every redraw/keypress.

## [0.2.3] - 2026-12-15

### Fixed
- Tokens pane could not scroll at all (its scroll clamp was computed
  from the empty body text, always 0) — arrows, PgUp/PgDn and Home/End
  now scroll it, clamped to the generated line count.
- Tokens pane layout: long model names truncated with an ellipsis
  instead of pushing numbers/bars out of alignment; bars use a gapped
  segment glyph (adjacent rows no longer merge into a solid slab in
  real terminals) and scale to the pane width; sidebar config file
  names truncate inside the border instead of clipping through it.

### Added
- GitHub community standards: CODE_OF_CONDUCT, CONTRIBUTING, LICENSE,
  SECURITY, ACCESSIBILITY, issue/PR templates (health 100%).

## [0.2.2] - 2026-12-14

### Added
- macOS and Linux builds: CI runs on Windows/macOS/Linux; the Release
  workflow builds `contexa-linux-x64`, `contexa-linux-arm64`,
  `contexa-macos-x64` and `contexa-macos-arm64` next to the Windows asset.
  The self-updater picks the asset for the current OS/arch, and the
  OpenCode token reader loads the system SQLite library on Unix
  (`libsqlite3`) as well as Windows.
- Token usage from Antigravity IDE and CLI (`~/.gemini/antigravity{,-cli}/brain/*/…/transcript.jsonl`,
  per-step tokens, chunk/full transcript copies ignored) alongside
  Claude Code, Codex, OpenCode, Gemini CLI and Aider.
- Config detection for Claude Desktop's MSIX data dir
  (`Claude-Data\<package>\claude_desktop_config.json`) and the Antigravity
  desktop app (`app_storage.json`).
- `o` opens the selected file/folder with the OS default app in the TUI
  (tree entry, project/skill folder, config, recent file), plus
  `contexa open <path>` in CLI mode.
- Project memory: `m` in Projects creates `.contexa/memory.md` from a
  skeleton (incl. a design-system section) or opens the existing memory
  file; the detail header shows memory stats (lines · headings).
- File-tree browser draws a root dot (`● project/`) and branch lines
  ending in dots (`├─● name`).
- `c` copies the selected path (config, tree entry, project/skill folder,
  recent file) to the clipboard; a footer notice confirms the copy.
- `T` in Projects opens a terminal in the project folder (Windows
  Terminal/PowerShell, Terminal.app, or common Linux terminals).

### Changed
- UI polish: simpler sidebar config tiles (no bar glyphs, aligned file
  names), settings current-row marker visible without focus, welcome
  option lists vertically centred, accent-coloured dashboard card values,
  dimmer list selection in unfocused panes, help-overlay scroll clamped
  to wrapped lines, singular/plural in the token Sources line,
  per-tool suffixes for duplicate model rows in Tokens, version in the
  sidebar title and footer, and the config pane title shows the scroll
  mode (`[←→]` vs `[wrap]`).
- The bundled `contexa-control` skill is now a compact v2 text
  (2.4 KB → 1.4 KB, fewer tokens every time an agent loads it); untouched
  v1 installs are upgraded automatically on startup.

## [0.2.1] - 2026-12-13

### Fixed — navigation
- Focus-aware arrow keys everywhere: `←`/`→` (`h`/`l`) move between the
  menu and the content pane, and cycle setting values, the token period,
  config horizontal scrolling and tree actions inside panes.
- List arrows scroll the detail pane at the list boundary instead of
  dead-ending; all scroll offsets clamp to the content length.
- `PgUp`/`PgDn`, `Home`/`End` and `g`/`G` work in the menu, in lists and
  in text panes (page movement previously stepped by one).
- Holding an arrow key now repeats on Windows (`Repeat` events handled,
  `Release` still ignored to avoid double-stepping).
- `Enter` first enters the pane from the menu, then activates the row.
- Interactive file-tree browser (`t` in Projects): `←`/`→` collapse/expand
  and jump between parent/child, `Home`/`End` jump to the first/last
  entry, and the browser actually populates on open (it previously drew
  empty until an unrelated refresh).

### Fixed — editing
- External editor: quote-aware command parsing (`"C:\Program Files\…\code.exe" --wait`),
  `PATH`/`PATHEXT` resolution including `.cmd`/`.bat` shims via `cmd /C`,
  and a platform-editor fallback (Notepad/`vi`) when the configured
  editor cannot be launched. Missing files and non-zero editor exits are
  reported instead of silently ignored.
- Pressing `e` where nothing is editable now shows a notice.
- Text prompts gained a real caret: `←`/`→`/`Home`/`End`/`Del`,
  `Ctrl+U` clear, `Ctrl+W` delete word, `Ctrl+A`/`Ctrl+E`, and `Ctrl+C`
  cancels the prompt instead of quitting.

### Removed
- Provider pixel/glyph icons from Tokens, the sidebar and config tiles
  (plain text rows, `[Op]`-style text monograms remain), including the
  provider-icon setting and the obsolete custom-font/icon assets.
  In the same pass: Aider chat-history token reading was added,
  Claude/Codex/OpenCode/Gemini token parsers were hardened, and the
  config pane gained editor-style horizontal scrolling with line numbers.

### Changed
- Skills list shows only status, name and creator (`author:` frontmatter);
  the bundled `contexa-control` skill is pinned first.
- Project file tree is browsable interactively (`t`).

### Tests
- Coverage grew from 49 to 73 tests: navigation/focus, paging, tree
  browser, text-input editing, editor launching, `handle_key` mapping,
  CLI parsing and rendering.

## [0.2.0] - 2026-12-13

- Bundled `contexa-control` skill (auto-installed, pinned first) teaching
  agents the Contexa CLI.
- Animated token count-up, editor-style config horizontal scrolling with
  line numbers and snapshot diff (`d`/`b`).
- Provider icon experiments (superseded in 0.2.1).

## [0.1.0] - 2026-12-13

- First release: TUI command centre for AI tools — detected configs with
  external-editor support and snapshot diffs, projects with quick summary
  and file tree, skills catalogue with install/toggle, token usage by
  day/week/month with heatmap and per-model breakdown (Claude Code, Codex,
  OpenCode SQLite, Gemini CLI), recent changes with git diffs, 5 languages,
  10 themes, welcome screen, help overlay, CLI/JSON mode for agents and
  the GitHub-Releases self-updater.
