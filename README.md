<p align="center">
  <img src="Logo.png" width="170" alt="Contexa logo">
</p>

<h1 align="center">Contexa</h1>

<p align="center">
  <strong>Fast terminal command centre for AI tools</strong><br>
  Configs, projects, skills and token usage — in one place, entirely local.
</p>

<p align="center">
  <a href="https://github.com/XFABISIEK/Contexa/releases/latest"><img alt="Version" src="https://img.shields.io/github/v/release/XFABISIEK/Contexa?style=flat-square"></a>
  <a href="https://github.com/XFABISIEK/Contexa/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/XFABISIEK/Contexa/actions/workflows/ci.yml/badge.svg?style=flat-square"></a>
  <img alt="Rust edition 2021" src="https://img.shields.io/badge/rust-edition%202021-dea584?style=flat-square">
  <img alt="Platform Windows, macOS, Linux" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-0078D6?style=flat-square">
  <a href="LICENSE"><img alt="License MIT" src="https://img.shields.io/badge/license-MIT-green?style=flat-square"></a>
  <a href="https://github.com/XFABISIEK/Contexa/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/XFABISIEK/Contexa/total?style=flat-square"></a>
</p>

Contexa is a Rust TUI that brings everything you manage across AI tools into a single terminal window: **detected configs** (Claude Code, Codex, Gemini/Antigravity, Aider, OpenCode and more), **projects** with rules and context memory, **skills** you can preview, toggle and install from a built-in catalogue, **token usage** by day/week/month and by model/company, and **recent file changes** made by AI tools.

Everything runs locally — no network calls (except the optional update check) and no telemetry. The event loop is fully event-driven (blocking `read()`, zero CPU at idle). The interface ships in **5 languages** (English, Polski, Español, Deutsch, Français) and **13 colour themes**.

**Highlights**

- **Every config in one place** — Claude Code, Codex, Gemini/Antigravity, Aider, OpenCode and more, with an external-editor flow (`e`) and snapshot diffs (`d`/`b`)
- **Projects with memory** — rules & context previews, one-key memory creation (`m`, skeleton with a design-system section), and an interactive file-tree browser (`t`)
- **Skills in seconds** — browse, toggle (`Space`), install from the built-in catalogue (`i`) or create your own (`n`)
- **Token usage from all your tools** — Claude Code, Codex, OpenCode, Gemini CLI, Antigravity (IDE + CLI) and Aider, by day/week/month with a heatmap and per-model breakdown
- **Agent-ready CLI** — the same state as text/JSON for scripts and AI tools (`contexa status --json`)
- **Fast & local** — event-driven TUI, zero CPU at idle, no telemetry, ~2 MB single binary, self-updating

