//! Rendering only: sidebar, content pane and the bottom status bar.
//! All state lives in `app::App`; this module never touches the disk.

use crate::app::{
    tpl, App, Focus, Lang, MenuItem, Theme, ThemePalette, TokenPeriod, WelcomeFocus,
};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
    Frame,
};

// Panel colours come from the active theme (`app.theme.palette()`), so
// panes stay opaque and readable over transparent terminal backgrounds.

pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    if app.show_welcome {
        draw_welcome(frame, app, area);
        return;
    }
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(1)])
        .split(area);

    let sidebar_width = if vertical[0].width >= 100 {
        Constraint::Length(36)
    } else if vertical[0].width >= 60 {
        Constraint::Length(30)
    } else {
        Constraint::Percentage(35)
    };
    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([sidebar_width, Constraint::Min(0)])
        .split(vertical[0]);

    draw_sidebar(frame, app, horizontal[0]);
    draw_content(frame, app, horizontal[1]);
    draw_footer(frame, app, vertical[1]);
    if app.show_help {
        draw_help(frame, app, area);
    }
}

/// Truncates `text` to at most `max_chars` characters (by char count),
/// ending with an ellipsis when anything was cut. Keeps fixed-width
/// columns aligned when a label would overflow into the next column.
fn truncate_end(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut out: String = text.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

fn focus_border(focused: bool, pal: ThemePalette) -> Style {
    if focused {
        Style::default().fg(pal.border_focused)
    } else {
        Style::default().fg(pal.border_unfocused)
    }
}

fn draw_sidebar(frame: &mut Frame, app: &App, area: Rect) {
    let pal = app.theme.palette();
    let s = app.lang.strings();
    // "Configs" header rendered as a full-width bar: borders (2) and the
    // list highlight symbol (2) eat into the available text width.
    let header_label = format!(" {}", s.configs_header);
    let header_pad =
        (area.width.saturating_sub(4) as usize).saturating_sub(header_label.chars().count());
    let header_text = format!("{header_label}{:pad$}", "", pad = header_pad);

    let items: Vec<ListItem> = app
        .menu_items
        .iter()
        .map(|item| match item {
            MenuItem::Dashboard => ListItem::new(format!(" {}", s.menu_dashboard)),
            MenuItem::Projects => ListItem::new(Line::from(vec![
                Span::raw(format!(" {}", s.menu_projects)),
                Span::styled(
                    format!("  ({})", app.scan.projects.len()),
                    Style::default().fg(Color::DarkGray),
                ),
            ])),
            MenuItem::Skills => ListItem::new(Line::from(vec![
                Span::raw(format!(" {}", s.menu_skills)),
                Span::styled(
                    format!("  ({})", app.scan.skills.len()),
                    Style::default().fg(Color::DarkGray),
                ),
            ])),
            MenuItem::Tokens => ListItem::new(format!(" {}", s.menu_tokens)),
            MenuItem::Settings => ListItem::new(format!(" {}", s.menu_settings)),
            MenuItem::Recent => {
                let count = app
                    .recent_files
                    .as_ref()
                    .map(|files| format!("  ({})", files.len()))
                    .unwrap_or_default();
                ListItem::new(Line::from(vec![
                    Span::raw(format!(" {}", s.menu_recent)),
                    Span::styled(count, Style::default().fg(pal.dim)),
                ]))
            }
            MenuItem::Spacer => ListItem::new(""),
            MenuItem::ConfigsHeader => ListItem::new(Line::from(Span::styled(
                header_text.clone(),
                Style::default()
                    .bg(pal.card)
                    .fg(pal.accent_tokens)
                    .add_modifier(Modifier::BOLD),
            ))),
            MenuItem::NoConfigs => ListItem::new(Line::from(Span::styled(
                s.none_detected,
                Style::default().fg(pal.dim),
            ))),
            MenuItem::Config(index) => match app.scan.configs.get(*index) {
                Some(config) => {
                    // Brand tile (vendor monogram on its brand colour) + tool
                    // name; the file name goes on the second line, dimmed.
                    let brand = config.brand();
                    let tile_bg = Color::Rgb(brand.bg.0, brand.bg.1, brand.bg.2);
                    let tile_fg = Color::Rgb(brand.fg.0, brand.fg.1, brand.fg.2);
                    let tile_mid = Span::styled(
                        format!(" {} ", brand.monogram),
                        Style::default()
                            .bg(tile_bg)
                            .fg(tile_fg)
                            .add_modifier(Modifier::BOLD),
                    );
                    let file_name = config
                        .path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let scope = if config.local { "  (local)" } else { "" };
                    ListItem::new(vec![
                        Line::from(vec![
                            Span::raw(" "),
                            tile_mid,
                            Span::raw(format!("  {}", config.tool)),
                        ]),
                        Line::from(Span::styled(
                            format!(
                                "      {}",
                                truncate_end(
                                    &format!("{file_name}{scope}"),
                                    (area.width.saturating_sub(11)).max(8) as usize,
                                )
                            ),
                            Style::default().fg(Color::DarkGray),
                        )),
                    ])
                }
                None => ListItem::new(""),
            },
        })
        .collect();

    let block = Block::default()
        .title(format!(" Contexa v{} ", env!("CARGO_PKG_VERSION")))
        .borders(Borders::ALL)
        .border_style(focus_border(app.focus == Focus::Menu, pal))
        .title_style(Style::default().add_modifier(Modifier::BOLD));

    let highlight = if app.focus == Focus::Menu {
        Style::default()
            .bg(pal.selection)
            .fg(Color::White)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .bg(pal.border_unfocused)
            .fg(Color::White)
            .add_modifier(Modifier::BOLD)
    };

    let list = List::new(items)
        .block(block)
        .style(Style::default().bg(pal.panel))
        .highlight_style(highlight)
        .highlight_symbol("> ");
    let mut state = ListState::default();
    state.select(Some(app.selected));
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_content(frame: &mut Frame, app: &App, area: Rect) {
    let focused = app.focus == Focus::Content;
    let pal = app.theme.palette();
    match app.selected_item() {
        MenuItem::Dashboard => draw_dashboard(frame, app, area, focused),
        MenuItem::Config(_) => draw_config_pane(frame, app, area, focused, pal),
        MenuItem::Tokens => draw_tokens(frame, app, area, focused),
        MenuItem::Settings => draw_settings(frame, app, area, focused),
        MenuItem::Recent => draw_recent(frame, app, area, focused),
        MenuItem::Projects => draw_projects(frame, app, area, focused),
        MenuItem::Skills => draw_skills(frame, app, area, focused),
        MenuItem::Spacer | MenuItem::ConfigsHeader | MenuItem::NoConfigs => {
            // Navigation never lands here, but keep draw total.
            draw_text_pane(frame, area, " Configs ", "", 0, focused, pal);
        }
    }
}

fn draw_dashboard(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let pal = app.theme.palette();
    let s = app.lang.strings();
    if area.height < 12 {
        draw_text_pane(frame, area, " Dashboard ", &app.body, app.scroll, focused, pal);
        return;
    }
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(6), Constraint::Min(0)])
        .split(area);
    let stats = app.dashboard_stats();
    let cards = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(25),
            Constraint::Percentage(25),
            Constraint::Percentage(25),
            Constraint::Percentage(25),
        ])
        .split(vertical[0]);
    stat_card(
        frame,
        cards[0],
        " CONFIGS ",
        pal.accent_dashboard,
        &stats.configs.to_string(),
        &tpl(
            s.dash_global_local,
            &[
                (stats.configs - stats.configs_local).to_string(),
                stats.configs_local.to_string(),
            ],
        ),
        pal,
    );
    stat_card(
        frame,
        cards[1],
        " PROJECTS ",
        pal.accent_projects,
        &stats.projects.to_string(),
        &format!("{} {}", stats.projects_rules, s.proj_rules.to_lowercase()),
        pal,
    );
    stat_card(
        frame,
        cards[2],
        " SKILLS ",
        pal.accent_skills,
        &stats.skills.to_string(),
        &format!("{} {}", stats.skills_enabled, s.word_enabled),
        pal,
    );
    stat_card(
        frame,
        cards[3],
        " TOKENS ",
        pal.accent_tokens,
        &crate::scanner::format_count_short(stats.tokens_total.total()),
        s.tokens_card_sub,
        pal,
    );
    draw_text_pane(
        frame,
        vertical[1],
        " Dashboard ",
        &app.body,
        app.scroll,
        focused,
        pal,
    );
}

fn stat_card(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    accent: Color,
    value: &str,
    sublabel: &str,
    pal: ThemePalette,
) {
    let block = Block::default()
        .title(title.to_string())
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title_style(
            Style::default()
                .fg(accent)
                .add_modifier(Modifier::BOLD),
        );
    let lines = vec![
        Line::raw(""),
        Line::from(Span::styled(
            value.to_string(),
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        ))
        .alignment(Alignment::Center),
        Line::from(Span::styled(
            sublabel.to_string(),
            Style::default().fg(pal.dim),
        ))
        .alignment(Alignment::Center),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .block(block)
            .style(Style::default().bg(pal.card)),
        area,
    );
}

