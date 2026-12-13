mod app;
mod scanner;
mod ui;
mod updater;

use app::{App, Focus, TokenPeriod};
use scanner::{
    civil_from_days, create_skill_file, default_skill_root, find_skill_template, format_count,
    home_dir,
    install_category_templates,
    install_skill_template, skill_category_names, templates_in_category, ConfigEntry, SkillEntry,
};
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io::{self, stdout, Stdout};
use std::process::Command;

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> io::Result<()> {
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()
}

fn main() -> io::Result<()> {
    updater::cleanup_stale_old();
    // CLI mode (AI agents / scripts): any argument switches from the TUI
    // to a one-shot command that prints text or JSON and exits.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        std::process::exit(run_cli(&args));
    }

    enable_raw_mode()?;
    let mut out = stdout();
    execute!(out, EnterAlternateScreen)?;

    let backend = CrosstermBackend::new(out);
    let mut terminal = Terminal::new(backend)?;

    // Restore a usable terminal even if the app panics.
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(stdout(), LeaveAlternateScreen);
        original_hook(info);
    }));

    let mut app = App::new();
    let result = run(&mut terminal, &mut app);

    let _ = restore_terminal(&mut terminal);
    result
}

fn run(terminal: &mut Terminal<CrosstermBackend<Stdout>>, app: &mut App) -> io::Result<()> {
    app.begin_update_check();
    loop {
        app.poll_update();
        terminal.draw(|frame| ui::draw(frame, app))?;

        // Fully event-driven: `read()` blocks until an event arrives, so an
        // idle Contexa consumes no CPU. No polling, no sleep loops.
        // The welcome screen animates (spinner/border), so it ticks on a
        // short poll; everywhere else the loop stays fully event-driven
        // and blocks in read() until a key arrives.
        let needs_tick = app.show_welcome || app.token_animating();
        let tick_ms = if app.token_animating() { 50 } else { 120 };
        let event = if needs_tick {
            if event::poll(std::time::Duration::from_millis(tick_ms)).unwrap_or(false) {
                Some(event::read()?)
            } else {
                None
            }
        } else {
            Some(event::read()?)
        };
        if app.show_welcome {
            app.anim_tick += 1;
        }
        match event {
            // Windows fix: only handle Press. Terminals there also emit
            // Release (and Repeat) events; reacting to them would make the
            // cursor skip (double-step) on every keypress.
            Some(Event::Key(key)) if key.kind == KeyEventKind::Press => {
                handle_key(app, key.code, key.modifiers);
            }
            // Resize, animation tick (and anything else) falls through to a redraw.
            _ => {}
        }

        // Config editing: suspend the TUI, run the external editor on the
        // file with inherited terminal I/O, then resume and rescan.
        if let Some(path) = app.take_edit_request() {
            let _ = disable_raw_mode();
            let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
            let result = open_editor(&path);
            let _ = enable_raw_mode();
            let _ = execute!(terminal.backend_mut(), EnterAlternateScreen);
            let _ = terminal.clear();
            match result {
                Ok(()) => app.refresh(),
                Err(error) => app.set_notice(format!("{}: {error}", app.lang.strings().editor_prefix)),
            }
        }

        // Self-update: suspend the TUI, download + swap the executable,
        // launch the new version and exit this (old) process.
        if let Some(info) = app.take_install_request() {
            let _ = disable_raw_mode();
            let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
            println!("Updating Contexa to {}…", info.version);
            match updater::install_update(&info, true) {
                Ok(_) => std::process::exit(0),
                Err(error) => {
                    let _ = enable_raw_mode();
                    let _ = execute!(terminal.backend_mut(), EnterAlternateScreen);
                    let _ = terminal.clear();
                    app.set_notice(format!("Update: {error}"));
                    app.refresh();
                }
            }
        }

        if app.should_quit {
            break;
        }
    }
    Ok(())
}

