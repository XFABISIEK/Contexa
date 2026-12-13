<p align="center">
  <img src="Logo.png" width="170" alt="Contexa logo">
</p>

<h1 align="center">Contexa</h1>

<p align="center">
  <strong>Szybkie, terminalowe centrum dowodzenia narzędziami AI</strong><br>
  Fast terminal command centre for AI tools — configs, projects, skills and token usage.
</p>

<p align="center">
  <a href="https://github.com/XFABISIEK/Contexa/releases/latest"><img alt="Version" src="https://img.shields.io/github/v/release/XFABISIEK/Contexa?style=flat-square"></a>
  <a href="https://github.com/XFABISIEK/Contexa/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/XFABISIEK/Contexa/actions/workflows/ci.yml/badge.svg?style=flat-square"></a>
  <img alt="Rust edition 2021" src="https://img.shields.io/badge/rust-edition%202021-dea584?style=flat-square">
  <img alt="Platform Windows" src="https://img.shields.io/badge/platform-Windows-0078D6?style=flat-square">
  <img alt="License MIT" src="https://img.shields.io/badge/license-MIT-green?style=flat-square">
</p>

Contexa to jednoosobowa aplikacja terminalowa (TUI) w Rust, która w jednym miejscu zbiera to, czym zarządzasz w narzędziach AI: **wykryte configi** (Claude Code, Codex, Gemini/Antigravity, Aider, OpenCode), **projekty** z zasadami i pamięcią, **skille** (włączane/wyłączane i instalowane z wbudowanego katalogu), **zużycie tokenów** w podziale na dzień/tydzień/miesiąc i per model oraz firmę, a także **ostatnie zmiany plików** dokonane przez AI.

Wszystko działa lokalnie — bez sieci i bez telemetrii. Pętla zdarzeń jest w pełni event-driven (blokujące `read()`, zerowe zużycie CPU w bezczynności), a interfejs dostępny jest w **5 językach** (English, Polski, Español, Deutsch, Français) i **10 motywach** kolorystycznych.

## Podgląd

```text
┌ Contexa ───────────────┐┌ Dashboard ──────────────────────────────────────────┐
│ ■ Dashboard            │  ┌ CONFIGS ────┐ ┌ PROJECTS ───┐ ┌ SKILLS ──┐ ┌ TOKENS ──┐ │
│ ■ Projekty       (1)   │  │ 2           │ │ 1           │ │ 0        │ │ 900.3M   │ │
│ ■ Skills         (0)   │  │ globalne    │ │ z zasadami  │ │ włączone │ │ 30 dni   │ │
│ ■ Tokeny               │  └─────────────┘ └─────────────┘ └──────────┘ └──────────┘ │
│ ■ Ustawienia           │  ŚRODOWISKO                                            │
│ ■ Ostatnie         (48)│    Katalog domowy     C:\Users\…                      │
│                        │    …                                                   │
│ Configi                │  CONFIGS (2)  ██░░░░░░░░░░░░░░░░░░                   │
│  Op OpenCode           │    [Op] OpenCode — C:\Users\…\opencode.json          │
│     opencode.json      │  TOKENS (ostatnie 30 dni): …                        │
│  An Antigravity CLI    │    Najpopularniejsze modele (30 dni):                │
└────────────────────────┘└────────────────────────────────────────────────────────┘
 MENU │ q wyjście · r odśwież · ↑↓/j/k nawigacja · Tab panel · ? pomoc
```

Panel **Tokens** zawiera dodatkowo wykres kalendarzowy w stylu GitHuba (ostatnie 26 tygodni × dni tygodnia) oraz tabele zużycia per okres i per model/firmę.

## Instalacja

### Gotowy plik wykonywalny (zalecane)