/// Config pane: line-number gutter, manual wrapping aligned to the text
/// column (long JSON strings stay readable), and light syntax colours.
/// In diff mode the pre-coloured snapshot diff is shown instead.
fn draw_config_pane(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    focused: bool,
    pal: ThemePalette,
) {
    let title = match app.selected_item() {
        MenuItem::Config(index) => app
            .scan
            .configs
            .get(index)
            .map(|config| {
                // Mode hint in the pane title: [←→] = horizontal scrolling,
                // [wrap] = wrapped rendering (toggle with `w`).
                let mode = if app.config_wrap { "[wrap]" } else { "[←→]" };
                format!(" {} {} ", config.tool, mode)
            })
            .unwrap_or_else(|| " Config ".to_string()),
        _ => " Config ".to_string(),
    };
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(focus_border(focused, pal))
        .title_style(Style::default().add_modifier(Modifier::BOLD));

    let (logical, numbered): (Vec<Line<'static>>, bool) =
        if app.config_diff_view && !app.config_diff_lines.is_empty() {
            (app.config_diff_lines.clone(), false)
        } else {
            (
                app.body
                    .lines()
                    .map(|line| highlight_config_line(line, pal))
                    .collect(),
                true,
            )
        };
    let width = area.width.saturating_sub(2) as usize;
    let display = wrap_with_gutter(
        &logical,
        width,
        numbered,
        pal,
        if app.config_wrap {
            None
        } else {
            Some(app.config_hscroll)
        },
    );
    frame.render_widget(
        Paragraph::new(Text::from(display))
            .block(block)
            .style(Style::default().bg(pal.panel))
            .scroll((app.scroll, 0)),
        area,
    );
}

/// Wraps styled lines to `width` columns. With `numbered`, prefixes each
/// logical line with its 1-based number; continuation lines align under
/// the text column instead of restarting at the pane edge.
fn wrap_with_gutter(
    lines: &[Line<'static>],
    width: usize,
    numbered: bool,
    pal: ThemePalette,
    hscroll: Option<usize>,
) -> Vec<Line<'static>> {
    if width == 0 {
        return Vec::new();
    }
    let gutter_w = if numbered {
        format!("{}", lines.len()).len() + 1
    } else {
        0
    };
    let indent_w = if numbered { gutter_w } else { 11 };
    let group_spans = |slice: &[(char, Style)]| -> Vec<Span<'static>> {
        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut current: Option<(Style, String)> = None;
        for (ch, style) in slice {
            match &mut current {
                Some((current_style, text)) if *current_style == *style => {
                    text.push(*ch);
                }
                _ => {
                    if let Some((old_style, text)) = current.take() {
                        spans.push(Span::styled(text, old_style));
                    }
                    current = Some((*style, ch.to_string()));
                }
            }
        }
        if let Some((style, text)) = current {
            spans.push(Span::styled(text, style));
        }
        spans
    };

    let mut out: Vec<Line<'static>> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        // Flatten spans into (char, style) so wrapping can split anywhere.
        let mut chars: Vec<(char, Style)> = Vec::new();
        for span in &line.spans {
            for ch in span.content.chars() {
                chars.push((ch, span.style));
            }
        }
        if chars.is_empty() {
            let gutter = if numbered {
                format!("{:>width$} ", index + 1, width = gutter_w - 1)
            } else {
                String::new()
            };
            out.push(Line::from(Span::styled(
                gutter,
                Style::default().fg(pal.dim),
            )));
            continue;
        }
        if let Some(off) = hscroll {
            // Editor mode: one display line per logical line, sliced from
            // the horizontal offset (Left/Right arrows move it).
            let avail = if numbered {
                width.saturating_sub(gutter_w).max(1)
            } else {
                width.max(1)
            };
            let mut spans: Vec<Span<'static>> = Vec::new();
            if numbered {
                spans.push(Span::styled(
                    format!("{:>width$} ", index + 1, width = gutter_w - 1),
                    Style::default().fg(pal.dim),
                ));
            }
            if off < chars.len() {
                let end = (off + avail).min(chars.len());
                spans.extend(group_spans(&chars[off..end]));
            }
            out.push(Line::from(spans));
            continue;
        }
        let mut start = 0usize;
        let mut first = true;
        while start < chars.len() {
            let capacity = if first {
                if numbered {
                    width.saturating_sub(gutter_w).max(1)
                } else {
                    width.max(1)
                }
            } else {
                width.saturating_sub(indent_w).max(1)
            };
            let take = capacity.min(chars.len() - start);
            let mut spans: Vec<Span<'static>> = Vec::new();
            if numbered {
                if first {
                    spans.push(Span::styled(
                        format!("{:>width$} ", index + 1, width = gutter_w - 1),
                        Style::default().fg(pal.dim),
                    ));
                } else {
                    spans.push(Span::styled(
                        " ".repeat(gutter_w),
                        Style::default().fg(pal.dim),
                    ));
                }
            } else if !first {
                spans.push(Span::styled(
                    " ".repeat(indent_w.min(width)),
                    Style::default().fg(pal.dim),
                ));
            }
            spans.extend(group_spans(&chars[start..start + take]));
            out.push(Line::from(spans));
            start += take;
            first = false;
        }
    }
    out
}

/// Lightweight syntax colouring for JSON/TOML/YAML-ish config lines:
/// keys in the projects accent, strings green, numbers/booleans yellow,
/// punctuation dim, comments dim italic.
fn highlight_config_line(text: &str, pal: ThemePalette) -> Line<'static> {
    let dims = Style::default().fg(pal.dim);
    let indent_len = text.len() - text.trim_start().len();
    let mut spans: Vec<Span<'static>> = Vec::new();
    if indent_len > 0 {
        spans.push(Span::styled(text[..indent_len].to_string(), dims));
    }
    let rest = &text[indent_len..];
    if rest.starts_with('#') {
        spans.push(Span::styled(
            rest.to_string(),
            Style::default()
                .fg(pal.dim)
                .add_modifier(Modifier::ITALIC),
        ));
        return Line::from(spans);
    }

    let chars: Vec<char> = rest.chars().collect();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '"' {
            let start = index;
            index += 1;
            while index < chars.len() {
                if chars[index] == '\\' {
                    index += 2;
                    continue;
                }
                if chars[index] == '"' {
                    index += 1;
                    break;
                }
                index += 1;
            }
            let token: String = chars[start..index.min(chars.len())].iter().collect();
            let mut lookahead = index;
            while lookahead < chars.len() && chars[lookahead] == ' ' {
                lookahead += 1;
            }
            let is_key = lookahead < chars.len()
                && (chars[lookahead] == ':' || chars[lookahead] == '=');
            let style = if is_key {
                Style::default().fg(pal.accent_projects)
            } else {
                Style::default().fg(Color::Green)
            };
            spans.push(Span::styled(token, style));
        } else if ch.is_ascii_digit()
            || (ch == '-' && index + 1 < chars.len() && chars[index + 1].is_ascii_digit())
        {
            let start = index;
            while index < chars.len()
                && (chars[index].is_ascii_digit()
                    || matches!(chars[index], '.' | 'e' | 'E' | '+' | '-'))
            {
                index += 1;
            }
            spans.push(Span::styled(
                chars[start..index].iter().collect::<String>(),
                Style::default().fg(pal.accent_tokens),
            ));
        } else if ch.is_ascii_alphabetic() {
            let start = index;
            while index < chars.len()
                && (chars[index].is_ascii_alphanumeric()
                    || chars[index] == '_'
                    || chars[index] == '-')
            {
                index += 1;
            }
            let word: String = chars[start..index].iter().collect();
            let mut lookahead = index;
            while lookahead < chars.len() && chars[lookahead] == ' ' {
                lookahead += 1;
            }
            let is_key = lookahead < chars.len()
                && (chars[lookahead] == ':' || chars[lookahead] == '=');
            let style = if is_key {
                Style::default().fg(pal.accent_projects)
            } else if matches!(word.as_str(), "true" | "false" | "null") {
                Style::default().fg(pal.accent_skills)
            } else {
                Style::default().fg(Color::White)
            };
            spans.push(Span::styled(word, style));
        } else {
            spans.push(Span::styled(ch.to_string(), dims));
            index += 1;
        }
    }
    Line::from(spans)
}

fn draw_text_pane(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    text: &str,
    scroll: u16,
    focused: bool,
    pal: ThemePalette,
) {
    let paragraph = Paragraph::new(text.to_string())
        .block(
            Block::default()
                .title(title.to_string())
                .borders(Borders::ALL)
                .border_style(focus_border(focused, pal))
                .title_style(Style::default().add_modifier(Modifier::BOLD)),
        )
        .style(Style::default().bg(pal.panel))
        .wrap(Wrap { trim: false })
        .scroll((scroll, 0));
    frame.render_widget(paragraph, area);
}

/// List/detail split sized to the actual list content (at most 45% of the
/// pane), so the detail starts right below a short list instead of after
/// a fixed 40% gap.
fn split_dynamic(area: Rect, content_lines: usize) -> Vec<Rect> {
    let max_list = ((area.height as usize) * 45 / 100).max(3);
    let list_h = (content_lines.min(max_list).max(3)).min(area.height as usize) as u16;
    Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(list_h), Constraint::Min(0)])
        .split(area)
        .to_vec()
}

/// The "Sources: …" line, with singular forms for exactly one entry/file
/// (the per-language templates are plural-only, e.g. EN "1 files").
fn sources_line(app: &App, sources_text: &str, entries: usize, files_scanned: usize) -> String {
    let s = app.lang.strings();
    let mut line = tpl(
        s.tokens_sources_tpl,
        &[
            sources_text.to_string(),
            crate::scanner::format_count(entries as u64),
            files_scanned.to_string(),
        ],
    );
    if entries == 1 {
        line = match app.lang {
            Lang::En => line.replace(" entries", " entry"),
            Lang::Pl => line.replace(" zapisów", " zapis"),
            Lang::Es => line.replace(" registros", " registro"),
            Lang::De => line.replace(" Einträge", " Eintrag"),
            Lang::Fr => line.replace(" entrées", " entrée"),
        };
    }
    if files_scanned == 1 {
        line = match app.lang {
            Lang::En => line.replace(" files", " file"),
            Lang::Pl => line.replace(" plików", " pliku"),
            Lang::Es => line.replace(" archivos", " archivo"),
            Lang::De => line.replace(" Dateien", " Datei"),
            Lang::Fr => line.replace(" fichiers", " fichier"),
        };
    }
    line
}