fn handle_key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.notice = None;

    if modifiers.contains(KeyModifiers::CONTROL) {
        match code {
            KeyCode::Char('c') | KeyCode::Char('q') => {
                app.should_quit = true;
                return;
            }
            KeyCode::Char('r') => {
                app.refresh();
                return;
            }
            _ => {}
        }
    }

    // Text input captures every key (typing "q" must not quit).
    if app.input_active() {
        match code {
            KeyCode::Esc => app.cancel_input(),
            KeyCode::Enter => app.submit_input(),
            KeyCode::Backspace => app.input_backspace(),
            KeyCode::Char(ch) => app.input_push_char(ch),
            _ => {}
        }
        return;
    }

    if app.show_welcome {
        match code {
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => {
                app.welcome_toggle_focus()
            }
            KeyCode::Char('h') | KeyCode::Char('l') => app.welcome_toggle_focus(),
            KeyCode::Up | KeyCode::Char('k') => app.welcome_move(-1),
            KeyCode::Down | KeyCode::Char('j') => app.welcome_move(1),
            KeyCode::Enter | KeyCode::Esc => app.confirm_welcome(),
            _ => {}
        }
        return;
    }

    if app.tree_mode && app.selected_item() == app::MenuItem::Projects {
        match code {
            KeyCode::Esc | KeyCode::Char('t') => app.toggle_tree_mode(),
            KeyCode::Up | KeyCode::Char('k') => app.tree_move(-1),
            KeyCode::Down | KeyCode::Char('j') => app.tree_move(1),
            KeyCode::PageUp => app.tree_move(-10),
            KeyCode::PageDown => app.tree_move(10),
            KeyCode::Enter | KeyCode::Char(' ') => app.tree_toggle_expand(),
            KeyCode::Char('e') => app.request_edit(),
            _ => {}
        }
        return;
    }

    if app.show_help {
        match code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?') | KeyCode::Enter => {
                app.show_help = false;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.help_scroll = app.help_scroll.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                app.help_scroll = app.help_scroll.saturating_add(1);
            }
            KeyCode::PageUp => app.help_scroll = app.help_scroll.saturating_sub(5),
            KeyCode::PageDown => app.help_scroll = app.help_scroll.saturating_add(5),
            KeyCode::Home => app.help_scroll = 0,
            _ => {}
        }
        return;
    }

    match code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char('r') => app.refresh(),
        KeyCode::Tab | KeyCode::BackTab => app.toggle_focus(),
        KeyCode::Esc => {
            if app.focus == Focus::Content {
                app.focus = Focus::Menu;
            } else {
                app.should_quit = true;
            }
        }
        KeyCode::Up | KeyCode::Char('k') => app.nav_up(),
        KeyCode::Down | KeyCode::Char('j') => app.nav_down(),
        KeyCode::Left => app.cycle_right(-1),
        KeyCode::Right => app.cycle_right(1),
        KeyCode::Char('d') => app.press_d(),
        KeyCode::Char('w') => app.press_w(),
        KeyCode::Char('m') => app.set_token_period(TokenPeriod::Month),
        KeyCode::Char('?') => {
            app.show_help = true;
            app.help_scroll = 0;
        }
        KeyCode::Char('h') | KeyCode::Char('l') => app.toggle_focus(),
        KeyCode::Char('1') => app.jump_to_section(0),
        KeyCode::Char('2') => app.jump_to_section(1),
        KeyCode::Char('3') => app.jump_to_section(2),
        KeyCode::Char('4') => app.jump_to_section(3),
        KeyCode::Char('5') => app.jump_to_section(4),
        KeyCode::Char('6') => app.jump_to_section(5),
        KeyCode::Char('b') => app.save_config_baseline(),
        KeyCode::Char('n') => app.begin_create_skill(),
        KeyCode::Char('t') => app.toggle_tree_mode(),
        KeyCode::Char('u') => app.request_install(),
        KeyCode::Char('e') => app.request_edit(),
        KeyCode::Char('a') => app.begin_add_project(),
        KeyCode::Char('i') => app.begin_install_skill(),
        KeyCode::Char('x') | KeyCode::Delete => app.remove_selected_project(),
        KeyCode::PageUp => app.scroll_by(-5),
        KeyCode::PageDown => app.scroll_by(5),
        KeyCode::Home | KeyCode::Char('g') => app.scroll_to_top(),
        KeyCode::End | KeyCode::Char('G') => app.scroll_to_bottom(),
        KeyCode::Char(' ') => app.toggle_skill(),
        KeyCode::Enter => {
            if app.selected_item() == app::MenuItem::Settings && app.focus == Focus::Content {
                app.activate_setting();
            } else if app.selected_item() == app::MenuItem::Skills {
                app.toggle_skill();
            } else if app.focus == Focus::Menu {
                app.focus = Focus::Content;
            }
        }
        _ => {}
    }
}

// --- External editor ---------------------------------------------------------