Pobierz `contexa-windows-x64.exe` z najnowszego wydania na stronie [Releases](https://github.com/XFABISIEK/Contexa/releases/latest) i uruchom go — możesz też dopisać jego folder do `PATH`, aby polecenie `contexa` działało w każdym terminalu. W repozytorium jest też `contexa.bat` (buduje wersję release i uruchamia aplikację) oraz skrypty skrótów (`make-shortcuts.ps1` — skróty na pulpicie i w menu Start).

### Budowanie ze źródeł

Wymaga Rust (edition 2021):

```powershell
cargo build --release
.\target\release\contexa.exe
cargo test --release    # 33 testy jednostkowe/integracyjne
```

Przy pierwszym uruchomieniu aplikacja pokazuje **ekran powitalny**: wybór języka interfejsu (English, Polski, Español, Deutsch, Français) i motywu (Midnight, Forest, Sunset, Mono, Tokyonight, Catppuccin, Dracula, Gruvbox, Nord, Solarized). Wybór zapisuje się w `%APPDATA%\contexa\settings.json` i można go zmienić w każdej chwili w zakładce **Ustawienia**.

## Funkcje

### Konfigi narzędzi AI (`Configs`)

Przy starcie (i po `r`) Contexa skanuje dysk. Narzędzie pojawia się na liście **tylko, gdy jego plik konfiguracyjny istnieje**:

| Narzędzie | Ścieżki (skrót) |
|---|---|
| Claude Code | `~/.claude/settings.json`, `~/.claude.json`, `$CLAUDE_CONFIG_DIR/settings.json` |
| Claude Desktop | `%APPDATA%\Claude\claude_desktop_config.json` |
| Gemini CLI | `~/.gemini/settings.json` |
| Antigravity CLI | `~/.gemini/antigravity-cli/settings.json` |
| Codex CLI | `~/.codex/config.toml`, `$CODEX_HOME/config.toml` |
| Aider | `~/.aider.conf.yml`, `~/.aider.conf.yaml` |
| OpenCode | `~/.config/opencode/opencode.json(.jsonc)`, `~/opencode.json(.jsonc)`, `%APPDATA%\opencode\…`, `$XDG_CONFIG_HOME/opencode/…`, `$OPENCODE_CONFIG(_DIR)` |

Dodatkowo wykrywane są configi **lokalne bieżącego katalogu** (`.claude/settings.json`, `.gemini/settings.json`, `.codex/config.toml`, `.aider.conf.yml`, `opencode.json(.jsonc)`) oznaczone `(local)`. Po wybraniu pozycji prawy panel pokazuje pełną ścieżkę i zawartość (JSON jest pretty-printowany, błędny JSON — oznaczany ostrzeżeniem), a klawisz **`e`** otwiera plik w zewnętrznym edytorze (`$VISUAL`/`$EDITOR`, domyślnie Notepad).

### Projekty (`Projects`)

Wykrywane automatycznie: bieżący katalog oraz `~/Projects`, `~/Desktop`, `~/Documents` itd. (katalog z `Cargo.toml`, `package.json`, `go.mod`, `rules.md`, `.git`…). Dla każdego projektu Contexa pokazuje:

- **szybkie podsumowanie** — stack, nazwę pakietu, języki (tylko katalog główny + `src/`), punkty wejścia i branch gita (płytkie, ograniczone odczyty, wynik cachowany do `r`),
- **kolorowe drzewko plików** (głęb. ≤ 3, pomijane `target/`, `node_modules/`, `.git`; katalogi wyróżnione kolorem),
- podgląd **zasad** (`rules.md`/`AGENTS.md`/`CLAUDE.md`) i **pamięci kontekstowej** (`memory.md`, `.contexa/memory.md`).

Klawisz **`a`** dodaje katalog ręcznie, **`x`** usuwa zaznaczony projekt; stan trzyma rejestr `%APPDATA%\contexa\projects.json` (usunięte projekty ze skanowania nie wracają po odświeżeniu).

### Skille (`Skills`)

Skanowane z `~/.claude/skills`, `~/.config/opencode/skills` i innych standardowych lokalizacji. Każdy skill można **podglądać** i **włączać/wyłączać spacją** (stan zapisywany w `skills.json`). Klawisz **`i`** instaluje gotowe szablony z wbudowanego katalogu (bez sieci), pogrupowane w kategorie:

| Kategoria | Szablony |
|---|---|
| `ui` | `ui-review`, `a11y-audit` |
| `usage` | `token-saver`, `prompt-precision` |
| `code` | `code-review`, `tests-first`, `refactor-safe` |
| `debug` | `debug-session`, `perf-profiling` |
| `docs` | `readme-writer`, `changelog` |
| `git` | `conventional-commits`, `pr-summary` |

### Zużycie tokenów (`Tokens`)

Zużycie agregowane jest z lokalnych logów narzędzi i prezentowane w trzech okresach — **dzień** (30 dni), **tydzień ISO** (12 tygodni), **miesiąc** (12 miesięcy) — przełączanych klawiszami `d`/`w`/`m` lub `←`/`→`:

- wykres kalendarzowy w stylu GitHuba (26 tygodni × 7 dni, intensywność koloru ∝ zużycie),
- tabela wejście/wyjście/cache/suma z paskami, osobno dla każdego okresu,
- **podział per model i firmę** (Claude→Anthropic, GPT/Codex→OpenAI, Gemini→Google, GLM→Z.AI itd.) dla wybranego okresu.

Źródła: Claude Code `~/.claude/projects/**/*.jsonl` (z deduplikacją wiadomości), Codex `~/.codex/sessions/**/*.jsonl` (delty `token_count`), OpenCode `~/.local/share/opencode/opencode.db` (SQLite przez systemową `winsqlite3.dll`, fallback: sumy per sesja i starsze `storage/message/*.json`), Gemini CLI `~/.gemini/tmp/**/chats/*.jsonl`. Aider nie zapisuje strukturalnych logów zużycia, więc nie jest uwzględniony. Ładowanie jest leniwe (dopiero przy wejściu w Tokens); Dashboard pokazuje potem podsumowanie ostatnich 30 dni (w tym najpopularniejsze modele). Daty w UTC.

### Ostatnie zmiany (`Recent`)

Zakładka z plikami zmienionymi w ostatnich 30 dniach we wszystkich projektach oraz w plikach configów — posortowane od najnowszych, z czasem względnym („przed chwilą”, „5 min temu”…); dolny panel pokazuje podgląd pliku, a **`e`** otwiera go w edytorze.

### Ustawienia (`Settings`)

Język interfejsu, motyw kolorystyczny, ponowne otwarcie ekranu powitalnego, **własne teksty UI** (plik `<config_dir>/contexa/texts/<język>.json` z nadpisaniami po kluczach, otwierany Enterem z tego wiersza) oraz przełącznik **auto-aktualizacji**. Wszystko zapisywane jest w `%APPDATA%\contexa\settings.json`.

## Sterowanie

| Klawisz | Akcja |
|---|---|
| `↑`/`↓` lub `j`/`k` | nawigacja (menu albo treść — zależnie od fokusu) |
| `Tab` / `h` / `l` | przełącz fokus menu ↔ treść |
| `1`–`6` | skok do sekcji: Dashboard, Projects, Skills, Tokens, Ustawienia, Ostatnie |
| `PgUp`/`PgDn`, `g`/`G` | przewijanie treści |
| `Space` | włącz/wyłącz skill |
| `e` | edytuj wybrany plik (config / zasady projektu / skill / ostatni plik) |
| `a` / `x` | dodaj / usuń projekt |
| `i` | zainstaluj skill z katalogu wg kategorii |
| `d`/`w`/`m`, `←`/`→` | okres tokenów dzień/tydzień/miesiąc |
| `u` | zainstaluj dostępną aktualizację |
| `?` | pomoc (tutorial połączenia z AI) |
| `r` / `Ctrl+R` | odśwież skanowanie |
| `q`, `Esc`, `Ctrl+Q`, `Ctrl+C` | wyjdź (terminal zawsze przywracany) |

## Tryb CLI (dla agentów AI)

Z argumentem Contexa nie otwiera TUI, tylko wypisuje stan jako tekst lub JSON i kończy działanie — dzięki temu agenci (Claude Code, OpenCode, Codex…) mogą czytać i zmieniać stan Contexa wprost z terminala:

```powershell
contexa status --json                 # configi + projekty + skille + tokeny
contexa tokens --period month --json  # okresy, sumy per narzędzie i per model
contexa configs --json                # wykryte configi (ścieżki, pochodzenie, marki)
contexa projects --json               # projekty z zasadami i pamięcią
contexa skills [--json]               # lista skilli ze stanem i kategoriami
contexa skills catalog --json         # wbudowany katalog szablonów wg kategorii
contexa skill install ui/ui-review    # szybka instalacja skilla do katalogu narzędzi
contexa skill toggle ui-review --off  # włącz/wyłącz skill po nazwie
contexa project add C:\dev\projekt    # dodaj projekt do rejestru
contexa project remove moj-projekt    # usuń projekt po nazwie lub ścieżce
contexa recent --json                 # ostatnie zmiany plików (projekty + configi)
contexa texts --json                  # plik własnych tekstów UI i aktywne nadpisania
contexa edit-config opencode --json   # tylko ścieżka configu (bez --json otwiera edytor)
contexa update --check --json         # sprawdź wersję bez instalowania
contexa update                        # pobierz i zainstaluj najnowszą wersję
```

Kody wyjścia: `0` sukces, `1` błąd wykonania, `2` błąd użycia. `contexa --help` pokazuje składnię. Interfejs CLI celowo pozostaje angielski jako interfejs maszynowy.

## Auto-aktualizacja

Przy starcie TUI (jeśli włączona w Ustawieniach) Contexa sprawdza w tle najnowsze wydanie na GitHubie. Gdy dostępna jest nowsza wersja, stopka pokazuje powiadomienie, a klawisz **`u`** pobiera plik `contexa-windows-x64.exe` z wydania, weryfikuje go sumą SHA-256 (digest assetu z GitHuba), podmienia plik wykonywalny i uruchamia nową wersję; plik z nieprawidłową sumą kontrolną nigdy nie podmienia działającej instalacji. Poprzednia wersja jest czyszczona przy następnym starcie. Do komunikacji używany jest systemowy `curl.exe` (jest w Windows 10/11), więc aplikacja nie wymaga żadnych dodatkowych zależności TLS. Ręcznie: `contexa update` / `contexa update --check`.

## Połączenie z AI — tutorial

1. **Agent ↔ Contexa przez CLI:** dopisz katalog z `contexa.exe` do `PATH`, a agent będzie mógł wykonywać np. `contexa status --json` (pełny stan), `contexa tokens --period week --json` (zużycie per model/firmę), `contexa skill toggle …` czy `contexa project add …` bez GUI. Kody wyjścia i JSON ułatwiają automatyzację.
2. **Ty edytujesz configi w Contexie:** wybierz config i naciśnij `e`; po zapisaniu zrestartuj dane narzędzie.
3. **Skille dla agentów:** zainstaluj szablony klawiszem `i` (lub CLI) — wylądują w `~/.claude/skills`/`~/.config/opencode/skills` i narzędzia wykryją je same.
4. **Projekty i pamięć:** Contexa pokazuje te same pliki zasad i pamięci, które czyta agent pracujący w projekcie (`rules.md`, `AGENTS.md`, `memory.md`) — cały kontekst projektu w jednym miejscu.
5. **Bezpieczeństwo:** wszystko lokalnie, logi tokenów tylko odczytywane (baza OpenCode w trybie read-only), zero telemetrii.

## Rozwój

```powershell
cargo test --release      # testy jednostkowe i integracyjne (m.in. parsowanie logów tokenów, nawigacja, renderowanie)
cargo build --release     # binarka: target\release\contexa.exe
cargo clippy --release    # lint
```

| Plik | Odpowiedzialność |
|---|---|
| `src/main.rs` | uruchomienie, pętla zdarzeń, klawisze, tryb CLI, edytor zewnętrzny |
| `src/app.rs` | stan aplikacji, menu, nawigacja, języki/motywy, ustawienia, treść paneli |
| `src/ui.rs` | rysowanie TUI (sidebar, panele, heatmapa tokenów, ekran powitalny, pomoc) |
| `src/scanner.rs` | skanowanie dysku: configi, projekty, skille, katalog szablonów, logi tokenów, ostatnie zmiany |
| `src/updater.rs` | auto-aktualizacja z GitHub Releases (curl + SHA-256) |
| `assets/contexa.ico` | ikona aplikacji (generowana z `Logo.png`), osadzana w `.exe` przez `build.rs` |

Wydania publikuje workflow **Release** (`.github/workflows/release.yml`): po wypchnięciu tagu `v*` buduje `contexa-windows-x64.exe` na Windows i publikuje ją w GitHub Release — ten sam asset pobiera auto-updater. Workflow **CI** uruchamia testy i build przy każdym pushu do `main` oraz pull requestcie.

Szczegóły sterowania, ścieżki configów i opcje CLI opisuje również ekran pomocy pod klawiszem `?` w samej aplikacji.

## Licencja

MIT — zobacz [github.com/XFABISIEK/Contexa](https://github.com/XFABISIEK/Contexa).