fn draw_tokens(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    use crate::scanner::{
        civil_from_days, format_count, format_count_short, TokenTotals,
    };
    let pal = app.theme.palette();
    let s = app.lang.strings();
    let factor = app.token_anim_factor();
    let disp = |value: u64| ((value as f64 * factor).round()) as u64;

    let title = match app.token_period {
        TokenPeriod::Day => s.tokens_day_title,
        TokenPeriod::Week => s.tokens_week_title,
        TokenPeriod::Month => s.tokens_month_title,
    };
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(focus_border(focused, pal))
        .title_style(Style::default().add_modifier(Modifier::BOLD));

    let Some(report) = app.token_report() else {
        frame.render_widget(
            Paragraph::new(s.tokens_loading)
                .block(block)
                .style(Style::default().bg(pal.panel)),
            area,
        );
        return;
    };

    if report.days.is_empty() {
        let text = s.tokens_empty;
        frame.render_widget(
            Paragraph::new(text).block(block).wrap(Wrap { trim: false }).style(
                Style::default()
                    .bg(pal.panel)
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::ITALIC),
            ),
            area,
        );
        return;
    }

    let rows = app.token_rows();
    let max_total = rows.iter().map(|row| row.totals.total()).max().unwrap_or(0);
    let mut shown = TokenTotals::default();
    for row in &rows {
        shown.add(row.totals);
    }

    let mut sources: Vec<(&String, &TokenTotals)> = report.tool_totals.iter().collect();
    sources.sort_by_key(|source| std::cmp::Reverse(source.1.total()));
    let sources_text = sources
        .iter()
        .map(|(name, totals)| format!("{} {}", name, format_count_short(totals.total())))
        .collect::<Vec<_>>()
        .join(" · ");

    let dim = Style::default().fg(pal.dim);
    let column = match app.token_period {
        TokenPeriod::Day => s.col_day,
        TokenPeriod::Week => s.col_week,
        TokenPeriod::Month => s.col_month,
    };
    let mut lines: Vec<Line> = vec![
        Line::from(vec![
            Span::styled(
                format!("{}: ", s.tokens_shown_total),
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{} {}", format_count(disp(shown.total())), s.tokens_word),
                Style::default()
                    .fg(pal.accent_tokens)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    "  {}",
                    tpl(
                        s.tokens_breakdown,
                        &[
                            format_count_short(disp(shown.input)),
                            format_count_short(disp(shown.output)),
                            format_count_short(disp(shown.cache_read + shown.cache_write)),
                        ],
                    )
                ),
                dim,
            ),
        ]),
        Line::from(Span::styled(
            format!(
                "{}: {}",
                s.tokens_sources_word,
                sources_line(app, &sources_text, report.entries, report.files_scanned)
            ),
            dim,
        )),
        Line::raw(""),
    ];

    // GitHub-style contribution graph: last 26 weeks x Mon..Sun, intensity
    // scaled to the busiest day in the window.
    {
        let (grid, start_monday) = app.token_heatmap();
        // Fit the heatmap to the pane: show only the most recent weeks
        // that fit (each week is 3 cells wide plus the weekday gutter).
        let visible_weeks = (((area.width.saturating_sub(2) as usize).saturating_sub(6)) / 3)
            .min(grid.len())
            .max(1);
        let skip_weeks = grid.len() - visible_weeks;
        let grid: Vec<_> = grid[skip_weeks..].to_vec();
        let start_monday = start_monday + skip_weeks as i64 * 7;
        let max_day = grid.iter().flatten().map(|t| t.total()).max().unwrap_or(0);
        let level_bg = [
            pal.card,
            Color::Rgb(22, 68, 48),
            Color::Rgb(26, 127, 64),
            Color::Rgb(46, 160, 67),
            Color::Rgb(57, 211, 83),
        ];
        let level_of = |total: u64| -> usize {
            if total == 0 {
                0
            } else if max_day == 0 {
                1
            } else {
                (1 + ((total as u128 * 3) / max_day as u128) as usize).min(4)
            }
        };
        lines.push(Line::from(Span::styled(
            s.tokens_last_weeks,
            Style::default().add_modifier(Modifier::BOLD),
        )));
        // Month labels above columns where the month changes.
        let mut label_chars = vec![' '; grid.len() * 3];
        let mut prev_month: Option<u32> = None;
        for col in 0..grid.len() {
            let (_, month, _) = civil_from_days(start_monday + col as i64 * 7);
            if prev_month != Some(month) {
                prev_month = Some(month);
                let abbr = s.month_abbr[(month.clamp(1, 12) - 1) as usize];
                let pos = col * 3;
                if pos + 3 <= label_chars.len() {
                    for (j, ch) in abbr.chars().enumerate() {
                        label_chars[pos + j] = ch;
                    }
                }
            }
        }
        lines.push(Line::from(Span::styled(
            format!("      {}", label_chars.into_iter().collect::<String>()),
            dim,
        )));
        let day_labels = s.weekday_labels;
        for weekday in 0..7 {
            let mut spans = vec![Span::styled(day_labels[weekday], dim)];
            for week in &grid {
                spans.push(Span::styled(
                    "  ",
                    Style::default().bg(level_bg[level_of(
                        (week[weekday].total() as f64 * factor).round() as u64,
                    )]),
                ));
                spans.push(Span::raw(" "));
            }
            lines.push(Line::from(spans));
        }
        let mut legend = vec![Span::styled(format!("      {}  ", s.tokens_less), dim)];
        for bg in level_bg {
            legend.push(Span::styled("  ", Style::default().bg(bg)));
            legend.push(Span::raw(" "));
        }
        legend.push(Span::styled(format!("  {}", s.tokens_more), dim));
        lines.push(Line::from(legend));
        lines.push(Line::raw(""));
    }

    lines.push(Line::from(Span::styled(
        format!(
            "{column:<18}{:>8}{:>8}{:>9}{:>9}{:>9}",
            s.col_input, s.col_output, s.col_cache_read, s.col_cache_write, s.col_total
        ),
        dim,
    )));

    // Bar length budget: whatever width remains after the fixed columns,
    // up to a wide-but-readable cap (uses the pane width on big terminals
    // instead of leaving the right half empty). The filled segment uses
    // ▬ rather than █: full-block cells merge adjacent rows into one
    // slab in real terminals, ▬ leaves a gap between rows.
    let bar_max = (area.width.saturating_sub(2) as usize)
        .saturating_sub(18 + 8 + 8 + 9 + 9 + 9 + 2)
        .min(48);
    for row in &rows {
        let total = row.totals.total();
        let disp_total = disp(total);
        // Square-root scale: token totals span orders of magnitude, so a
        // linear scale would crush most bars into 1-char ticks.
        let mut bar_len = if max_total > 0 && bar_max > 0 && disp_total > 0 {
            ((disp_total as f64 / max_total as f64).sqrt() * bar_max as f64).round() as usize
        } else {
            0
        };
        if disp_total > 0 && bar_len == 0 {
            bar_len = 1;
        }
        let bar_len = bar_len.min(bar_max);
        lines.push(Line::from(vec![
            Span::styled(format!("{:<18}", row.label), Style::default().fg(Color::White)),
            Span::styled(format!("{:>8}", format_count_short(disp(row.totals.input))), dim),
            Span::styled(format!("{:>8}", format_count_short(disp(row.totals.output))), dim),
            Span::styled(format!("{:>9}", format_count_short(disp(row.totals.cache_read))), dim),
            Span::styled(format!("{:>9}", format_count_short(disp(row.totals.cache_write))), dim),
            Span::styled(
                format!("{:>9}", format_count_short(disp_total)),
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::raw("  "),
            Span::styled("▬".repeat(bar_len), Style::default().fg(pal.accent_tokens)),
            Span::styled(
                "─".repeat(bar_max.saturating_sub(bar_len)),
                Style::default().fg(pal.dim),
            ),
        ]));
    }
    // Per-model / per-company breakdown for the selected period.
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        s.tokens_by_model,
        Style::default().add_modifier(Modifier::BOLD),
    )));
    let model_rows = app.token_model_rows();
    if model_rows.is_empty() {
        lines.push(Line::from(Span::styled(
            s.tokens_no_model,
            dim,
        )));
    } else {
        let model_max = model_rows.iter().map(|row| row.totals.total()).max().unwrap_or(0);
        let model_bar_max = ((area.width.saturating_sub(2) as usize)
            .saturating_sub(40 + 8 + 8 + 9 + 9 + 2))
        .clamp(10, 48);
        // The same model can appear once per tool (e.g. a Gemini model via
        // Antigravity IDE and CLI); disambiguate those rows with a short
        // tool suffix so identical labels don't look like a rendering bug.
        let duplicate_labels: std::collections::HashSet<&str> = model_rows
            .iter()
            .filter(|row| {
                model_rows
                    .iter()
                    .filter(|other| other.company == row.company && other.model == row.model)
                    .count()
                    > 1
            })
            .map(|row| row.model.as_str())
            .collect();
        for row in model_rows.iter().take(12) {
            let total = row.totals.total();
            let disp_total = disp(total);
            let mut bar_len = if model_max > 0 && disp_total > 0 {
                ((disp_total as f64 / model_max as f64).sqrt() * model_bar_max as f64).round()
                    as usize
            } else {
                0
            };
            if disp_total > 0 && bar_len == 0 {
                bar_len = 1;
            }
            let bar_len = bar_len.min(model_bar_max);
            let label = if duplicate_labels.contains(row.model.as_str()) {
                let suffix = match row.tool.as_str() {
                    "Antigravity IDE" => "IDE",
                    "Antigravity CLI" => "CLI",
                    other => other.split_whitespace().next().unwrap_or(other),
                };
                format!("{} — {} · {}", row.company, row.model, suffix)
            } else {
                format!("{} — {}", row.company, row.model)
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{:<40}", truncate_end(&label, 40)),
                    Style::default().fg(Color::White),
                ),
                Span::styled(format!("{:>8}", format_count_short(disp(row.totals.input))), dim),
                Span::styled(format!("{:>8}", format_count_short(disp(row.totals.output))), dim),
                Span::styled(
                    format!(
                        "{:>9}",
                        format_count_short(disp(row.totals.cache_read + row.totals.cache_write))
                    ),
                    dim,
                ),
                Span::styled(
                    format!("{:>9}", format_count_short(disp_total)),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::raw("  "),
                Span::styled("▬".repeat(bar_len), Style::default().fg(pal.accent_tokens)),
                Span::styled(
                    "─".repeat(model_bar_max.saturating_sub(bar_len)),
                    Style::default().fg(pal.dim),
                ),
            ]));
        }
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        s.tokens_keys,
        dim,
    )));

    // No wrapping: table columns stay aligned and clip at the pane edge.
    let paragraph = Paragraph::new(lines)
        .block(block)
        .style(Style::default().bg(pal.panel))
        .scroll((app.scroll, 0));
    frame.render_widget(paragraph, area);
}