/// Editor command line: `$VISUAL`, else `$EDITOR`, else `notepad.exe`
/// (Windows) / `vi`. May contain arguments, e.g. `code --wait`.
fn resolve_editor(visual: Option<&str>, editor: Option<&str>) -> Vec<String> {
    let chosen = visual
        .filter(|value| !value.trim().is_empty())
        .or_else(|| editor.filter(|value| !value.trim().is_empty()));
    match chosen {
        Some(value) => value
            .split_whitespace()
            .map(|part| part.to_string())
            .collect(),
        None => {
            if cfg!(windows) {
                vec!["notepad.exe".to_string()]
            } else {
                vec!["vi".to_string()]
            }
        }
    }
}

fn open_editor(path: &std::path::Path) -> Result<(), String> {
    let visual = std::env::var("VISUAL").ok();
    let editor = std::env::var("EDITOR").ok();
    let parts = resolve_editor(visual.as_deref(), editor.as_deref());
    let Some((program, args)) = parts.split_first() else {
        return Err("no editor configured".to_string());
    };
    let status = Command::new(program)
        .args(args)
        .arg(path)
        .status()
        .map_err(|err| format!("failed to launch {program}: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} exited with {status}"))
    }
}

// --- CLI mode (for AI agents and scripts) -----------------------------------
// `contexa <command> [--json]` prints machine-readable state and exits
// without starting the TUI, so agents (Claude Code, OpenCode, ...) can read
// configs/projects/skills/token usage and manage projects/skills directly.

const CLI_USAGE: &str = "\
Usage:
  contexa                 launch the TUI
  contexa status          configs + projects + skills + token totals
  contexa tokens [--period day|week|month]
  contexa configs
  contexa projects
  contexa skills
  contexa skills catalog
  contexa skill install <name|category/name|category>
  contexa skill toggle <name> [--on|--off]
  contexa skill create <name> [--category X] [--description '...'] [--edit]
  contexa project add <path>
  contexa project remove <path|name>
  contexa edit-config <tool|file>   (with --json: only prints the path)
  contexa recent
  contexa texts
  contexa update [--check]
All commands accept --json for machine-readable output.";

#[derive(Debug, PartialEq)]
enum CliCommand {
    Help,
    Status { json: bool },
    Tokens { period: TokenPeriod, json: bool },
    Configs { json: bool },
    Projects { json: bool },
    Skills { json: bool },
    SkillsCatalog { json: bool },
    SkillInstall { query: String, json: bool },
    SkillToggle { name: String, enabled: Option<bool>, json: bool },
    SkillCreate {
        name: String,
        category: Option<String>,
        description: Option<String>,
        edit: bool,
        json: bool,
    },
    ProjectAdd { path: String, json: bool },
    ProjectRemove { query: String, json: bool },
    EditConfig { query: String, json: bool },
    Recent { json: bool },
    Texts { json: bool },
    Update { check_only: bool, json: bool },
}

fn parse_period(value: &str) -> Result<TokenPeriod, String> {
    match value.to_lowercase().as_str() {
        "day" | "daily" => Ok(TokenPeriod::Day),
        "week" | "weekly" => Ok(TokenPeriod::Week),
        "month" | "monthly" => Ok(TokenPeriod::Month),
        _ => Err(format!("unknown period '{value}' (day|week|month)")),
    }
}

