# Accessibility Statement

Contexa is a keyboard-driven terminal UI. We aim for every feature to be
reachable and understandable without a mouse, and we are transparent about
the limitations of the current interface.

## Supported environments

- Windows, macOS and Linux terminals (Windows Terminal, Terminal.app,
  common Linux terminals, and other modern terminal emulators).
- Keyboard-only operation: all navigation and actions have keyboard
  equivalents (arrows/`hjkl`, `Tab`, `PgUp`/`PgDn`, `Home`/`End`, letters;
  see the Controls table in the [README](README.md)). Mouse input is not
  required.
- Terminals at least ~60 columns wide are usable; pane layouts adapt, and
  very narrow or very short terminals degrade to fewer columns/heights.

## What we do

- **Not colour alone:** focus is shown by border colour *and* a `>` marker,
  selection by highlight *and* marker, skill state by the words
  enabled/disabled next to a ●/○ symbol, and diffs by `+`/`-` signs and
  line numbers — never by colour only.
- **10 colour themes** in Settings (including high-contrast-friendly Mono),
  switchable at any time with arrow keys.
- **Configurable texts:** every UI string can be overridden per language
  via `texts/<lang>.json` (Settings → Custom texts), so labels can be
  shortened or reworded locally.
- **Consistent keyboard model:** `Esc` always goes back/closes, `?` opens
  help, focus (menu vs. content) is always shown in the status bar, and
  notices appear in that same bar for errors (e.g. editor failures).

## Known limitations

- **Screen readers:** Contexa renders a full-screen TUI with ratatui.
  Most screen readers expose terminal cell text unreliably for TUIs, so
  screen-reader support is currently limited. The CLI mode
  (`contexa status|tokens|configs|... --json`) exposes the same data as
  plain text/JSON and is the recommended accessible alternative.
- **Motion:** the welcome screen has a spinner animation and the Tokens
  pane animates its numbers for ~700 ms when opened. There is currently
  no reduced-motion toggle; animations stop on their own and do not block
  input.
- **Text scaling** is controlled by your terminal emulator's font/size
  settings; Contexa itself has no font-size setting.

## Reporting barriers

If you hit an accessibility barrier, please open an issue using the bug
report template, describe the barrier (including your terminal, OS and
Contexa version), and tag it as an accessibility problem. We will treat
confirmed barriers as bugs.
