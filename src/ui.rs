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
            MenuItem::Dashboard => ListItem::new(Line::from(vec![
                Span::styled(" ■ ", Style::default().fg(pal.accent_dashboard)),
                Span::raw(s.menu_dashboard),
            ])),
            MenuItem::Projects => ListItem::new(Line::from(vec![
                Span::styled(" ■ ", Style::default().fg(pal.accent_projects)),
                Span::raw(s.menu_projects),
                Span::styled(
                    format!("  ({})", app.scan.projects.len()),
                    Style::default().fg(Color::DarkGray),
                ),
            ])),
            MenuItem::Skills => ListItem::new(Line::from(vec![
                Span::styled(" ■ ", Style::default().fg(pal.accent_skills)),
                Span::raw(s.menu_skills),
                Span::styled(
                    format!("  ({})", app.scan.skills.len()),
                    Style::default().fg(Color::DarkGray),
                ),
            ])),
            MenuItem::Tokens => ListItem::new(Line::from(vec![
                Span::styled(" ■ ", Style::default().fg(pal.accent_tokens)),
                Span::raw(s.menu_tokens),
            ])),
            MenuItem::Settings => ListItem::new(Line::from(vec![
                Span::styled(" ■ ", Style::default().fg(pal.accent_settings)),
                Span::raw(s.menu_settings),
            ])),
            MenuItem::Recent => {
                let count = app
                    .recent_files
                    .as_ref()
                    .map(|files| format!("  ({})", files.len()))
                    .unwrap_or_default();
                ListItem::new(Line::from(vec![
                    Span::styled(" ■ ", Style::default().fg(pal.accent_projects)),
                    Span::raw(s.menu_recent),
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
                    let tile = Span::styled(
                        format!(" {} ", brand.monogram),
                        Style::default()
                            .bg(Color::Rgb(brand.bg.0, brand.bg.1, brand.bg.2))
                            .fg(Color::Rgb(brand.fg.0, brand.fg.1, brand.fg.2))
                            .add_modifier(Modifier::BOLD),
                    );
                    let file_name = config
                        .path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let scope = if config.local { "  (local)" } else { "" };
                    ListItem::new(vec![
                        Line::from(vec![tile, Span::raw(format!(" {}", config.tool))]),
                        Line::from(Span::styled(
                            format!("     {file_name}{scope}"),
                            Style::default().fg(Color::DarkGray),
                        )),
                    ])
                }
                None => ListItem::new(""),
            },
        })
        .collect();

    let block = Block::default()
        .title(" Contexa ")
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
        MenuItem::Config(index) => {
            let title = app
                .scan
                .configs
                .get(index)
                .map(|config| format!(" {} ", config.tool))
                .unwrap_or_else(|| " Config ".to_string());
            draw_text_pane(frame, area, &title, &app.body, app.scroll, focused, pal);
        }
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
        &tpl(
            s.dash_projects_stats,
            &[stats.projects_rules.to_string(), stats.projects_memory.to_string()],
        ),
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
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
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

fn split_list_and_detail(area: Rect) -> Vec<Rect> {
    Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(area)
        .to_vec()
}