fn parse_cli(args: &[String]) -> Result<CliCommand, String> {
    let json = args.iter().any(|arg| arg == "--json");
    let rest: Vec<String> = args
        .iter()
        .filter(|arg| *arg != "--json")
        .cloned()
        .collect();
    let Some(command) = rest.first().map(|s| s.as_str()) else {
        return Err("missing command".to_string());
    };
    match command {
        "help" | "--help" | "-h" => Ok(CliCommand::Help),
        "status" if rest.len() == 1 => Ok(CliCommand::Status { json }),
        "configs" if rest.len() == 1 => Ok(CliCommand::Configs { json }),
        "projects" if rest.len() == 1 => Ok(CliCommand::Projects { json }),
        "skills" if rest.len() == 1 => Ok(CliCommand::Skills { json }),
        "skills" if rest.len() == 2 && rest[1] == "catalog" => {
            Ok(CliCommand::SkillsCatalog { json })
        }
        "tokens" => {
            let mut period = TokenPeriod::Day;
            let mut index = 1;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--day" => period = TokenPeriod::Day,
                    "--week" => period = TokenPeriod::Week,
                    "--month" => period = TokenPeriod::Month,
                    "--period" => {
                        let value = rest
                            .get(index + 1)
                            .ok_or_else(|| "missing value for --period".to_string())?;
                        period = parse_period(value)?;
                        index += 1;
                    }
                    other => return Err(format!("unknown tokens option '{other}'")),
                }
                index += 1;
            }
            Ok(CliCommand::Tokens { period, json })
        }
        "update" => {
            let mut check_only = false;
            for flag in &rest[1..] {
                match flag.as_str() {
                    "--check" => check_only = true,
                    other => return Err(format!("unknown update option '{other}'")),
                }
            }
            Ok(CliCommand::Update { check_only, json })
        }
        "recent" if rest.len() == 1 => Ok(CliCommand::Recent { json }),
        "texts" if rest.len() == 1 => Ok(CliCommand::Texts { json }),
        "skill" => match rest.get(1).map(|s| s.as_str()) {
            Some("install") => {
                let query = rest
                    .get(2)
                    .ok_or_else(|| "skill install needs a name, category/name or category".to_string())?;
                if rest.len() != 3 {
                    return Err("skill install takes exactly one argument".to_string());
                }
                Ok(CliCommand::SkillInstall {
                    query: query.clone(),
                    json,
                })
            }
            Some("create") => {
                let name = rest
                    .get(2)
                    .ok_or_else(|| "skill create needs a name".to_string())?
                    .clone();
                let mut category: Option<String> = None;
                let mut description: Option<String> = None;
                let mut edit = false;
                let mut index = 3;
                while index < rest.len() {
                    match rest[index].as_str() {
                        "--edit" => edit = true,
                        "--category" => {
                            category = Some(
                                rest.get(index + 1)
                                    .ok_or_else(|| "missing value for --category".to_string())?
                                    .clone(),
                            );
                            index += 1;
                        }
                        "--description" => {
                            description = Some(
                                rest.get(index + 1)
                                    .ok_or_else(|| "missing value for --description".to_string())?
                                    .clone(),
                            );
                            index += 1;
                        }
                        other => {
                            return Err(format!("unknown skill create option '{other}'"))
                        }
                    }
                    index += 1;
                }
                Ok(CliCommand::SkillCreate {
                    name,
                    category,
                    description,
                    edit,
                    json,
                })
            }
            Some("toggle") => {
                let name = rest
                    .get(2)
                    .ok_or_else(|| "skill toggle needs a skill name".to_string())?
                    .clone();
                let mut enabled: Option<bool> = None;
                for flag in &rest[3..] {
                    match flag.as_str() {
                        "--on" => enabled = Some(true),
                        "--off" => enabled = Some(false),
                        other => return Err(format!("unknown toggle option '{other}'")),
                    }
                }
                Ok(CliCommand::SkillToggle { name, enabled, json })
            }
            _ => Err(
                "usage: contexa skill install <name|category/name|category> | \
                 contexa skill toggle <name> [--on|--off]"
                    .to_string(),
            ),
        },
        "project" => match rest.get(1).map(|s| s.as_str()) {
            Some("add") => {
                let path = rest
                    .get(2)
                    .ok_or_else(|| "project add needs a path".to_string())?;
                if rest.len() != 3 {
                    return Err("project add takes exactly one path".to_string());
                }
                Ok(CliCommand::ProjectAdd {
                    path: path.clone(),
                    json,
                })
            }
            Some("remove") => {
                let query = rest
                    .get(2)
                    .ok_or_else(|| "project remove needs a path or name".to_string())?;
                if rest.len() != 3 {
                    return Err("project remove takes exactly one argument".to_string());
                }
                Ok(CliCommand::ProjectRemove {
                    query: query.clone(),
                    json,
                })
            }
            _ => Err(
                "usage: contexa project add <path> | contexa project remove <path|name>"
                    .to_string(),
            ),
        },
        "edit-config" => {
            if rest.len() != 2 {
                return Err("edit-config needs exactly one <tool|file> argument".to_string());
            }
            Ok(CliCommand::EditConfig {
                query: rest[1].clone(),
                json,
            })
        }
        _ => Err(format!("unknown command '{command}'")),
    }
}

fn run_cli(args: &[String]) -> i32 {
    match parse_cli(args) {
        Ok(command) => execute_cli(command),
        Err(error) => {
            eprintln!("error: {error}\n\n{CLI_USAGE}");
            2
        }
    }
}

fn cli_print(json: bool, human: String, value: serde_json::Value) {
    if json {
        match serde_json::to_string_pretty(&value) {
            Ok(text) => println!("{text}"),
            Err(_) => println!("{{}}"),
        }
    } else {
        print!("{human}");
        if !human.ends_with('\n') {
            println!();
        }
    }
}

fn cli_error(json: bool, message: String) -> i32 {
    if json {
        eprintln!("{}", serde_json::json!({ "error": message }));
    } else {
        eprintln!("error: {message}");
    }
    1
}