fn draw_settings(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let pal = app.theme.palette();
    let s = app.lang.strings();
    let block = Block::default()
        .title(format!(" {} ", s.menu_settings))
        .borders(Borders::ALL)
        .border_style(focus_border(focused, pal))
        .title_style(Style::default().add_modifier(Modifier::BOLD));

    let row = |index: usize, label: &str, value: String| {
        let is_current = app.settings_index == index;
        let selected = focused && is_current;
        let marker_style = if selected {
            Style::default().fg(pal.accent_settings)
        } else {
            Style::default().fg(pal.dim)
        };
        let label_style = if selected {
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        Line::from(vec![
            // Keep the current-row marker visible even when the pane is
            // unfocused, so Up/Down position stays readable.
            Span::styled(if is_current { "› " } else { "  " }, marker_style),
            Span::styled(label.to_string(), label_style),
            Span::styled(format!("  < {value} >"), Style::default().fg(pal.dim)),
        ])
    };

    let texts_label = app.txt(
        "settings_texts",
        match app.lang {
            Lang::En => "Custom texts",
            Lang::Pl => "Własne teksty",
            Lang::Es => "Textos personalizados",
            Lang::De => "Eigene Texte",
            Lang::Fr => "Textes personnalisés",
        },
    );
    let texts_value = format!(
        "{} · {}",
        app.overrides_count(),
        app.texts_path()
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    );
    let lines = vec![
        row(0, s.welcome_language, app.lang.native_name().to_string()),
        row(1, s.welcome_theme, app.theme.name(app.lang).to_string()),
        row(2, s.settings_welcome, "→".to_string()),
        row(3, &texts_label, texts_value),
        row(
            4,
            s.settings_autoupdate,
            (if app.auto_update {
                s.skill_status_on
            } else {
                s.skill_status_off
            })
            .to_string(),
        ),
        Line::raw(""),
        Line::from(Span::styled(s.settings_hint, Style::default().fg(pal.dim))),
        Line::from(Span::styled(
            s.settings_shortcuts,
            Style::default().fg(pal.dim),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .block(block)
            .style(Style::default().bg(pal.panel)),
        area,
    );
}

fn draw_welcome(frame: &mut Frame, app: &App, area: Rect) {
    let pal = app.theme.palette();
    let s = app.lang.strings();
    frame.render_widget(Clear, area);

    let popup = centered_rect(78, 80, area);
    let border_accent = [
        pal.accent_dashboard,
        pal.accent_projects,
        pal.accent_skills,
        pal.accent_tokens,
    ][(app.anim_tick / 4) as usize % 4];
    let block = Block::default()
        .title(" Contexa ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_accent))
        .title_style(Style::default().add_modifier(Modifier::BOLD));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(inner);

    let spinner = ["|", "/", "-", "\\"][(app.anim_tick % 4) as usize];
    let header = vec![
        Line::from(vec![
            Span::styled(spinner, Style::default().fg(pal.accent_dashboard)),
            Span::raw(" "),
            Span::styled(
                s.welcome_title.to_string(),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
        ])
        .alignment(Alignment::Center),
        Line::from(Span::styled(
            s.welcome_subtitle.to_string(),
            Style::default().fg(pal.dim),
        ))
        .alignment(Alignment::Center),
        Line::from(Span::styled(
            format!("v{}", env!("CARGO_PKG_VERSION")),
            Style::default().fg(pal.dim),
        ))
        .alignment(Alignment::Center),
    ];
    frame.render_widget(
        Paragraph::new(header).style(Style::default().bg(pal.panel)),
        rows[0],
    );

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[1]);

    let panel_block = |title: &str, is_focused: bool| {
        Block::default()
            .title(title.to_string())
            .borders(Borders::ALL)
            .border_style(Style::default().fg(if is_focused {
                pal.border_focused
            } else {
                pal.border_unfocused
            }))
            .title_style(Style::default().add_modifier(Modifier::BOLD))
    };

    // Vertically centre the option lists inside their panels instead of
    // leaving a large empty area below them on tall terminals.
    let inner_h = (cols[0].height.saturating_sub(2)) as usize;
    let lang_pad = inner_h.saturating_sub(Lang::ALL.len()) / 2;
    let theme_pad = inner_h.saturating_sub(Theme::ALL.len()) / 2;
    let mut lang_lines: Vec<Line> = vec![Line::raw(""); lang_pad];
    for (index, lang) in Lang::ALL.iter().enumerate() {
        let selected = index == app.welcome_lang_index;
        let marker = if selected { "● " } else { "○ " };
        let style = if selected && app.welcome_focus == WelcomeFocus::Language {
            Style::default()
                .bg(pal.selection)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        lang_lines.push(Line::from(Span::styled(
            format!("{marker}{}", lang.native_name()),
            style,
        )));
    }
    frame.render_widget(
        Paragraph::new(lang_lines)
            .block(panel_block(
                s.welcome_language,
                app.welcome_focus == WelcomeFocus::Language,
            ))
            .style(Style::default().bg(pal.panel)),
        cols[0],
    );

    let mut theme_lines: Vec<Line> = vec![Line::raw(""); theme_pad];
    for (index, theme) in Theme::ALL.iter().enumerate() {
        let selected = index == app.welcome_theme_index;
        let marker = if selected { "● " } else { "○ " };
        let style = if selected && app.welcome_focus == WelcomeFocus::Theme {
            Style::default()
                .bg(pal.selection)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        let tp = theme.palette();
        let label = format!("{marker}{:<18}", theme.name(app.lang));
        let mut spans = vec![Span::styled(label, style), Span::raw(" ")];
        for bg in [tp.panel, tp.card, tp.accent_dashboard] {
            spans.push(Span::styled("  ", Style::default().bg(bg)));
            spans.push(Span::raw(" "));
        }
        theme_lines.push(Line::from(spans));
    }
    frame.render_widget(
        Paragraph::new(theme_lines)
            .block(panel_block(
                s.welcome_theme,
                app.welcome_focus == WelcomeFocus::Theme,
            ))
            .style(Style::default().bg(pal.panel)),
        cols[1],
    );

    frame.render_widget(
        Paragraph::new(
            Line::from(Span::styled(
                s.welcome_hint.to_string(),
                Style::default().fg(pal.dim),
            ))
            .alignment(Alignment::Center),
        )
        .style(Style::default().bg(pal.footer)),
        rows[2],
    );
}

fn draw_recent(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    use crate::scanner::civil_from_days;
    let pal = app.theme.palette();
    let s = app.lang.strings();
    let block = Block::default()
        .title(format!(" {} ", s.menu_recent))
        .borders(Borders::ALL)
        .border_style(focus_border(focused, pal))
        .title_style(Style::default().add_modifier(Modifier::BOLD));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(files) = app.recent_files.clone() else {
        frame.render_widget(
            Paragraph::new(s.tokens_loading).style(
                Style::default()
                    .bg(pal.panel)
                    .fg(pal.dim)
                    .add_modifier(Modifier::ITALIC),
            ),
            inner,
        );
        return;
    };
    if files.is_empty() {
        frame.render_widget(
            Paragraph::new(s.recent_empty)
                .wrap(Wrap { trim: false })
                .style(
                    Style::default()
                        .bg(pal.panel)
                        .fg(pal.dim)
                        .add_modifier(Modifier::ITALIC),
                ),
            inner,
        );
        return;
    }

    let chunks = split_dynamic(inner, files.len() * 2);
    let items: Vec<ListItem> = files
        .iter()
        .map(|file| {
            let name = file
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| file.path.display().to_string());
            let days = file.modified_ms.div_euclid(86_400_000);
            let tod = file.modified_ms.rem_euclid(86_400_000) / 1000;
            let (y, m, d) = civil_from_days(days);
            let when = format!(
                "{y:04}-{m:02}-{d:02} {:02}:{:02}",
                tod / 3600,
                (tod / 60) % 60
            );
            ListItem::new(vec![
                Line::from(vec![
                    Span::styled(
                        name,
                        Style::default().add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("  {}", file.project),
                        Style::default().fg(pal.dim),
                    ),
                ]),
                Line::from(Span::styled(
                    format!(
                        "    {} · {} · {} · {} B",
                        relative_time(file.modified_ms, app.lang),
                        when,
                        file.path.display(),
                        crate::scanner::format_count(file.size)
                    ),
                    Style::default().fg(pal.dim),
                )),
            ])
        })
        .collect();

    let list = List::new(items)
        .style(Style::default().bg(pal.panel))
        .highlight_style(if focused {
            Style::default()
                .bg(pal.selection)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            // Unfocused panes keep a dimmer selection, like the sidebar.
            Style::default()
                .bg(pal.border_unfocused)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        })
        .highlight_symbol("> ");
    let mut state = ListState::default();
    state.select(Some(app.recent_index));
    frame.render_stateful_widget(list, chunks[0], &mut state);

    let detail_text = if app.detail_lines.is_empty() {
        Text::from(app.detail.clone())
    } else {
        Text::from(app.detail_lines.clone())
    };
    draw_detail(frame, app, chunks[1], detail_text);
}

fn relative_time(ms: i64, lang: Lang) -> String {
    let s = lang.strings();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    let diff_s = ((now_ms - ms) / 1000).max(0);
    if diff_s < 60 {
        s.recent_just_now.to_string()
    } else if diff_s < 3600 {
        tpl(s.recent_minutes, &[(diff_s / 60).to_string()])
    } else if diff_s < 86_400 {
        tpl(s.recent_hours, &[(diff_s / 3600).to_string()])
    } else {
        tpl(s.recent_days, &[(diff_s / 86_400).to_string()])
    }
}

fn draw_tree_browser(frame: &mut Frame, app: &App, area: Rect) {
    let pal = app.theme.palette();
    if area.height == 0 || area.width == 0 {
        return;
    }
    let separator = Block::default()
        .borders(Borders::TOP)
        .border_style(Style::default().fg(pal.border_unfocused));
    let inner = separator.inner(area);
    frame.render_widget(separator, area);

    let hint = match app.lang {
        Lang::Pl => "Drzewko: ↑↓ ruch · ←→ zwiń/rozwijaj · Enter/Space przełącz · e edytuj · o otwórz · Esc wyjście",
        _ => "Tree: ↑↓ move · ←→ collapse/expand · Enter/Space toggle · e edit · o open · Esc exit",
    };
    let mut lines: Vec<Line> = vec![Line::from(Span::styled(
        hint,
        Style::default().fg(pal.dim),
    ))];

    // Root node: a filled dot anchors the whole tree visually.
    if let Some(project) = app.scan.projects.get(app.project_index) {
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(
                "● ",
                Style::default()
                    .fg(pal.accent_projects)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}/", project.name),
                Style::default()
                    .fg(pal.accent_projects)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
    }

    let visible = app.visible_tree_entries();
    let mut ancestor_last: Vec<bool> = Vec::new();
    for (index, entry) in visible.iter().enumerate() {
        ancestor_last.truncate(entry.depth.saturating_sub(1));
        let is_last = match visible.get(index + 1) {
            None => true,
            Some(next) => next.depth < entry.depth,
        };
        let selected = index == app.tree_cursor;
        let row_style = if selected {
            Style::default().bg(pal.selection)
        } else {
            Style::default()
        };
        let mut prefix = String::new();
        for level in 1..entry.depth {
            let ancestor_was_last = ancestor_last.get(level - 1).copied().unwrap_or(false);
            prefix.push_str(if ancestor_was_last { "    " } else { "│   " });
        }
        ancestor_last.push(is_last);
        // Branch line ending in a dot at the child node: ├─● name
        let connector = if is_last { "└─" } else { "├─" };
        let marker = if entry.is_dir && entry.has_children {
            if entry.expanded { "- " } else { "+ " }
        } else {
            "  "
        };
        let cursor = if selected { "> " } else { "  " };
        let name_style = if entry.is_dir {
            Style::default()
                .fg(pal.accent_projects)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        lines.push(Line::from(vec![
            Span::styled(
                cursor.to_string(),
                Style::default()
                    .fg(pal.accent_projects)
                    .add_modifier(Modifier::BOLD)
                    .patch(row_style),
            ),
            Span::styled(prefix, Style::default().fg(pal.dim).patch(row_style)),
            Span::styled(
                connector.to_string(),
                Style::default().fg(pal.dim).patch(row_style),
            ),
            Span::styled(
                "●",
                Style::default()
                    .fg(pal.accent_projects)
                    .add_modifier(Modifier::BOLD)
                    .patch(row_style),
            ),
            Span::raw(" "),
            Span::styled(
                marker.to_string(),
                Style::default().fg(pal.accent_projects).patch(row_style),
            ),
            Span::styled(
                format!("{}{}", entry.name, if entry.is_dir { "/" } else { "" }),
                name_style.patch(row_style),
            ),
        ]));
    }

    let inner_h = inner.height as usize;
    // +2: hint line and root line precede the first entry.
    let scroll = (app.tree_cursor + 2).saturating_sub(inner_h / 2);
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .style(Style::default().bg(pal.panel))
            .scroll((scroll as u16, 0)),
        inner,
    );
}

fn draw_projects(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let pal = app.theme.palette();
    let s = app.lang.strings();
    let block = Block::default()
        .title(" Projects ")
        .borders(Borders::ALL)
        .border_style(focus_border(focused, pal))
        .title_style(Style::default().add_modifier(Modifier::BOLD));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if app.scan.projects.is_empty() {
        frame.render_widget(
            Paragraph::new(s.empty_projects)
                .style(
                    Style::default()
                        .bg(pal.panel)
                        .fg(Color::DarkGray)
                        .add_modifier(Modifier::ITALIC),
                ),
            inner,
        );
        return;
    }

    let chunks = split_dynamic(inner, app.scan.projects.len() * 2);
    let items: Vec<ListItem> = app
        .scan
        .projects
        .iter()
        .map(|project| {
            let rules_badge = if project.rules.is_some() {
                Span::styled(
                    format!("● {}", s.proj_rules.to_lowercase()),
                    Style::default().fg(Color::Green),
                )
            } else {
                Span::styled(
                    format!("○ {}", s.proj_rules.to_lowercase()),
                    Style::default().fg(pal.dim),
                )
            };
            let memory_badge = if project.context.is_some() {
                Span::styled(
                    format!("● {}", s.proj_memory.to_lowercase()),
                    Style::default().fg(Color::Green),
                )
            } else {
                Span::styled(
                    format!("○ {}", s.proj_memory.to_lowercase()),
                    Style::default().fg(pal.dim),
                )
            };
            let markers = if project.markers.is_empty() {
                String::new()
            } else {
                format!("  [{}]", project.markers.join(", "))
            };
            ListItem::new(vec![
                Line::from(Span::styled(
                    project.name.clone(),
                    Style::default().add_modifier(Modifier::BOLD),
                )),
                Line::from(vec![
                    Span::raw("   "),
                    rules_badge,
                    Span::raw(" "),
                    memory_badge,
                    Span::styled(
                        format!("  {}{}", project.path.display(), markers),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]),
            ])
        })
        .collect();

    let list = List::new(items)
        .style(Style::default().bg(pal.panel))
        .highlight_style(if focused {
            Style::default()
                .bg(pal.selection)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            // Unfocused panes keep a dimmer selection, like the sidebar.
            Style::default()
                .bg(pal.border_unfocused)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        })
        .highlight_symbol("> ");
    let mut state = ListState::default();
    state.select(Some(app.project_index));
    frame.render_stateful_widget(list, chunks[0], &mut state);

    if app.tree_mode {
        draw_tree_browser(frame, app, chunks[1]);
    } else {
        draw_detail(frame, app, chunks[1], Text::from(app.detail_lines.clone()));
    }
}

fn draw_skills(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let pal = app.theme.palette();
    let s = app.lang.strings();
    let block = Block::default()
        .title(" Skills ")
        .borders(Borders::ALL)
        .border_style(focus_border(focused, pal))
        .title_style(Style::default().add_modifier(Modifier::BOLD));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if app.scan.skills.is_empty() {
        frame.render_widget(
            Paragraph::new(s.empty_skills).style(
                Style::default()
                    .bg(pal.panel)
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::ITALIC),
            ),
            inner,
        );
        return;
    }

    let chunks = split_dynamic(inner, app.scan.skills.len());
    let items: Vec<ListItem> = app
        .scan
        .skills
        .iter()
        .map(|skill| {
            let (state, state_style) = if skill.enabled {
                (format!("● {} ", s.skill_status_on), Style::default().fg(Color::Green))
            } else {
                (format!("○ {} ", s.skill_status_off), Style::default().fg(Color::Red))
            };
            // One compact line per skill: status, name, creator only.
            ListItem::new(Line::from(vec![
                Span::styled(state, state_style),
                Span::styled(
                    skill.name.clone(),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(" · {}", skill.author.as_deref().unwrap_or("—")),
                    Style::default().fg(pal.dim),
                ),
            ]))
        })
        .collect();

    let list = List::new(items)
        .style(Style::default().bg(pal.panel))
        .highlight_style(if focused {
            Style::default()
                .bg(pal.selection)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            // Unfocused panes keep a dimmer selection, like the sidebar.
            Style::default()
                .bg(pal.border_unfocused)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        })
        .highlight_symbol("> ");
    let mut state = ListState::default();
    state.select(Some(app.skill_index));
    frame.render_stateful_widget(list, chunks[0], &mut state);

    draw_detail(frame, app, chunks[1], Text::from(app.detail.clone()));
}

fn draw_detail(frame: &mut Frame, app: &App, area: Rect, text: Text) {
    let pal = app.theme.palette();
    if area.height == 0 || area.width == 0 {
        return;
    }
    let separator = Block::default()
        .borders(Borders::TOP)
        .border_style(Style::default().fg(pal.border_unfocused));
    let inner = separator.inner(area);
    frame.render_widget(separator, area);
    frame.render_widget(
        Paragraph::new(text)
            .style(Style::default().bg(pal.panel))
            .wrap(Wrap { trim: false })
            .scroll((app.detail_scroll, 0)),
        inner,
    );
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}

fn draw_help(frame: &mut Frame, app: &mut App, area: Rect) {
    let pal = app.theme.palette();
    let s = app.lang.strings();
    let popup = centered_rect(72, 82, area);
    // Clamp the scroll to what actually fits after word wrapping at this
    // popup size (raw line count underestimates wrapped lines, so End
    // used to stop short of the bottom).
    let inner_w = (popup.width.saturating_sub(2)).max(1) as usize;
    let inner_h = (popup.height.saturating_sub(2)).max(1) as usize;
    let wrapped: usize = s
        .help_text
        .lines()
        .map(|line| line.chars().count().div_ceil(inner_w).max(1))
        .sum();
    let max_scroll = u16::try_from(wrapped.saturating_sub(inner_h)).unwrap_or(u16::MAX);
    if app.help_scroll > max_scroll {
        app.help_scroll = max_scroll;
    }
    frame.render_widget(Clear, popup);
    let block = Block::default()
        .title(s.help_title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(pal.border_focused))
        .title_style(Style::default().add_modifier(Modifier::BOLD));
    frame.render_widget(
        Paragraph::new(s.help_text)
            .block(block)
            .style(Style::default().bg(pal.card))
            .wrap(Wrap { trim: false })
            .scroll((app.help_scroll, 0)),
        popup,
    );
}

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let pal = app.theme.palette();
    let s = app.lang.strings();
    let bg = Style::default().bg(pal.footer);
    if app.input_active() {
        let label = app.input_label().unwrap_or_default();
        let mut spans = vec![
            Span::styled(
                " INPUT ",
                Style::default()
                    .bg(pal.accent_tokens)
                    .fg(Color::Black)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
            Span::styled(
                format!(
                    "{}{}█{}",
                    label,
                    app.input_buffer
                        .chars()
                        .take(app.input_cursor)
                        .collect::<String>(),
                    app.input_buffer
                        .chars()
                        .skip(app.input_cursor)
                        .collect::<String>()
                ),
                Style::default().fg(Color::White),
            ),
        ];
        if let Some(error) = &app.input_error {
            spans.push(Span::styled(
                format!("   ! {error}"),
                Style::default()
                    .fg(Color::Red)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        spans.push(Span::styled(
            format!("   {}", s.footer_confirm_cancel),
            Style::default().fg(pal.dim),
        ));
        frame.render_widget(Paragraph::new(Line::from(spans)).style(bg), area);
        return;
    }
    if let Some(notice) = &app.notice {
        let spans = vec![
            Span::styled(
                " ! ",
                Style::default()
                    .bg(Color::Red)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!(" {notice}"), Style::default().fg(Color::Red)),
        ];
        frame.render_widget(Paragraph::new(Line::from(spans)).style(bg), area);
        return;
    }
    // Focus badge first (always visible, even on narrow terminals), then
    // key hints as bold keys + dim descriptions.
    let (badge, badge_bg) = match app.focus {
        Focus::Menu => (format!(" {} ", s.mode_menu), pal.accent_dashboard),
        Focus::Content => (format!(" {} ", s.mode_content), pal.accent_tokens),
    };
    let key = |text: &str| {
        Span::styled(
            text.to_string(),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
    };
    let desc = |text: &str| Span::styled(text.to_string(), Style::default().fg(pal.dim));

    let mut spans = vec![
        Span::styled(
            badge,
            Style::default()
                .bg(badge_bg)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        key("q"),
        desc(&format!(" {}    ", s.footer_quit)),
        key("r"),
        desc(&format!(" {}    ", s.footer_refresh)),
        key("↑↓/j/k"),
        desc(&format!(" {}    ", s.footer_navigate)),
        key("Tab"),
        desc(&format!(" {}    ", s.footer_pane)),
        key("PgUp/PgDn"),
        desc(&format!(" {}    ", s.footer_scroll)),
        key("g/G"),
        desc(&format!(" {}    ", s.footer_topbottom)),
        key("Space"),
        desc(&format!(" {}    ", s.footer_onoff)),
        key("?"),
        desc(&format!(" {}", s.footer_help)),
    ];
    if app.selected_item() == MenuItem::Tokens {
        spans.push(Span::raw("    "));
        spans.push(key("d/w/m"));
        spans.push(desc(&format!(" {}    ", s.footer_period)));
        spans.push(key("Left/Right"));
        spans.push(desc(&format!(" {}", s.footer_period)));
    }
    // Version goes right after the focus badge (not at the end, where
    // the hint list would clip it on wide-but-not-huge terminals).
    if area.width >= 120 {
        spans.insert(
            1,
            Span::styled(
                format!("  v{}", env!("CARGO_PKG_VERSION")),
                Style::default().fg(pal.dim),
            ),
        );
    }
    let line = Line::from(spans);
    let bar = Paragraph::new(line).style(
        Style::default()
            .fg(Color::White)
            .bg(pal.footer),
    );
    frame.render_widget(bar, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::{ConfigEntry, ProjectEntry, RecentFile, TokenTotals, TokenUsageReport};
    use ratatui::{backend::TestBackend, Terminal};
    use std::path::PathBuf;

    fn render_text(app: &mut App) -> String {
        render_text_sized(app, 100, 30)
    }

    fn render_text_sized(app: &mut App, width: u16, height: u16) -> String {
        app.show_welcome = false;
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn renders_dashboard_sidebar_and_status_bar() {
        let mut app = App::new();
        app.lang = Lang::Pl;
        let text = render_text(&mut app);
        for needle in ["Dashboard", "Projekty", "Skills", "Configi", " MENU "] {
            assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
        }
    }

    #[test]
    fn renders_config_pane_with_path_and_pretty_content() {
        let dir = std::env::temp_dir()
            .join(format!("contexa-ui-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "{\"theme\":\"dark\"}").unwrap();

        let mut app = App::new();
        app.scan.configs = vec![ConfigEntry {
            tool: "Claude Code".to_string(),
            path: path.clone(),
            local: false,
        }];
        app.menu_items = vec![MenuItem::Config(0)];
        app.selected = 0;
        app.refresh_content();

        let text = render_text(&mut app);
        assert!(text.contains("Claude Code"), "missing tool name in:\n{text}");
        assert!(
            text.contains("settings.json"),
            "missing config path in:\n{text}"
        );
        assert!(text.contains("\"theme\""), "missing config body in:\n{text}");
        assert!(text.contains("dark"), "missing config value in:\n{text}");
        let _ = PathBuf::from(&path);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renders_project_pane_with_quick_summary_and_tree() {
        let base =
            std::env::temp_dir().join(format!("contexa-ui-tree-{}", std::process::id()));
        let dir = base.join("demo");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();

        let mut app = App::new();
        app.lang = Lang::Pl;
        app.scan.projects = vec![ProjectEntry {
            name: "demo".to_string(),
            path: dir.clone(),
            markers: vec!["Cargo.toml".to_string()],
            rules: None,
            context: None,
        }];
        app.menu_items = vec![MenuItem::Projects];
        app.selected = 0;
        app.project_index = 0;
        app.refresh_content();

        // Roomier terminal: header + summary + tree must all fit the detail
        // pane (on smaller terminals the detail pane scrolls with PgUp/PgDn).
        let text = render_text_sized(&mut app, 120, 50);
        assert!(
            text.contains("szybkie podsumowanie"),
            "missing summary:\n{text}"
        );
        assert!(text.contains("Pakiet:"), "missing package name:\n{text}");
        assert!(text.contains("Rust"), "missing stack:\n{text}");
        assert!(text.contains("drzewko plików"), "missing tree heading:\n{text}");
        assert!(
            text.contains("├──") || text.contains("└──"),
            "missing tree connectors:\n{text}"
        );
        assert!(text.contains("main.rs"), "missing tree file:\n{text}");
        assert!(text.contains("src/"), "missing tree dir:\n{text}");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn renders_tokens_pane_by_day() {
        let mut app = App::new();
        app.lang = Lang::Pl;
        let mut report = TokenUsageReport::default();
        report.days.insert(
            "2026-12-13".to_string(),
            TokenTotals {
                input: 1234,
                output: 567,
                cache_read: 8900,
                cache_write: 0,
            },
        );
        report.tool_totals.insert(
            "OpenCode".to_string(),
            TokenTotals {
                input: 1234,
                output: 567,
                cache_read: 8900,
                cache_write: 0,
            },
        );
        report.entries = 42;
        report.files_scanned = 3;
        app.token_usage = Some(report);
        app.menu_items = vec![MenuItem::Tokens];
        app.selected = 0;

        let text = render_text_sized(&mut app, 120, 30);
        assert!(text.contains("Tokens — wg dnia"), "missing title:\n{text}");
        assert!(text.contains("2026-12-13"), "missing day row:\n{text}");
        assert!(text.contains("1.2K"), "missing compact input:\n{text}");
        assert!(text.contains("10,701"), "missing total:\n{text}");
        assert!(text.contains("OpenCode"), "missing source:\n{text}");
        assert!(text.contains("▬"), "missing bar:\n{text}");
    }

    #[test]
    fn renders_help_overlay_with_ai_tutorial() {
        let mut app = App::new();
        app.lang = Lang::Pl;
        app.show_help = true;
        let text = render_text(&mut app);
        assert!(
            text.contains("POŁĄCZENIE CONTEKSTA Z AI"),
            "missing help title:\n{text}"
        );
        assert!(
            text.contains("contexa status --json"),
            "missing CLI tutorial:\n{text}"
        );
    }

    #[test]
    fn renders_welcome_screen_with_languages_and_themes() {
        let mut app = App::new();
        app.lang = Lang::Pl;
        app.theme = Theme::Forest;
        app.show_welcome = true;
        app.welcome_lang_index = Lang::Pl.index();
        app.welcome_theme_index = Theme::Forest.index();
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| draw(frame, &mut app)).unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(text.contains("Witaj w Contexa!"), "missing title:\n{text}");
        assert!(text.contains("Polski"), "missing Polish:\n{text}");
        assert!(text.contains("Español"), "missing Spanish:\n{text}");
        assert!(text.contains("Français"), "missing French:\n{text}");
        assert!(text.contains("Las"), "missing theme name:\n{text}");
        assert!(text.contains("Tokyonight"), "missing new theme:\n{text}");
        assert!(text.contains("rozpocznij"), "missing hint:\n{text}");
    }

    #[test]
    fn renders_settings_pane() {
        let mut app = App::new();
        app.lang = Lang::Pl;
        app.menu_items = vec![MenuItem::Settings];
        app.selected = 0;
        let text = render_text(&mut app);
        assert!(text.contains("Ustawienia"), "missing title:\n{text}");
        assert!(text.contains("Język"), "missing language row:\n{text}");
        assert!(text.contains("Motyw"), "missing theme row:\n{text}");
        assert!(
            text.contains("ekran powitalny"),
            "missing welcome row:\n{text}"
        );
        assert!(text.contains("Własne teksty"), "missing texts row:\n{text}");
    }

    #[test]
    fn renders_version_in_footer_on_wide_terminal() {
        let mut app = App::new();
        app.lang = Lang::En;
        let text = render_text_sized(&mut app, 140, 30);
        assert!(
            text.contains(&format!("v{}", env!("CARGO_PKG_VERSION"))),
            "missing footer version:\n{text}"
        );
        assert!(
            text.contains("Contexa v"),
            "missing sidebar title version:\n{text}"
        );
    }

    #[test]
    fn renders_settings_marker_when_unfocused() {
        let mut app = App::new();
        app.lang = Lang::En;
        app.menu_items = vec![MenuItem::Settings];
        app.selected = 0;
        app.focus = Focus::Menu;
        app.settings_index = 1;
        let text = render_text(&mut app);
        assert!(
            text.contains('›'),
            "current settings row must stay marked without focus:\n{text}"
        );
    }

    #[test]
    fn renders_sidebar_tiles_without_bar_glyphs() {
        let mut app = App::new();
        app.lang = Lang::En;
        app.scan.configs = vec![ConfigEntry {
            tool: "OpenCode".to_string(),
            path: PathBuf::from(r"C:\fake\opencode.json"),
            local: false,
        }];
        app.menu_items = vec![MenuItem::Dashboard, MenuItem::Config(0)];
        app.selected = 0;
        let text = render_text(&mut app);
        assert!(text.contains("OpenCode"), "missing tool:\n{text}");
        assert!(text.contains("Op"), "missing monogram:\n{text}");
        assert!(
            !text.contains('▌') && !text.contains('▐'),
            "tile bar glyphs must be gone:\n{text}"
        );
        assert!(
            text.contains("opencode.json"),
            "missing file name:\n{text}"
        );
    }

    #[test]
    fn truncate_end_keeps_columns_aligned() {
        assert_eq!(truncate_end("short", 40), "short");
        assert_eq!(truncate_end("1234567890", 10), "1234567890");
        assert_eq!(truncate_end("12345678901", 10), "123456789…");
        assert_eq!(truncate_end("abc", 1), "…");
        assert_eq!(truncate_end("abc", 0), "");
        // Unicode-safe: counts chars, not bytes.
        assert_eq!(truncate_end("zażółć-gęślą-jaźń", 5), "zażó…");
    }

    #[test]
    fn renders_tokens_pane_truncates_long_model_labels() {
        let mut app = App::new();
        app.lang = Lang::En;
        let mut report = TokenUsageReport::default();
        report.days.insert(
            "2026-12-13".to_string(),
            TokenTotals {
                input: 1234,
                output: 567,
                cache_read: 8900,
                cache_write: 0,
            },
        );
        report.entries = 1;
        let long_model = "deepseek-v4.1-flash-1214-uncensored-very-long-name";
        report.model_days.insert(
            format!("deepseek/{long_model}"),
            std::collections::BTreeMap::from([(
                "2026-12-13".to_string(),
                TokenTotals {
                    input: 900,
                    output: 100,
                    ..Default::default()
                },
            )]),
        );
        report.model_info.insert(
            format!("deepseek/{long_model}"),
            crate::scanner::ModelInfo {
                model: long_model.to_string(),
                provider: "deepseek".to_string(),
                company: "DeepSeek".to_string(),
                tool: "OpenCode".to_string(),
            },
        );
        app.token_usage = Some(report);
        app.menu_items = vec![MenuItem::Tokens];
        app.selected = 0;
        app.token_period = TokenPeriod::Day;

        let text = render_text_sized(&mut app, 140, 40);
        assert!(
            !text.contains(long_model),
            "long model label must be truncated:\n{text}"
        );
        assert!(
            text.contains("deepseek-v4.1-flash-1214-unc…"),
            "truncated label with ellipsis expected:\n{text}"
        );
        assert!(
            text.contains('▬'),
            "bars must use the gapped segment glyph:\n{text}"
        );
    }

    #[test]
    fn sources_line_uses_singular_for_one() {
        let mut app = App::new();
        app.lang = Lang::En;
        let line = sources_line(&app, "OpenCode 1.2K", 1, 1);
        assert!(line.contains("1 entry"), "singular entry: {line}");
        assert!(line.contains("1 file"), "singular file: {line}");
        assert!(!line.contains("files"), "plural leaked: {line}");
        let line = sources_line(&app, "OpenCode 1.2K", 2, 3);
        assert!(line.contains("2 entries"), "plural entries: {line}");
        app.lang = Lang::Pl;
        let line = sources_line(&app, "OpenCode 1.2K", 1, 1);
        assert!(!line.contains("plików"), "PL plural leaked: {line}");
    }

    #[test]
    fn renders_recent_pane_with_file_and_preview() {
        let base =
            std::env::temp_dir().join(format!("contexa-ui-recent-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("demo.rs");
        std::fs::write(&file, "fn recent() {}\n").unwrap();
        let modified_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        let mut app = App::new();
        app.lang = Lang::Pl;
        app.recent_files = Some(vec![RecentFile {
            path: file.clone(),
            project: "demo".to_string(),
            modified_ms,
            size: 15,
        }]);
        app.menu_items = vec![MenuItem::Recent];
        app.selected = 0;
        app.recent_index = 0;
        app.refresh_content();

        let text = render_text_sized(&mut app, 120, 40);
        assert!(text.contains("Ostatnie"), "missing title:\n{text}");
        assert!(text.contains("demo.rs"), "missing file row:\n{text}");
        assert!(text.contains("fn recent"), "missing preview:\n{text}");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn renders_config_diff_after_edit() {
        let base =
            std::env::temp_dir().join(format!("contexa-ui-diff-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("settings.json");
        std::fs::write(&file, "{\"theme\":\"dark\",\"volume\":5}").unwrap();

        let mut app = App::new();
        app.lang = Lang::Pl;
        app.scan.configs = vec![ConfigEntry {
            tool: "Claude Code".to_string(),
            path: file.clone(),
            local: false,
        }];
        app.menu_items = vec![MenuItem::Config(0)];
        app.selected = 0;
        app.refresh_content(); // creates the snapshot baseline (v1)

        std::fs::write(&file, "{\"theme\":\"light\",\"volume\":7,\"extra\":true}").unwrap();
        app.config_diff_view = true;
        app.refresh_content();

        let text = render_text_sized(&mut app, 120, 40);
        assert!(text.contains("+++"), "missing diff header:\n{text}");
        assert!(text.contains("\"light\""), "missing new value:\n{text}");
        assert!(text.contains("\"extra\""), "missing added key:\n{text}");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn renders_tree_browser_with_hint_and_entries() {
        let base = std::env::temp_dir().join(format!("contexa-ui-treeb-{}", std::process::id()));
        let proj = base.join("proj");
        std::fs::create_dir_all(proj.join("src")).unwrap();
        std::fs::write(proj.join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(proj.join("README.md"), "# demo\n").unwrap();

        let mut app = App::new();
        app.lang = Lang::En;
        app.scan.projects = vec![ProjectEntry {
            name: "demo".to_string(),
            path: proj.clone(),
            markers: Vec::new(),
            rules: None,
            context: None,
        }];
        app.menu_items = vec![MenuItem::Projects];
        app.selected = 0;
        app.project_index = 0;
        app.toggle_tree_mode();
        app.refresh_content();

        let text = render_text_sized(&mut app, 120, 40);
        assert!(text.contains("Tree:"), "missing tree hint:\n{text}");
        assert!(text.contains('●'), "missing root/branch dots:\n{text}");
        assert!(text.contains('├'), "missing branch lines:\n{text}");
        assert!(text.contains("main.rs"), "missing file:\n{text}");
        assert!(text.contains("README.md"), "missing file:\n{text}");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn renders_input_prompt_with_cursor_in_the_middle() {
        let mut app = App::new();
        app.lang = Lang::En;
        app.menu_items = vec![MenuItem::Projects];
        app.selected = 0;
        app.begin_add_project();
        for ch in r"C:\demo".chars() {
            app.input_push_char(ch);
        }
        app.input_move_left();
        app.input_move_left();
        app.input_move_left();
        let text = render_text(&mut app);
        assert!(
            text.contains(r"C:\d█emo"),
            "cursor must render mid-buffer:\n{text}"
        );
        app.cancel_input();
    }

    #[test]
    fn renders_content_focus_badge_after_focus_moves() {
        let mut app = App::new();
        app.lang = Lang::En;
        app.focus = Focus::Menu;
        let menu_text = render_text(&mut app);
        assert!(menu_text.contains(" MENU "), "missing menu badge:\n{menu_text}");
        app.nav_right();
        let content_text = render_text(&mut app);
        assert!(
            content_text.contains(" CONTENT "),
            "missing content badge:\n{content_text}"
        );
    }

    /// Manual screenshot generation (not part of the normal test run):
    ///   cargo test --release screenshot_export -- --ignored
    ///   python scripts/render_screenshots.py
    /// Renders key screens into `target/screenshots/*.json` cell dumps.
    #[test]
    #[ignore = "manual screenshot generation"]
    fn screenshot_export() {
        fn color_to_hex(color: Color) -> String {
            match color {
                Color::Reset => "default".to_string(),
                Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
                Color::Black => "#000000".to_string(),
                Color::Red => "#cd3131".to_string(),
                Color::Green => "#00bc00".to_string(),
                Color::Yellow => "#949400".to_string(),
                Color::Blue => "#0067c0".to_string(),
                Color::Magenta => "#bc00bc".to_string(),
                Color::Cyan => "#008284".to_string(),
                Color::Gray => "#9a9a9a".to_string(),
                Color::DarkGray => "#5a5a5a".to_string(),
                Color::LightRed => "#f14c4c".to_string(),
                Color::LightGreen => "#23d18b".to_string(),
                Color::LightYellow => "#f5f543".to_string(),
                Color::LightBlue => "#3b9ae1".to_string(),
                Color::LightMagenta => "#b4009e".to_string(),
                Color::LightCyan => "#2cb5e8".to_string(),
                Color::White => "#e5e5e5".to_string(),
                Color::Indexed(index) => {
                    let levels = [0u8, 95, 135, 175, 215, 255];
                    let (r, g, b) = if index >= 232 {
                        let v = 8 + (index - 232) * 10;
                        (v, v, v)
                    } else if index >= 16 {
                        let n = index - 16;
                        (
                            levels[(n / 36) as usize],
                            levels[((n / 6) % 6) as usize],
                            levels[(n % 6) as usize],
                        )
                    } else {
                        (index * 32, index * 32, index * 32)
                    };
                    format!("#{r:02x}{g:02x}{b:02x}")
                }
            }
        }

        fn setup_common(app: &mut App) {
            app.lang = Lang::En;
            app.theme = Theme::Midnight;
            app.show_welcome = false;
        }
        fn setup_welcome(app: &mut App) {
            setup_common(app);
            app.show_welcome = true;
            app.welcome_focus = WelcomeFocus::Language;
            app.welcome_lang_index = Lang::En.index();
            app.welcome_theme_index = Theme::Midnight.index();
        }
        fn setup_dashboard(app: &mut App) {
            setup_common(app);
            app.refresh_content();
        }
        fn setup_tokens(app: &mut App) {
            setup_common(app);
            app.jump_to_section(3);
            app.token_period = TokenPeriod::Month;
            app.refresh_content();
            app.settle_token_animation();
        }
        fn setup_projects(app: &mut App) {
            setup_common(app);
            app.jump_to_section(1);
            if let Some(index) = app
                .scan
                .projects
                .iter()
                .position(|project| project.path.ends_with("Contexa"))
            {
                app.project_index = index;
                app.refresh_content();
            }
        }
        fn setup_tree(app: &mut App) {
            setup_projects(app);
            app.toggle_tree_mode();
            app.tree_move(2);
        }
        fn setup_skills(app: &mut App) {
            setup_common(app);
            let home =
                std::env::temp_dir().join(format!("contexa-shots-{}", std::process::id()));
            let root = home.join(".claude").join("skills");
            for name in ["ui-review", "code-review", "token-saver"] {
                if let Ok(template) = crate::scanner::find_skill_template(name) {
                    let _ = crate::scanner::install_skill_template(template, &root);
                }
            }
            app.scan.skills = crate::scanner::scan_skills(&home);
            app.jump_to_section(2);
        }
        fn setup_config(app: &mut App) {
            setup_common(app);
            if let Some(position) = app
                .menu_items
                .iter()
                .position(|item| matches!(item, MenuItem::Config(_)))
            {
                app.selected = position;
                app.refresh_content();
            }
        }
        fn setup_recent(app: &mut App) {
            setup_common(app);
            app.jump_to_section(5);
        }

        type SetupFn = fn(&mut App);
        let screens: [(&str, SetupFn); 8] = [
            ("welcome", setup_welcome),
            ("dashboard", setup_dashboard),
            ("tokens", setup_tokens),
            ("projects", setup_projects),
            ("tree", setup_tree),
            ("skills", setup_skills),
            ("config", setup_config),
            ("recent", setup_recent),
        ];

        let out_dir = std::path::Path::new("target/screenshots");
        std::fs::create_dir_all(out_dir).unwrap();
        for (name, setup) in screens {
            let mut app = App::new();
            setup(&mut app);
            let mut terminal = Terminal::new(TestBackend::new(140, 40)).unwrap();
            terminal.draw(|frame| draw(frame, &mut app)).unwrap();
            let buffer = terminal.backend().buffer().clone();
            let cells: Vec<serde_json::Value> = buffer
                .content
                .iter()
                .map(|cell| {
                    serde_json::json!({
                        "ch": cell.symbol(),
                        "fg": color_to_hex(cell.fg),
                        "bg": color_to_hex(cell.bg),
                        "bold": cell.modifier.contains(Modifier::BOLD),
                        "italic": cell.modifier.contains(Modifier::ITALIC),
                    })
                })
                .collect();
            let json = serde_json::json!({
                "name": name,
                "cols": buffer.area.width,
                "rows": buffer.area.height,
                "panel": color_to_hex(app.theme.palette().panel),
                "footer": color_to_hex(app.theme.palette().footer),
                "cells": cells,
            });
            std::fs::write(
                out_dir.join(format!("{name}.json")),
                serde_json::to_string(&json).unwrap(),
            )
            .unwrap();
        }
    }

    #[test]
    fn renders_config_horizontal_scroll_when_wrap_off() {
        let base =
            std::env::temp_dir().join(format!("contexa-ui-hscroll-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("settings.json");
        std::fs::write(
            &file,
            "{\"data\":\"abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJ\"}",
        )
        .unwrap();

        let mut app = App::new();
        app.lang = Lang::En;
        app.scan.configs = vec![ConfigEntry {
            tool: "Claude Code".to_string(),
            path: file.clone(),
            local: false,
        }];
        app.menu_items = vec![MenuItem::Config(0)];
        app.selected = 0;
        app.config_wrap = false;
        app.refresh_content();
        app.config_hscroll = 10;

        let text = render_text_sized(&mut app, 120, 30);
        assert!(
            text.contains("abcdefghijklmnopqrstuvwxyz0123456789"),
            "missing scrolled segment:\n{text}"
        );
        assert!(
            !text.contains("\"data\":"),
            "key should be scrolled off:\n{text}"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn renders_skills_list_with_name_creator_and_status_only() {
        let base =
            std::env::temp_dir().join(format!("contexa-ui-skills-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let preview = base.join("SKILL.md");
        std::fs::write(&preview, "# Demo\n\nbody text\n").unwrap();

        let mut app = App::new();
        app.lang = Lang::Pl;
        app.scan.skills = vec![crate::scanner::SkillEntry {
            name: "demo-skill".to_string(),
            path: base.clone(),
            preview_path: preview,
            description: Some("long description that must not show in list".to_string()),
            category: Some("ui".to_string()),
            author: Some("Alice".to_string()),
            enabled: true,
        }];
        app.menu_items = vec![MenuItem::Skills];
        app.selected = 0;
        app.refresh_content();

        let text = render_text_sized(&mut app, 120, 30);
        assert!(text.contains("demo-skill"), "missing name:\n{text}");
        assert!(text.contains("Alice"), "missing creator:\n{text}");
        assert!(text.contains("włączony"), "missing status:\n{text}");
        assert!(
            !text.contains("long description"),
            "description must not be shown:\n{text}"
        );

        let _ = std::fs::remove_dir_all(&base);
    }
}