fn draw_tokens(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    use crate::scanner::{civil_from_days, format_count, format_count_short, TokenTotals};
    let pal = app.theme.palette();
    let s = app.lang.strings();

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
                format!("{} {}", format_count(shown.total()), s.tokens_word),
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
                            format_count_short(shown.input),
                            format_count_short(shown.output),
                            format_count_short(shown.cache_read + shown.cache_write),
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
                tpl(
                    s.tokens_sources_tpl,
                    &[
                        sources_text,
                        format_count(report.entries as u64),
                        report.files_scanned.to_string(),
                    ],
                )
            ),
            dim,
        )),
        Line::raw(""),
    ];

    // GitHub-style contribution graph: last 26 weeks x Mon..Sun, intensity
    // scaled to the busiest day in the window.
    {
        let (grid, start_monday) = app.token_heatmap();
        let max_day = grid.iter().flatten().map(|t| t.total()).max().unwrap_or(0);
        let level_bg = [
            Color::Rgb(40, 40, 55),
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
                    Style::default().bg(level_bg[level_of(week[weekday].total())]),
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

    // Bar length budget: whatever width remains after the fixed columns.
    let bar_max = (area.width.saturating_sub(2) as usize)
        .saturating_sub(18 + 8 + 8 + 9 + 9 + 9 + 2)
        .min(16);
    for row in &rows {
        let total = row.totals.total();
        let mut bar_len = if max_total > 0 && bar_max > 0 {
            ((total as u128 * bar_max as u128) / max_total as u128) as usize
        } else {
            0
        };
        if total > 0 && bar_len == 0 {
            bar_len = 1;
        }
        lines.push(Line::from(vec![
            Span::styled(format!("{:<18}", row.label), Style::default().fg(Color::White)),
            Span::styled(format!("{:>8}", format_count_short(row.totals.input)), dim),
            Span::styled(format!("{:>8}", format_count_short(row.totals.output)), dim),
            Span::styled(format!("{:>9}", format_count_short(row.totals.cache_read)), dim),
            Span::styled(format!("{:>9}", format_count_short(row.totals.cache_write)), dim),
            Span::styled(
                format!("{:>9}", format_count_short(total)),
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::raw("  "),
            Span::styled("█".repeat(bar_len), Style::default().fg(pal.accent_tokens)),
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
        for row in model_rows.iter().take(12) {
            let total = row.totals.total();
            let mut bar_len = if model_max > 0 {
                ((total as u128 * 16) / model_max as u128) as usize
            } else {
                0
            };
            if total > 0 && bar_len == 0 {
                bar_len = 1;
            }
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{:<40}", format!("{} — {}", row.company, row.model)),
                    Style::default().fg(Color::White),
                ),
                Span::styled(format!("{:>8}", format_count_short(row.totals.input)), dim),
                Span::styled(format!("{:>8}", format_count_short(row.totals.output)), dim),
                Span::styled(
                    format!(
                        "{:>9}",
                        format_count_short(row.totals.cache_read + row.totals.cache_write)
                    ),
                    dim,
                ),
                Span::styled(
                    format!("{:>9}", format_count_short(total)),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::raw("  "),
                Span::styled("█".repeat(bar_len), Style::default().fg(pal.accent_tokens)),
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
        let selected = focused && app.settings_index == index;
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
            Span::styled(if selected { "› " } else { "  " }, marker_style),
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
    let block = Block::default()
        .title(" Contexa ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(pal.border_focused))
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

    let header = vec![
        Line::from(Span::styled(
            s.welcome_title.to_string(),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ))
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

    let mut lang_lines: Vec<Line> = Vec::new();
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

    let mut theme_lines: Vec<Line> = Vec::new();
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

    let chunks = split_list_and_detail(inner);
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
        .highlight_style(
            Style::default()
                .bg(pal.selection)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut state = ListState::default();
    state.select(Some(app.recent_index));
    frame.render_stateful_widget(list, chunks[0], &mut state);

    draw_detail(frame, app, chunks[1], Text::from(app.detail.clone()));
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

    let chunks = split_list_and_detail(inner);
    let items: Vec<ListItem> = app
        .scan
        .projects
        .iter()
        .map(|project| {
            let rules_badge = if project.rules.is_some() {
                Span::styled(
                    format!("●{}", s.proj_rules.to_lowercase()),
                    Style::default().fg(Color::Green),
                )
            } else {
                Span::styled(
                    format!("○{}", s.proj_rules.to_lowercase()),
                    Style::default().fg(pal.dim),
                )
            };
            let memory_badge = if project.context.is_some() {
                Span::styled(
                    format!("●{}", s.proj_memory.to_lowercase()),
                    Style::default().fg(Color::Green),
                )
            } else {
                Span::styled(
                    format!("○{}", s.proj_memory.to_lowercase()),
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
        .highlight_style(
            Style::default()
                .bg(pal.selection)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut state = ListState::default();
    state.select(Some(app.project_index));
    frame.render_stateful_widget(list, chunks[0], &mut state);

    draw_detail(frame, app, chunks[1], Text::from(app.detail_lines.clone()));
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

    let chunks = split_list_and_detail(inner);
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
            let description = match (&skill.category, &skill.description) {
                (Some(category), Some(desc)) => format!("[{category}] {desc}"),
                (Some(category), None) => format!("[{category}]"),
                (None, Some(desc)) => desc.clone(),
                (None, None) => String::new(),
            };
            ListItem::new(vec![
                Line::from(vec![
                    Span::styled(state.to_string(), state_style),
                    Span::styled(
                        skill.name.clone(),
                        Style::default().add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        if description.is_empty() {
                            String::new()
                        } else {
                            format!(" — {description}")
                        },
                        Style::default().fg(Color::DarkGray),
                    ),
                ]),
                Line::from(Span::styled(
                    format!("    {}", skill.path.display()),
                    Style::default().fg(Color::DarkGray),
                )),
            ])
        })
        .collect();

    let list = List::new(items)
        .style(Style::default().bg(pal.panel))
        .highlight_style(
            Style::default()
                .bg(pal.selection)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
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

fn draw_help(frame: &mut Frame, app: &App, area: Rect) {
    let pal = app.theme.palette();
    let s = app.lang.strings();
    let popup = centered_rect(72, 82, area);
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
                format!("{}{}█", label, app.input_buffer),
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
    let line = Line::from(spans);
    let bar = Paragraph::new(line).style(
        Style::default()
            .fg(Color::White)
            .bg(Color::Rgb(30, 30, 46)),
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
        assert!(text.contains("█"), "missing bar:\n{text}");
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
}