fn config_json_value(config: &ConfigEntry) -> serde_json::Value {
    serde_json::json!({
        "tool": config.tool,
        "file": config.path.file_name().map(|n| n.to_string_lossy().into_owned()),
        "path": config.path.display().to_string(),
        "local": config.local,
        "brand": config.brand().monogram,
    })
}

fn project_json_value(app: &App) -> serde_json::Value {
    serde_json::json!(
        app.scan
            .projects
            .iter()
            .map(|project| {
                serde_json::json!({
                    "name": project.name,
                    "path": project.path.display().to_string(),
                    "markers": project.markers,
                    "rules": project.rules.as_ref().map(|p| p.display().to_string()),
                    "memory": project.context.as_ref().map(|p| p.display().to_string()),
                })
            })
            .collect::<Vec<_>>()
    )
}

fn skill_json_value(skill: &SkillEntry) -> serde_json::Value {
    serde_json::json!({
        "name": skill.name,
        "path": skill.path.display().to_string(),
        "enabled": skill.enabled,
        "category": skill.category,
        "description": skill.description,
    })
}

fn iso_datetime_ms(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let tod = ms.rem_euclid(86_400_000) / 1000;
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", tod / 3600, (tod / 60) % 60, tod % 60)
}

fn totals_json(totals: scanner::TokenTotals) -> serde_json::Value {
    serde_json::json!({
        "input": totals.input,
        "output": totals.output,
        "cache_read": totals.cache_read,
        "cache_write": totals.cache_write,
        "total": totals.total(),
    })
}