Contents: [Screenshots](#screenshots) · [Installation](#installation) · [Features](#features) · [Controls](#controls) · [CLI mode](#cli-mode-for-ai-agents) · [Auto-update](#auto-update) · [Development](#development) · [License](#license)

## Screenshots

| Dashboard & summary | Token usage: heatmap, periods, models |
|---|---|
| <img src="assets/screenshots/dashboard.png" alt="Dashboard"> | <img src="assets/screenshots/tokens.png" alt="Token usage"> |

| Projects: quick summary & file tree | Interactive file-tree browser (`t`) |
|---|---|
| <img src="assets/screenshots/projects.png" alt="Projects"> | <img src="assets/screenshots/tree.png" alt="File-tree browser"> |

| Config view with line numbers and syntax colours | Skills: status, name, creator |
|---|---|
| <img src="assets/screenshots/config.png" alt="Config"> | <img src="assets/screenshots/skills.png" alt="Skills"> |

| Recent file changes | Welcome screen: language & theme picker |
|---|---|
| <img src="assets/screenshots/recent.png" alt="Recent changes"> | <img src="assets/screenshots/welcome.png" alt="Welcome screen"> |

## Installation

### Ready-made executable (recommended)

Download the asset for your system (or grab it from the [Releases page](https://github.com/XFABISIEK/Contexa/releases/latest)) and run it:

| Platform | Download |
|---|---|
| Windows (x64) | [`contexa-windows-x64.exe`](https://github.com/XFABISIEK/Contexa/releases/latest/download/contexa-windows-x64.exe) |
| macOS (Apple Silicon) | [`contexa-macos-arm64`](https://github.com/XFABISIEK/Contexa/releases/latest/download/contexa-macos-arm64) |
| macOS (Intel) | [`contexa-macos-x64`](https://github.com/XFABISIEK/Contexa/releases/latest/download/contexa-macos-x64) |
| Linux (x64) | [`contexa-linux-x64`](https://github.com/XFABISIEK/Contexa/releases/latest/download/contexa-linux-x64) |
| Linux (ARM64) | [`contexa-linux-arm64`](https://github.com/XFABISIEK/Contexa/releases/latest/download/contexa-linux-arm64) |

Add its folder to `PATH` so `contexa` works in every terminal. The repo also contains `contexa.bat` (builds the release version and launches the app, Windows) and `make-shortcuts.ps1` (Desktop + Start-menu shortcuts). The built-in auto-updater always downloads the asset matching your OS.

### Building from source

Requires Rust (edition 2021):

```powershell
cargo build --release
.\target\release\contexa.exe        # macOS/Linux: ./target/release/contexa
cargo test --release    # 91 unit/integration tests on Windows/macOS, 90 on Linux (+1 ignored screenshot generator)
```

On first launch (no settings file yet) Contexa shows a **welcome screen**: interface language (English, Polski, Español, Deutsch, Français — English preselected) and colour theme (Midnight, Forest, Sunset, Mono, Tokyonight, Catppuccin, Dracula, Gruvbox, Nord, Solarized, Rosé Pine, Kanagawa, Everforest), each with colour swatches. The choice is saved to `<config_dir>/contexa/settings.json` (`%APPDATA%\contexa\settings.json` on Windows) and can be changed anytime in the **Settings** tab.

## Features

### Tool configs (`Configs`)

On startup (and on `r`) Contexa scans the disk. A tool appears only if its config file **exists**:

| Tool | Paths (short form) |
|---|---|
| Claude Code | `~/.claude/settings.json`, `~/.claude.json`, `$CLAUDE_CONFIG_DIR/settings.json` |
| Claude Desktop | `%APPDATA%\Claude\claude_desktop_config.json`, `%LOCALAPPDATA%\Claude-Data\<package>\claude_desktop_config.json` (MSIX install) |
| Gemini CLI | `~/.gemini/settings.json` |
| Antigravity CLI | `~/.gemini/antigravity-cli/settings.json` |
| Antigravity IDE | `%APPDATA%\Antigravity\User\settings.json`, `%APPDATA%\Antigravity\app_storage.json` (desktop app) |
| Codex CLI | `~/.codex/config.toml`, `$CODEX_HOME/config.toml` |
| Aider | `~/.aider.conf.yml`, `~/.aider.conf.yaml` |
| OpenCode | `~/.config/opencode/opencode.json(.jsonc)`, `~/opencode.json(.jsonc)`, `%APPDATA%\opencode\…`, `$XDG_CONFIG_HOME/opencode/…`, `$OPENCODE_CONFIG(_DIR)` |
| Cursor | `~/.cursor/mcp.json` |
| Windsurf | `~/.codeium/windsurf/mcp_config.json` |
| Continue | `~/.continue/config.yaml` |
| Zed | `%APPDATA%\Zed\settings.json` |

Project-local configs in the current directory (`.claude/settings.json`, `.gemini/settings.json`, `.codex/config.toml`, `.aider.conf.yml`, `opencode.json(.jsonc)`) are also detected and marked `(local)`. Selecting an entry shows the full path and contents with line numbers and light syntax colours (JSON is pretty-printed; invalid JSON is flagged). Long lines scroll horizontally like in an editor (`←`/`→`); press **`w`** to toggle wrapped rendering instead.

Press **`e`** to open the file in your external editor (`$VISUAL`/`$EDITOR` — quoted paths and `.cmd`/`.bat` shims supported, Notepad on Windows by default and as fallback when the configured editor cannot be launched) — the TUI suspends while editing and rescans afterwards. Press **`d`** to toggle a coloured **diff against the saved snapshot** (added lines green, removed red, with old/new line numbers); **`b`** saves the current content as the new diff baseline. Snapshots live in `<config_dir>/contexa/snapshots/`.

### Projects (`Projects`)

Detected automatically: the current directory plus `~/Projects`, `~/Desktop`, `~/Documents`, `~/dev`, `~/src` (a directory counts as a project when it contains `Cargo.toml`, `package.json`, `go.mod`, `rules.md`, `.git`, …). For each project Contexa shows:

- a **quick summary** — stack, package name, languages (root + `src/` only), entry points and git branch (cheap, bounded reads, cached until `r`),
- a **coloured file tree** (depth ≤ 3, build artefacts and `.git` skipped; directories highlighted) — press **`t`** to browse it interactively (↑↓ move, `←`/`→` collapse/expand or jump to parent/child, `Enter`/`Space` toggle, `e` edits the selected file),
- previews of **rules** (`rules.md`/`AGENTS.md`/`CLAUDE.md`) and **context memory** (`memory.md`, `.contexa/memory.md`) — the detail header shows memory stats (lines · headings); press **`m`** to create `.contexa/memory.md` when a project has none (skeleton with overview, conventions, a **design-system** section — colours, typography, spacing, components — decisions and TODO) or to open the existing memory file in your editor.

**`a`** adds a directory manually, **`x`** removes the selected project; the on-disk registry (`<config_dir>/contexa/projects.json`) keeps removed scanned projects hidden across rescans. **`e`** opens the project's rules/memory/entry file in your editor.

### Skills (`Skills`)

Scanned from `~/.claude/skills`, `~/.config/opencode/skills` and other standard locations. Skills can be previewed and **toggled with `Space`** (persisted in `skills.json`). Press **`i`** to install bundled templates by category (no network, existing installs are never overwritten):

| Category | Templates |
|---|---|
| `contexa` | `contexa-control` (always pinned first; auto-installed on startup) |
| `ui` | `ui-review`, `a11y-audit` |
| `usage` | `token-saver`, `prompt-precision` |
| `code` | `code-review`, `tests-first`, `refactor-safe` |
| `debug` | `debug-session`, `perf-profiling` |
| `docs` | `readme-writer`, `changelog` |
| `git` | `conventional-commits`, `pr-summary` |

The bundled **`contexa-control`** skill is pinned at the top of the list and auto-installed on first start — it teaches any agent the CLI commands, settings locations and conventions for driving Contexa. Skill rows show only the enabled status, the name and the creator (`author:` from the skill's frontmatter, `—` when unknown); the detail pane shows the same plus the `SKILL.md` preview. Press **`n`** in the Skills pane to create your own skill from scratch: type a name, Contexa slugifies it (`My Helper` → `my-helper`), creates the directory with a `SKILL.md` skeleton (frontmatter + TODO sections) and opens it in your editor right away. The same via CLI: `contexa skill create "My Helper" [--category X] [--description "..."] [--edit]`.

Installed skills land in the primary skills root (`~/.claude/skills` or `~/.config/opencode/skills`) with a `category:` frontmatter entry, and are picked up automatically by the tools.

### Token usage (`Tokens`)

Usage is aggregated from local tool logs and presented by **day** (last 30 days with data), **ISO week** (last 12 weeks) and **month** (last 12 months) — switch with `d`/`w`/`m` or `←`/`→`:

- a **GitHub-style contribution heatmap** (last 26 weeks × weekdays, colour intensity ∝ usage),
- a table of input/output/cache-read/cache-write/total with proportional bars,
- a **per-model / per-company breakdown** for the selected period (provider + model id resolved to a vendor: Anthropic, OpenAI, Google, xAI, Z.AI, Meta, Mistral, DeepSeek, …).

Sources: Claude Code `~/.claude/projects/**/*.jsonl` (message usage, deduplicated by message id), Codex `~/.codex/sessions/**/*.jsonl` (+ `archived_sessions`) (`token_count` deltas), OpenCode `~/.local/share/opencode/opencode.db` (SQLite via the system SQLite library — `winsqlite3.dll` / `libsqlite3`, with per-session and legacy-storage fallbacks), Gemini CLI `~/.gemini/tmp/**/chats/*.jsonl`, Antigravity IDE `~/.gemini/antigravity/brain/*/…/transcript.jsonl` and Antigravity CLI `~/.gemini/antigravity-cli/brain/*/…/transcript.jsonl` (per-step model + input/output/cache tokens, deduplicated by step; the chunk/full copies next to the transcript are ignored). Aider usage is estimated from `.aider.chat.history.md` files in projects (`Tokens: X sent, Y received` lines, attributed to the file's last-modified day). Loading is lazy (first visit to the tab); the Dashboard then shows a 30-day summary with the busiest day and top models. Dates are UTC.

### Recent changes (`Recent`)

Files modified in the last 30 days across all detected projects (bounded walk, artefacts skipped) plus config files — newest first, with relative timestamps (“just now”, “5 min ago”, “2 days ago”). The detail pane shows a file preview and a **coloured `git diff`** for git repositories (untracked files shown as pure additions); **`e`** opens the file in your editor.

### Settings (`Settings`)

Interface language, colour theme, reopening the welcome screen, **custom UI texts** (per-language override file `<config_dir>/contexa/texts/<lang>.json` editable via this row — e.g. `menu_dashboard`, `welcome_title`, `footer_quit`; missing keys fall back to built-ins, changes apply immediately) and the **auto-update** toggle. Everything persists in `<config_dir>/contexa/settings.json` (`%APPDATA%\contexa\settings.json` on Windows).

## Controls

| Key | Action |
|---|---|
| `↑`/`↓` or `j`/`k` | navigate (menu sections, list items, or scroll — depending on focus; at the end of a list the arrows scroll the detail pane, clamped to the content) |
| `←`/`→` or `h`/`l`, `Tab` | move focus menu ↔ content (in Settings/Tokens/Config panes `←`/`→` instead cycle the value / period / horizontal scroll; holding keys repeats) |
| `1`–`6` | jump to section: Dashboard, Projects, Skills, Tokens, Settings, Recent |
| `PgUp`/`PgDn`, `Home`/`End`, `g`/`G` | page / first-last navigation in menus and lists, scrolling in text panes |
| `Enter` | enter the pane from the menu; activate the focused row (setting value, project tree, skill toggle) |
| `Space` | toggle skill on/off |
| `e` | edit selected file (config / project rules / skill / recent file) in `$VISUAL`/`$EDITOR` — quoted paths and `.cmd` shims supported, platform editor fallback when the configured one is missing; a notice explains when there is nothing editable here |
| `o` | open the selected file/folder with the OS default app (tree entry, project folder, config, skill folder, recent file); also `contexa open <path>` in CLI mode |
| `c` | copy the selected path to the clipboard (config, tree entry, project/skill folder, recent file) |
| `T` | in Projects: open a terminal in the project folder (or the highlighted tree entry's folder) |
| `m` | in Projects: create `.contexa/memory.md` (skeleton incl. design-system section) or open the existing memory file; in Tokens: month period |
| in text prompts | `←`/`→`/`Home`/`End`/`Del` edit at the caret, `Ctrl+U` clears, `Ctrl+W` deletes a word, `Ctrl+C`/`Esc` cancels |
| `d` / `b` | in the config pane: toggle snapshot diff / save snapshot as baseline |
| `a` / `x` | add / remove project |
| `i` | install a skill from the catalogue by category |
| `t` | interactive file-tree browser in Projects (↑↓ move, `←`/`→` collapse/expand or jump to parent/child, Enter/Space toggle, `e` edit file, `Esc`/`t` exit) |
| `d`/`w`/`m`, `←`/`→` | token period day/week/month |
| `u` | install the available update |
| `?` | help overlay (AI-connection tutorial) |
| `r` / `Ctrl+R` | refresh scanning |
| `q`, `Ctrl+Q`, `Ctrl+C` | quit (terminal always restored); `Esc` goes back/closes overlays (and quits from the menu) |

## CLI mode (for AI agents)

With arguments, Contexa skips the TUI, prints text or JSON and exits — so agents (Claude Code, OpenCode, Codex, …) can read and modify Contexa state straight from a terminal:

```powershell
contexa status --json                 # configs + projects + skills + token totals
contexa tokens --period month --json  # buckets, per-tool and per-model totals
contexa configs --json                # detected configs (paths, origin, brand)
contexa projects --json               # projects with rules/memory/markers
contexa skills [--json]               # skills with state and categories
contexa skills catalog --json         # bundled templates by category
contexa skill install ui/ui-review    # install a bundled skill
contexa skill toggle ui-review --off  # enable/disable a skill by name
contexa project add C:\dev\my-app     # register a project directory
contexa project remove my-app         # remove by name or path
contexa recent --json                 # recent file changes (projects + configs)
contexa texts --json                  # custom-texts file path + active overrides
contexa edit-config opencode --json   # print the config path (without --json: opens editor)
contexa open <path>                   # launch file/folder with the OS default app
contexa update --check --json         # report the latest version without installing
contexa update                        # download and install the latest version
```

Exit codes: `0` success, `1` runtime error, `2` usage error. `contexa --help` prints the same list. The CLI is intentionally English-only as a machine interface.

<details>
<summary><strong>Example:</strong> <code>contexa tokens --period month --json</code> output (abridged)</summary>

```json
{
  "period": "month",
  "buckets": [
    { "bucket": "2026-11", "input": 10900000, "output": 2900000,
      "cache_read": 243600000, "cache_write": 0, "total": 257400000 }
  ],
  "tools": { "OpenCode": { "input": 28667672 /* … */ } },
  "models": [
    { "model": "glm-5.3-flash-free", "company": "Z.AI", "tool": "OpenCode", "total": 67806344 }
  ]
}
```

</details>

## Auto-update

At TUI start (unless disabled in Settings) Contexa checks GitHub Releases in the background. When a newer version exists, the footer shows a notice and the Dashboard gains an `UPDATE AVAILABLE` line — press **`u`** to install: the asset for your platform (`contexa-windows-x64.exe`, `contexa-linux-x64`, `contexa-macos-arm64`, …) is downloaded, verified against its SHA-256 digest, swapped in place of the running executable, and the new version is launched (the previous binary is removed on the next start). A file with a bad checksum never replaces a working install. HTTPS is handled by the system `curl` (built into Windows 10/11 and standard on macOS/Linux), so the app needs no TLS library to build. Manually: `contexa update` / `contexa update --check`.

## Connecting Contexa to your AI — tutorial

1. **Agents drive Contexa via the CLI.** Add the folder containing `contexa.exe` to `PATH` (see Installation), then let your agent run e.g. `contexa status --json` for full state, `contexa tokens --period week --json` for usage by model/company, or mutate state with `contexa skill toggle …`, `contexa project add …`, `contexa edit-config …`.
2. **You edit tool configs inside Contexa.** Select a config and press `e`; after saving, restart the tool so it picks up the new config. Press `d` to see exactly what changed versus the snapshot baseline.
3. **Skills for agents.** Install catalogue templates with `i` (or `contexa skill install ui/ui-review`); they land in `~/.claude/skills` / `~/.config/opencode/skills` and are discovered by the tools automatically. Toggle them with `Space` or the CLI.
4. **Projects, rules and memory.** Contexa previews the same `rules.md`/`AGENTS.md` and memory files your agent reads in the project — add/remove projects with `a`/`x` to keep the list exactly as you work.
5. **Security notes.** Everything is local: no network calls besides the optional update check, no telemetry, token logs are only read (the OpenCode database is opened read-only).

Troubleshooting: a missing config usually means its file does not exist yet in any scanned location (create it or press `r`); empty token usage appears after you actually run the respective tool locally; if `contexa` is not recognised, fix `PATH` and open a new terminal.

## Development

```powershell
cargo test --release                              # unit + integration tests
cargo build --release                             # binary: target\release\contexa.exe
cargo clippy --release --all-targets              # lint
cargo test --release screenshot_export -- --ignored   # dump UI screens to target/screenshots/*.json
python scripts/render_screenshots.py              # render PNGs into assets/screenshots/ (needs Pillow)
```

| File | Responsibility |
|---|---|
| `src/main.rs` | startup, event loop, key handling, CLI mode, external editor, self-update install flow |
| `src/app.rs` | application state, menu/navigation, languages & themes, settings, generated pane contents, diffs |
| `src/ui.rs` | TUI rendering (sidebar, panes, token heatmap, welcome screen, help overlay) |
| `src/scanner.rs` | disk scanning: configs, projects, skills & catalogue, token logs, recent files, snapshots |
| `src/updater.rs` | GitHub Releases check/download/verify (curl + built-in SHA-256) |
| `assets/contexa.ico` | application icon (generated from `Logo.png`), embedded into the exe by `build.rs` |
| `scripts/render_screenshots.py` | renders TestBackend screen dumps to PNG screenshots (needs `Pillow`) |
| `CHANGELOG.md` | release history |

Releases are automated: pushing a `v*` tag runs the **Release** workflow (`.github/workflows/release.yml`), which tests and builds all platform assets (Windows/Linux/macOS, x64 and ARM64) and publishes them to the GitHub Release — the auto-updater downloads the asset matching your OS. The **CI** workflow (`.github/workflows/ci.yml`) tests and builds on Windows, macOS and Linux on every push to `main` and on pull requests. (The repo uses SHA-256 git objects, so workflows clone with plain `git clone` instead of `actions/checkout`, which cannot initialise a SHA-256 repository.)

## License

MIT — see [LICENSE](LICENSE).

Community: [Contributing](CONTRIBUTING.md) · [Code of Conduct](CODE_OF_CONDUCT.md) · [Security policy](SECURITY.md) · [Accessibility](ACCESSIBILITY.md) · [Changelog](CHANGELOG.md)