fn execute_cli(command: CliCommand) -> i32 {
    match command {
        CliCommand::Help => {
            println!("{CLI_USAGE}");
            0
        }
        CliCommand::Status { json } => {
            let app = App::new();
            let report = app.token_report().cloned();
            let token_total = report.as_ref().map(|r| r.total());
            let enabled = app.scan.skills.iter().filter(|s| s.enabled).count();
            let mut human = String::from("Contexa status\n");
            human.push_str(&format!("Configs ({}):\n", app.scan.configs.len()));
            for config in &app.scan.configs {
                human.push_str(&format!(
                    "  [{}] {} — {}\n",
                    config.brand().monogram,
                    config.tool,
                    config.path.display()
                ));
            }
            human.push_str(&format!("Projects ({}):\n", app.scan.projects.len()));
            for project in &app.scan.projects {
                human.push_str(&format!("  {} — {}\n", project.name, project.path.display()));
            }
            human.push_str(&format!(
                "Skills ({}, {} enabled)\n",
                app.scan.skills.len(),
                enabled
            ));
            if let Some(totals) = token_total {
                human.push_str(&format!(
                    "Tokens (all time): {} total ({} in / {} out)\n",
                    format_count(totals.total()),
                    format_count(totals.input),
                    format_count(totals.output)
                ));
            }
            let value = serde_json::json!({
                "configs": app.scan.configs.iter().map(config_json_value).collect::<Vec<_>>(),
                "projects": project_json_value(&app),
                "skills": app.scan.skills.iter().map(skill_json_value).collect::<Vec<_>>(),
                "tokens": report.map(|r| serde_json::json!({
                    "total": totals_json(r.total()),
                    "tools": r.tool_totals,
                    "days": r.days,
                })),
            });
            cli_print(json, human, value);
            0
        }
        CliCommand::Tokens { period, json } => {
            let mut app = App::new();
            app.ensure_token_usage();
            app.token_period = period;
            let report = app.token_report().cloned().unwrap_or_default();
            let rows = app.token_rows();
            let models = app.token_model_rows();
            let mut shown = scanner::TokenTotals::default();
            for row in &rows {
                shown.add(row.totals);
            }
            let mut human = format!("Tokens by {} ({} buckets):\n", period.label(), rows.len());
            for row in &rows {
                human.push_str(&format!(
                    "{}\t{}\t{}\t{}\t{}\t{}\n",
                    row.label,
                    format_count(row.totals.input),
                    format_count(row.totals.output),
                    format_count(row.totals.cache_read),
                    format_count(row.totals.cache_write),
                    format_count(row.totals.total())
                ));
            }
            human.push_str(&format!(
                "Shown total: {} tokens\nModels:\n",
                format_count(shown.total())
            ));
            for model in &models {
                human.push_str(&format!(
                    "  {} — {} ({}) {}\n",
                    model.company,
                    model.model,
                    model.tool,
                    format_count(model.totals.total())
                ));
            }
            let value = serde_json::json!({
                "period": period.label(),
                "buckets": rows.iter().map(|row| {
                    let mut bucket = totals_json(row.totals);
                    bucket["bucket"] = serde_json::Value::String(row.label.clone());
                    bucket
                }).collect::<Vec<_>>(),
                "shown_total": totals_json(shown),
                "all_time_total": totals_json(report.total()),
                "tools": report.tool_totals,
                "models": models.iter().map(|model| serde_json::json!({
                    "model": model.model,
                    "company": model.company,
                    "tool": model.tool,
                    "provider": model.provider,
                    "icon": crate::scanner::provider_icon_for(&model.company, &model.provider, &model.model, &model.tool).glyph.to_string(),
                    "input": model.totals.input,
                    "output": model.totals.output,
                    "cache_read": model.totals.cache_read,
                    "cache_write": model.totals.cache_write,
                    "total": model.totals.total(),
                })).collect::<Vec<_>>(),
                "entries": report.entries,
                "files_scanned": report.files_scanned,
            });
            cli_print(json, human, value);
            0
        }
        CliCommand::Configs { json } => {
            let app = App::new();
            let mut human = format!("Configs ({}):\n", app.scan.configs.len());
            for config in &app.scan.configs {
                human.push_str(&format!(
                    "  [{}] {} — {}\n",
                    config.brand().monogram,
                    config.tool,
                    config.path.display()
                ));
            }
            let value = serde_json::json!(
                app.scan.configs.iter().map(config_json_value).collect::<Vec<_>>()
            );
            cli_print(json, human, value);
            0
        }
        CliCommand::Projects { json } => {
            let app = App::new();
            let mut human = format!("Projects ({}):\n", app.scan.projects.len());
            for project in &app.scan.projects {
                human.push_str(&format!(
                    "  {} — {} [rules: {}, memory: {}]\n",
                    project.name,
                    project.path.display(),
                    if project.rules.is_some() { "yes" } else { "no" },
                    if project.context.is_some() { "yes" } else { "no" }
                ));
            }
            let value = project_json_value(&app);
            cli_print(json, human, value);
            0
        }
        CliCommand::Skills { json } => {
            let app = App::new();
            let enabled = app.scan.skills.iter().filter(|s| s.enabled).count();
            let mut human = format!(
                "Skills ({}, {} enabled):\n",
                app.scan.skills.len(),
                enabled
            );
            for skill in &app.scan.skills {
                human.push_str(&format!(
                    "  [{}] {} — {}\n",
                    if skill.enabled { "on" } else { "off" },
                    skill.name,
                    skill.path.display()
                ));
            }
            let value = serde_json::json!(
                app.scan.skills.iter().map(skill_json_value).collect::<Vec<_>>()
            );
            cli_print(json, human, value);
            0
        }
        CliCommand::SkillsCatalog { json } => {
            let mut human = String::from("Bundled skill templates by category:\n");
            let mut categories: Vec<serde_json::Value> = Vec::new();
            for category in skill_category_names() {
                let templates = templates_in_category(category);
                human.push_str(&format!("  {category}:\n"));
                for template in &templates {
                    human.push_str(&format!("    {} — {}\n", template.name, template.description));
                }
                categories.push(serde_json::json!({
                    "name": category,
                    "skills": templates.iter().map(|t| serde_json::json!({
                        "name": t.name, "description": t.description
                    })).collect::<Vec<_>>(),
                }));
            }
            cli_print(json, human, serde_json::json!({ "categories": categories }));
            0
        }
        CliCommand::SkillInstall { query, json } => {
            let root = default_skill_root(&home_dir());
            if let Some((category, name)) = query.split_once('/') {
                let valid = templates_in_category(category)
                    .iter()
                    .any(|t| t.name.eq_ignore_ascii_case(name));
                if !valid {
                    return cli_error(
                        json,
                        format!("no skill '{name}' in category '{category}'"),
                    );
                }
                return match find_skill_template(name) {
                    Ok(template) => match install_skill_template(template, &root) {
                        Ok(dir) => {
                            cli_print(
                                json,
                                format!("Installed {} at {}\n", template.name, dir.display()),
                                serde_json::json!({"installed": template.name, "category": template.category, "path": dir.display().to_string()}),
                            );
                            0
                        }
                        Err(error) => cli_error(json, error),
                    },
                    Err(error) => cli_error(json, error),
                };
            }
            if skill_category_names()
                .iter()
                .any(|c| c.eq_ignore_ascii_case(&query))
            {
                return match install_category_templates(&query, &root) {
                    Ok((installed, skipped)) => {
                        let mut human = format!(
                            "Installed {} skill(s) from '{query}' into {}:\n",
                            installed.len(),
                            root.display()
                        );
                        for dir in &installed {
                            human.push_str(&format!("  {}\n", dir.display()));
                        }
                        for note in &skipped {
                            human.push_str(&format!("  skipped: {note}\n"));
                        }
                        cli_print(
                            json,
                            human,
                            serde_json::json!({
                                "category": query,
                                "installed": installed.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                                "skipped": skipped,
                            }),
                        );
                        0
                    }
                    Err(error) => cli_error(json, error),
                };
            }
            match find_skill_template(&query) {
                Ok(template) => match install_skill_template(template, &root) {
                    Ok(dir) => {
                        cli_print(
                            json,
                            format!("Installed {} at {}\n", template.name, dir.display()),
                            serde_json::json!({"installed": template.name, "category": template.category, "path": dir.display().to_string()}),
                        );
                        0
                    }
                    Err(error) => cli_error(json, error),
                },
                Err(error) => cli_error(json, error),
            }
        }
        CliCommand::SkillCreate {
            name,
            category,
            description,
            edit,
            json,
        } => {
            let root = default_skill_root(&home_dir());
            match create_skill_file(
                &name,
                category.as_deref().unwrap_or("custom"),
                description
                    .as_deref()
                    .unwrap_or("TODO: describe when to use this skill."),
                &root,
            ) {
                Ok(dir) => {
                    let file = dir.join("SKILL.md");
                    if edit && !json {
                        let _ = open_editor(&file);
                    }
                    cli_print(
                        json,
                        format!("Created skill at {}\n", dir.display()),
                        serde_json::json!({
                            "created": dir.display().to_string(),
                            "path": file.display().to_string(),
                        }),
                    );
                    0
                }
                Err(error) => cli_error(json, error),
            }
        }
        CliCommand::SkillToggle { name, enabled, json } => {
            let mut app = App::new();
            match app.set_skill_enabled_by_name(&name, enabled) {
                Ok(skill) => {
                    let human = format!(
                        "{}: {}\n",
                        skill.name,
                        if skill.enabled { "enabled" } else { "disabled" }
                    );
                    let value = skill_json_value(&skill);
                    cli_print(json, human, value);
                    0
                }
                Err(error) => cli_error(json, error),
            }
        }
        CliCommand::ProjectAdd { path, json } => {
            let mut app = App::new();
            match app.add_project(&path) {
                Ok(added) => {
                    cli_print(
                        json,
                        format!("Added project: {}\n", added.display()),
                        serde_json::json!({ "added": added.display().to_string() }),
                    );
                    0
                }
                Err(error) => cli_error(json, error),
            }
        }
        CliCommand::ProjectRemove { query, json } => {
            let mut app = App::new();
            match app.remove_project_by_query(&query) {
                Ok(removed) => {
                    cli_print(
                        json,
                        format!("Removed project: {}\n", removed.display()),
                        serde_json::json!({ "removed": removed.display().to_string() }),
                    );
                    0
                }
                Err(error) => cli_error(json, error),
            }
        }
        CliCommand::Update { check_only, json } => {
            let current = updater::current_version();
            match updater::check_latest() {
                Ok(info) => {
                    let available = updater::is_newer(current, &info.version);
                    if check_only || !available {
                        let human = if available {
                            format!(
                                "Update available: v{} (current v{current})\n  {}\nRun `contexa update` to install.\n",
                                info.version, info.url
                            )
                        } else {
                            format!("Contexa is up to date (v{current}).\n")
                        };
                        let value = serde_json::json!({
                            "current": current,
                            "latest": info.version,
                            "update_available": available,
                            "url": info.url,
                            "asset": info.asset_name,
                        });
                        cli_print(json, human, value);
                        0
                    } else {
                        match updater::install_update(&info, false) {
                            Ok(path) => {
                                cli_print(
                                    json,
                                    format!(
                                        "Updated to v{} — restart Contexa to use the new version ({})\n",
                                        info.version,
                                        path.display()
                                    ),
                                    serde_json::json!({
                                        "installed": info.version,
                                        "path": path.display().to_string(),
                                    }),
                                );
                                0
                            }
                            Err(error) => cli_error(json, error),
                        }
                    }
                }
                Err(error) => cli_error(json, error),
            }
        }
        CliCommand::Recent { json } => {
            let mut app = App::new();
            app.ensure_recent();
            let files = app.recent_files.clone().unwrap_or_default();
            let mut human = format!("Recent file changes ({}):\n", files.len());
            for file in &files {
                human.push_str(&format!(
                    "  {}  {}  ({})\n",
                    iso_datetime_ms(file.modified_ms),
                    file.path.display(),
                    file.project
                ));
            }
            let value = serde_json::json!({
                "files": files.iter().map(|file| serde_json::json!({
                    "path": file.path.display().to_string(),
                    "project": file.project,
                    "modified_ms": file.modified_ms,
                    "modified": iso_datetime_ms(file.modified_ms),
                    "size": file.size,
                })).collect::<Vec<_>>()
            });
            cli_print(json, human, value);
            0
        }
        CliCommand::Texts { json } => {
            let app = App::new();
            let path = app.texts_path();
            let mut human = format!(
                "Texts file: {}\nOverrides ({}):\n",
                path.display(),
                app.overrides_count()
            );
            for (key, value) in app.overrides_map() {
                human.push_str(&format!("  {key} = {value}\n"));
            }
            let value = serde_json::json!({
                "path": path.display().to_string(),
                "lang": app.lang.code(),
                "overrides": app.overrides_map(),
            });
            cli_print(json, human, value);
            0
        }
        CliCommand::EditConfig { query, json } => {
            let app = App::new();
            let lowered = query.to_lowercase();
            let found: Vec<&ConfigEntry> = app
                .scan
                .configs
                .iter()
                .filter(|config| {
                    config.tool.to_lowercase().contains(&lowered)
                        || config
                            .path
                            .file_name()
                            .map(|name| {
                                let name = name.to_string_lossy().to_lowercase();
                                name == lowered || name.contains(&lowered)
                            })
                            .unwrap_or(false)
                })
                .collect();
            match found.len() {
                1 => {
                    let config = found[0];
                    if json {
                        cli_print(
                            true,
                            String::new(),
                            serde_json::json!({
                                "tool": config.tool,
                                "path": config.path.display().to_string(),
                            }),
                        );
                        0
                    } else {
                        match open_editor(&config.path) {
                            Ok(()) => {
                                println!("Edited {}", config.path.display());
                                0
                            }
                            Err(error) => cli_error(false, error),
                        }
                    }
                }
                0 => cli_error(json, format!("no config matches '{query}'")),
                _ => {
                    let list = found
                        .iter()
                        .map(|config| format!("{} — {}", config.tool, config.path.display()))
                        .collect::<Vec<_>>()
                        .join("\n");
                    cli_error(json, format!("'{query}' is ambiguous:\n{list}"))
                }
            }
        }
    }
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    fn args(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| part.to_string()).collect()
    }

    #[test]
    fn parse_cli_commands() {
        assert_eq!(
            parse_cli(&args(&["tokens", "--period", "week", "--json"])).unwrap(),
            CliCommand::Tokens {
                period: TokenPeriod::Week,
                json: true
            }
        );
        assert_eq!(
            parse_cli(&args(&["status"])).unwrap(),
            CliCommand::Status { json: false }
        );
        assert_eq!(
            parse_cli(&args(&["skill", "toggle", "ui-review", "--off"])).unwrap(),
            CliCommand::SkillToggle {
                name: "ui-review".to_string(),
                enabled: Some(false),
                json: false
            }
        );
        assert_eq!(
            parse_cli(&args(&["skill", "create", "My Helper", "--category", "docs"])).unwrap(),
            CliCommand::SkillCreate {
                name: "My Helper".to_string(),
                category: Some("docs".to_string()),
                description: None,
                edit: false,
                json: false
            }
        );
        assert_eq!(
            parse_cli(&args(&["project", "add", "~/x"])).unwrap(),
            CliCommand::ProjectAdd {
                path: "~/x".to_string(),
                json: false
            }
        );
        assert!(parse_cli(&args(&["bogus"])).is_err());
        assert!(parse_cli(&args(&["tokens", "--period"])).is_err());
        assert!(parse_cli(&args(&["skill", "install"])).is_err());
    }

    #[test]
    fn resolve_editor_prefers_visual_then_editor() {
        assert_eq!(
            resolve_editor(Some("code --wait"), Some("vim")),
            vec!["code".to_string(), "--wait".to_string()]
        );
        assert_eq!(
            resolve_editor(None, Some("nano")),
            vec!["nano".to_string()]
        );
        let fallback = resolve_editor(None, None);
        assert_eq!(fallback.len(), 1);
        assert!(fallback[0] == "notepad.exe" || fallback[0] == "vi");
    }
}
