//! Application state: menu, selection, scroll offsets and generated pane
//! contents. Rendering lives in `ui.rs`, disk access in `scanner.rs`.
//!
//! Focus model: the left menu and the right pane are two focus targets.
//! `Tab` toggles between them. In menu focus ↑/↓ (or `j`/`k`) walks the
//! sidebar, automatically skipping the non-clickable `Configs` header. In
//! content focus the same keys act on the right pane: they move the
//! project/skill cursor, or scroll the text (Dashboard / config file).

use crate::scanner::{
    apply_projects_state, apply_skill_state, civil_from_days, days_from_civil, default_skill_root,
    expand_home, find_skill_template, format_count, home_dir, install_skill_template,
    load_projects_state, load_skill_state, load_token_usage, project_tree_entries,
    project_tree_entries_deep,
    quick_project_summary, read_config, read_preview, recent_files as scan_recent_files,
    load_snapshot, save_projects_state, save_skill_state, save_snapshot, scan_all,
    skill_category_names, snapshot_path_for, snapshots_dir,
    create_skill_file, provider_icon_for, slugify_skill_name, templates_in_category,
    ProjectSummary,
    ProjectsState, RecentFile, ScanResult, SkillEntry,
    SkillState, TokenTotals, TokenUsageReport, TreeEntry,
};
use crate::updater::ReleaseInfo;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Dashboard,
    Projects,
    Skills,
    /// Local token-usage report (days / weeks / months).
    Tokens,
    /// Language / theme settings.
    Settings,
    /// Recently changed files across projects (by AI tools or the user).
    Recent,
    /// Blank spacer row above the Configs header (visual breathing room).
    /// Navigation always skips it.
    Spacer,
    /// Non-clickable section header. Navigation always skips it.
    ConfigsHeader,
    /// Shown (non-clickable) only when no config file was detected at all.
    NoConfigs,
    Config(usize),
}

impl MenuItem {
    fn is_navigable(&self) -> bool {
        matches!(
            self,
            MenuItem::Dashboard
                | MenuItem::Projects
                | MenuItem::Skills
                | MenuItem::Tokens
                | MenuItem::Settings
                | MenuItem::Recent
                | MenuItem::Config(_)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Menu,
    Content,
}

/// Aggregation granularity of the Tokens pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenPeriod {
    Day,
    Week,
    Month,
}

impl TokenPeriod {
    pub fn label(self) -> &'static str {
        match self {
            TokenPeriod::Day => "day",
            TokenPeriod::Week => "week",
            TokenPeriod::Month => "month",
        }
    }

    fn cycle(self, delta: i32) -> Self {
        let order = [TokenPeriod::Day, TokenPeriod::Week, TokenPeriod::Month];
        let current = order.iter().position(|p| *p == self).unwrap_or(0) as i32;
        let next = (current + delta).rem_euclid(order.len() as i32) as usize;
        order[next]
    }

    /// How many buckets (with data) the pane shows at most.
    fn max_rows(self) -> usize {
        match self {
            TokenPeriod::Day => 30,
            TokenPeriod::Week | TokenPeriod::Month => 12,
        }
    }
}

/// One bucket (day/week/month) of the token-usage table.
#[derive(Debug, Clone)]
pub struct TokenRow {
    pub label: String,
    pub totals: TokenTotals,
}

/// Per-model totals for the selected period, with vendor attribution.
#[derive(Debug, Clone, serde::Serialize)]
pub struct TokenModelRow {
    pub model: String,
    pub company: String,
    pub provider: String,
    pub tool: String,
    pub totals: TokenTotals,
}

/// One row of the interactive project file-tree browser.
#[derive(Debug, Clone)]
pub struct VisibleTreeEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
}

/// Active text-input prompt (project path / skill install).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputKind {
    AddProject,
    InstallSkillCategory,
    InstallSkillName(String),
    CreateSkillName,
}

/// UI language, chosen on the welcome screen / in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Pl,
    Es,
    De,
    Fr,
}

impl Lang {
    pub const ALL: [Lang; 5] = [Lang::En, Lang::Pl, Lang::Es, Lang::De, Lang::Fr];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|l| *l == self).unwrap_or(0)
    }

    pub fn from_index(index: usize) -> Lang {
        Self::ALL[index % Self::ALL.len()]
    }

    pub fn cycle(self, delta: i32) -> Lang {
        let next = (self.index() as i32 + delta).rem_euclid(Self::ALL.len() as i32);
        Self::from_index(next as usize)
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Pl => "pl",
            Lang::Es => "es",
            Lang::De => "de",
            Lang::Fr => "fr",
        }
    }

    pub fn from_code(code: &str) -> Lang {
        match code.to_lowercase().as_str() {
            "pl" => Lang::Pl,
            "es" => Lang::Es,
            "de" => Lang::De,
            "fr" => Lang::Fr,
            _ => Lang::En,
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Pl => "Polski",
            Lang::Es => "Español",
            Lang::De => "Deutsch",
            Lang::Fr => "Français",
        }
    }

    pub fn strings(self) -> &'static Strings {
        match self {
            Lang::En => &STRINGS_EN,
            Lang::Pl => &STRINGS_PL,
            Lang::Es => &STRINGS_ES,
            Lang::De => &STRINGS_DE,
            Lang::Fr => &STRINGS_FR,
        }
    }
}

/// Colour theme, chosen on the welcome screen / in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Midnight,
    Forest,
    Sunset,
    Mono,
    Tokyonight,
    Catppuccin,
    Dracula,
    Gruvbox,
    Nord,
    Solarized,
    RosePine,
    Kanagawa,
    Everforest,
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub panel: ratatui::style::Color,
    pub card: ratatui::style::Color,
    pub footer: ratatui::style::Color,
    pub border_focused: ratatui::style::Color,
    pub border_unfocused: ratatui::style::Color,
    pub selection: ratatui::style::Color,
    pub dim: ratatui::style::Color,
    pub accent_dashboard: ratatui::style::Color,
    pub accent_projects: ratatui::style::Color,
    pub accent_skills: ratatui::style::Color,
    pub accent_tokens: ratatui::style::Color,
    pub accent_settings: ratatui::style::Color,
}

impl Theme {
    pub const ALL: [Theme; 13] = [
        Theme::Midnight,
        Theme::Forest,
        Theme::Sunset,
        Theme::Mono,
        Theme::Tokyonight,
        Theme::Catppuccin,
        Theme::Dracula,
        Theme::Gruvbox,
        Theme::Nord,
        Theme::Solarized,
        Theme::RosePine,
        Theme::Kanagawa,
        Theme::Everforest,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }

    pub fn from_index(index: usize) -> Theme {
        Self::ALL[index % Self::ALL.len()]
    }

    pub fn cycle(self, delta: i32) -> Theme {
        let next = (self.index() as i32 + delta).rem_euclid(Self::ALL.len() as i32);
        Self::from_index(next as usize)
    }

    pub fn code(self) -> &'static str {
        match self {
            Theme::Midnight => "midnight",
            Theme::Forest => "forest",
            Theme::Sunset => "sunset",
            Theme::Mono => "mono",
            Theme::Tokyonight => "tokyonight",
            Theme::Catppuccin => "catppuccin",
            Theme::Dracula => "dracula",
            Theme::Gruvbox => "gruvbox",
            Theme::Nord => "nord",
            Theme::Solarized => "solarized",
            Theme::RosePine => "rosepine",
            Theme::Kanagawa => "kanagawa",
            Theme::Everforest => "everforest",
        }
    }

    pub fn from_code(code: &str) -> Theme {
        match code.to_lowercase().as_str() {
            "forest" => Theme::Forest,
            "sunset" => Theme::Sunset,
            "mono" => Theme::Mono,
            "tokyonight" => Theme::Tokyonight,
            "catppuccin" => Theme::Catppuccin,
            "dracula" => Theme::Dracula,
            "gruvbox" => Theme::Gruvbox,
            "nord" => Theme::Nord,
            "solarized" => Theme::Solarized,
            "rosepine" => Theme::RosePine,
            "kanagawa" => Theme::Kanagawa,
            "everforest" => Theme::Everforest,
            _ => Theme::Midnight,
        }
    }

    pub fn name(self, lang: Lang) -> &'static str {
        let s = lang.strings();
        match self {
            Theme::Midnight => s.theme_midnight,
            Theme::Forest => s.theme_forest,
            Theme::Sunset => s.theme_sunset,
            Theme::Mono => s.theme_mono,
            // Proper names, same in every language.
            Theme::Tokyonight => "Tokyonight",
            Theme::Catppuccin => "Catppuccin",
            Theme::Dracula => "Dracula",
            Theme::Gruvbox => "Gruvbox",
            Theme::Nord => "Nord",
            Theme::Solarized => "Solarized",
            Theme::RosePine => "Rosé Pine",
            Theme::Kanagawa => "Kanagawa",
            Theme::Everforest => "Everforest",
        }
    }

    pub fn palette(self) -> ThemePalette {
        use ratatui::style::Color;
        match self {
            Theme::Midnight => ThemePalette {
                panel: Color::Rgb(25, 25, 40),
                card: Color::Rgb(32, 32, 52),
                footer: Color::Rgb(30, 30, 46),
                border_focused: Color::Cyan,
                border_unfocused: Color::DarkGray,
                selection: Color::Rgb(38, 79, 120),
                dim: Color::Rgb(140, 140, 160),
                accent_dashboard: Color::Cyan,
                accent_projects: Color::Rgb(96, 165, 250),
                accent_skills: Color::Rgb(192, 132, 252),
                accent_tokens: Color::Rgb(250, 204, 21),
                accent_settings: Color::Rgb(148, 163, 184),
            },
            Theme::Forest => ThemePalette {
                panel: Color::Rgb(18, 32, 26),
                card: Color::Rgb(24, 44, 36),
                footer: Color::Rgb(20, 38, 30),
                border_focused: Color::Rgb(74, 222, 128),
                border_unfocused: Color::Rgb(70, 85, 75),
                selection: Color::Rgb(21, 101, 72),
                dim: Color::Rgb(140, 170, 150),
                accent_dashboard: Color::Rgb(74, 222, 128),
                accent_projects: Color::Rgb(45, 212, 191),
                accent_skills: Color::Rgb(250, 204, 21),
                accent_tokens: Color::Rgb(251, 146, 60),
                accent_settings: Color::Rgb(163, 230, 53),
            },
            Theme::Sunset => ThemePalette {
                panel: Color::Rgb(38, 24, 36),
                card: Color::Rgb(52, 32, 48),
                footer: Color::Rgb(44, 28, 44),
                border_focused: Color::Rgb(251, 146, 60),
                border_unfocused: Color::Rgb(100, 80, 95),
                selection: Color::Rgb(154, 52, 107),
                dim: Color::Rgb(175, 150, 165),
                accent_dashboard: Color::Rgb(251, 146, 60),
                accent_projects: Color::Rgb(244, 114, 182),
                accent_skills: Color::Rgb(167, 139, 250),
                accent_tokens: Color::Rgb(250, 204, 21),
                accent_settings: Color::Rgb(249, 168, 212),
            },
            Theme::Mono => ThemePalette {
                panel: Color::Rgb(18, 18, 18),
                card: Color::Rgb(28, 28, 28),
                footer: Color::Rgb(24, 24, 24),
                border_focused: Color::White,
                border_unfocused: Color::Rgb(110, 110, 110),
                selection: Color::Rgb(64, 64, 64),
                dim: Color::Rgb(150, 150, 150),
                accent_dashboard: Color::White,
                accent_projects: Color::Rgb(190, 190, 190),
                accent_skills: Color::Rgb(160, 160, 160),
                accent_tokens: Color::Rgb(220, 220, 220),
                accent_settings: Color::Rgb(200, 200, 200),
            },
            Theme::Tokyonight => ThemePalette {
                panel: Color::Rgb(26, 27, 38),
                card: Color::Rgb(36, 40, 59),
                footer: Color::Rgb(22, 22, 30),
                border_focused: Color::Rgb(122, 162, 247),
                border_unfocused: Color::Rgb(86, 95, 137),
                selection: Color::Rgb(65, 72, 104),
                dim: Color::Rgb(118, 124, 157),
                accent_dashboard: Color::Rgb(122, 162, 247),
                accent_projects: Color::Rgb(187, 154, 247),
                accent_skills: Color::Rgb(158, 206, 106),
                accent_tokens: Color::Rgb(224, 175, 104),
                accent_settings: Color::Rgb(125, 207, 255),
            },
            Theme::Catppuccin => ThemePalette {
                panel: Color::Rgb(30, 30, 46),
                card: Color::Rgb(49, 50, 68),
                footer: Color::Rgb(24, 24, 37),
                border_focused: Color::Rgb(137, 180, 250),
                border_unfocused: Color::Rgb(88, 91, 112),
                selection: Color::Rgb(69, 71, 90),
                dim: Color::Rgb(127, 132, 156),
                accent_dashboard: Color::Rgb(137, 180, 250),
                accent_projects: Color::Rgb(203, 166, 247),
                accent_skills: Color::Rgb(166, 227, 161),
                accent_tokens: Color::Rgb(249, 226, 175),
                accent_settings: Color::Rgb(148, 226, 213),
            },
            Theme::Dracula => ThemePalette {
                panel: Color::Rgb(40, 42, 54),
                card: Color::Rgb(68, 71, 90),
                footer: Color::Rgb(33, 34, 44),
                border_focused: Color::Rgb(189, 147, 249),
                border_unfocused: Color::Rgb(98, 114, 164),
                selection: Color::Rgb(68, 71, 90),
                dim: Color::Rgb(139, 144, 180),
                accent_dashboard: Color::Rgb(139, 233, 253),
                accent_projects: Color::Rgb(189, 147, 249),
                accent_skills: Color::Rgb(80, 250, 123),
                accent_tokens: Color::Rgb(255, 184, 108),
                accent_settings: Color::Rgb(255, 121, 198),
            },
            Theme::Gruvbox => ThemePalette {
                panel: Color::Rgb(40, 40, 40),
                card: Color::Rgb(60, 56, 54),
                footer: Color::Rgb(29, 32, 33),
                border_focused: Color::Rgb(250, 189, 47),
                border_unfocused: Color::Rgb(146, 131, 116),
                selection: Color::Rgb(80, 73, 69),
                dim: Color::Rgb(168, 153, 132),
                accent_dashboard: Color::Rgb(250, 189, 47),
                accent_projects: Color::Rgb(131, 165, 152),
                accent_skills: Color::Rgb(184, 187, 38),
                accent_tokens: Color::Rgb(254, 128, 25),
                accent_settings: Color::Rgb(211, 134, 155),
            },
            Theme::Nord => ThemePalette {
                panel: Color::Rgb(46, 52, 64),
                card: Color::Rgb(59, 66, 82),
                footer: Color::Rgb(39, 44, 54),
                border_focused: Color::Rgb(136, 192, 208),
                border_unfocused: Color::Rgb(76, 86, 106),
                selection: Color::Rgb(67, 76, 94),
                dim: Color::Rgb(154, 165, 184),
                accent_dashboard: Color::Rgb(136, 192, 208),
                accent_projects: Color::Rgb(129, 161, 193),
                accent_skills: Color::Rgb(163, 190, 140),
                accent_tokens: Color::Rgb(235, 203, 139),
                accent_settings: Color::Rgb(180, 142, 173),
            },
            Theme::Solarized => ThemePalette {
                panel: Color::Rgb(0, 43, 54),
                card: Color::Rgb(7, 54, 66),
                footer: Color::Rgb(0, 33, 43),
                border_focused: Color::Rgb(38, 139, 210),
                border_unfocused: Color::Rgb(88, 110, 117),
                selection: Color::Rgb(10, 74, 92),
                dim: Color::Rgb(131, 148, 150),
                accent_dashboard: Color::Rgb(38, 139, 210),
                accent_projects: Color::Rgb(42, 161, 152),
                accent_skills: Color::Rgb(133, 153, 0),
                accent_tokens: Color::Rgb(181, 137, 0),
                accent_settings: Color::Rgb(211, 54, 130),
            },
            Theme::RosePine => ThemePalette {
                panel: Color::Rgb(25, 23, 36),
                card: Color::Rgb(31, 29, 46),
                footer: Color::Rgb(22, 20, 33),
                border_focused: Color::Rgb(235, 111, 146),
                border_unfocused: Color::Rgb(64, 61, 82),
                selection: Color::Rgb(42, 40, 62),
                dim: Color::Rgb(144, 140, 170),
                accent_dashboard: Color::Rgb(235, 111, 146),
                accent_projects: Color::Rgb(156, 207, 216),
                accent_skills: Color::Rgb(196, 167, 231),
                accent_tokens: Color::Rgb(246, 193, 119),
                accent_settings: Color::Rgb(235, 188, 186),
            },
            Theme::Kanagawa => ThemePalette {
                panel: Color::Rgb(31, 31, 40),
                card: Color::Rgb(39, 39, 50),
                footer: Color::Rgb(27, 27, 36),
                border_focused: Color::Rgb(223, 118, 135),
                border_unfocused: Color::Rgb(84, 84, 106),
                selection: Color::Rgb(45, 45, 64),
                dim: Color::Rgb(152, 151, 168),
                accent_dashboard: Color::Rgb(118, 171, 226),
                accent_projects: Color::Rgb(135, 175, 155),
                accent_settings: Color::Rgb(227, 176, 140),
                accent_tokens: Color::Rgb(224, 165, 109),
                accent_skills: Color::Rgb(181, 206, 168),
            },
            Theme::Everforest => ThemePalette {
                panel: Color::Rgb(35, 42, 46),
                card: Color::Rgb(43, 51, 55),
                footer: Color::Rgb(32, 38, 42),
                border_focused: Color::Rgb(165, 191, 152),
                border_unfocused: Color::Rgb(93, 105, 100),
                selection: Color::Rgb(51, 64, 56),
                dim: Color::Rgb(159, 175, 165),
                accent_dashboard: Color::Rgb(165, 191, 152),
                accent_projects: Color::Rgb(125, 207, 199),
                accent_skills: Color::Rgb(219, 188, 120),
                accent_tokens: Color::Rgb(240, 166, 131),
                accent_settings: Color::Rgb(211, 135, 112),
            },
        }
    }
}

/// Which column of the welcome screen has keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeFocus {
    Language,
    Theme,
}

/// All user-facing UI strings in one language. Templates use `{}` holes
/// filled in order by `tpl`.
pub struct Strings {
    pub menu_dashboard: &'static str,
    pub menu_projects: &'static str,
    pub menu_skills: &'static str,
    pub menu_tokens: &'static str,
    pub menu_settings: &'static str,
    pub configs_header: &'static str,
    pub none_detected: &'static str,
    pub mode_menu: &'static str,
    pub mode_content: &'static str,
    pub welcome_title: &'static str,
    pub welcome_subtitle: &'static str,
    pub welcome_language: &'static str,
    pub welcome_theme: &'static str,
    pub welcome_hint: &'static str,
    pub theme_midnight: &'static str,
    pub theme_forest: &'static str,
    pub theme_sunset: &'static str,
    pub theme_mono: &'static str,
    pub footer_quit: &'static str,
    pub footer_refresh: &'static str,
    pub footer_navigate: &'static str,
    pub footer_pane: &'static str,
    pub footer_scroll: &'static str,
    pub footer_period: &'static str,
    pub footer_help: &'static str,
    pub footer_confirm_cancel: &'static str,
    pub input_add_project: &'static str,
    pub input_skill_category: &'static str,
    pub dash_environment: &'static str,
    pub env_home: &'static str,
    pub env_workdir: &'static str,
    pub env_configdir: &'static str,
    pub env_system: &'static str,
    pub env_uptime: &'static str,
    pub dash_no_configs: &'static str,
    pub dash_global_local: &'static str,
    pub dash_projects_stats: &'static str,
    pub word_enabled: &'static str,
    pub dash_categories: &'static str,
    pub dash_tokens_none: &'static str,
    pub dash_tokens_total: &'static str,
    pub dash_today: &'static str,
    pub dash_busiest: &'static str,
    pub dash_top_models: &'static str,
    pub dash_ai_section: &'static str,
    pub dash_ai_line: &'static str,
    pub proj_path: &'static str,
    pub proj_markers: &'static str,
    pub proj_rules: &'static str,
    pub proj_memory: &'static str,
    pub proj_memory_create_hint: &'static str,
    pub proj_memory_stats: &'static str,
    pub word_found: &'static str,
    pub proj_quick_heading: &'static str,
    pub proj_tree_heading: &'static str,
    pub proj_empty: &'static str,
    pub skill_status_on: &'static str,
    pub skill_status_off: &'static str,
    pub skill_status_hint: &'static str,
    pub skill_creator: &'static str,
    pub skills_empty: &'static str,
    pub sum_package: &'static str,
    pub sum_stack: &'static str,
    pub sum_languages: &'static str,
    pub sum_entries: &'static str,
    pub sum_branch: &'static str,
    pub config_invalid_json: &'static str,
    pub tokens_day_title: &'static str,
    pub tokens_week_title: &'static str,
    pub tokens_month_title: &'static str,
    pub tokens_loading: &'static str,
    pub tokens_empty: &'static str,
    pub tokens_shown_total: &'static str,
    pub tokens_word: &'static str,
    pub tokens_breakdown: &'static str,
    pub tokens_sources_word: &'static str,
    pub tokens_sources_tpl: &'static str,
    pub col_day: &'static str,
    pub col_week: &'static str,
    pub col_month: &'static str,
    pub col_input: &'static str,
    pub col_output: &'static str,
    pub col_cache_read: &'static str,
    pub col_cache_write: &'static str,
    pub col_total: &'static str,
    pub tokens_last_weeks: &'static str,
    pub tokens_less: &'static str,
    pub tokens_more: &'static str,
    pub tokens_by_model: &'static str,
    pub tokens_no_model: &'static str,
    pub tokens_keys: &'static str,
    pub weekday_labels: [&'static str; 7],
    pub month_abbr: [&'static str; 12],
    pub settings_welcome: &'static str,
    pub settings_autoupdate: &'static str,
    pub input_create_skill: &'static str,
    pub settings_hint: &'static str,
    pub menu_recent: &'static str,
    pub settings_shortcuts: &'static str,
    pub recent_project: &'static str,
    pub recent_modified: &'static str,
    pub recent_size: &'static str,
    pub recent_just_now: &'static str,
    pub recent_minutes: &'static str,
    pub recent_hours: &'static str,
    pub recent_days: &'static str,
    pub recent_empty: &'static str,
    pub diff_no_changes: &'static str,
    pub diff_baseline_saved: &'static str,
    pub diff_too_large: &'static str,
    pub help_title: &'static str,
    pub help_text: &'static str,
    pub notice_removed: &'static str,
    pub notice_installed: &'static str,
    pub notice_created: &'static str,
    pub notice_memory_created: &'static str,
    pub notice_copied: &'static str,
    pub err_nothing_selected: &'static str,
    pub editor_prefix: &'static str,
    pub err_no_file_to_edit: &'static str,
    pub err_no_file_to_open: &'static str,
    pub empty_projects: &'static str,
    pub empty_skills: &'static str,
    pub err_empty_input: &'static str,
    pub err_path_not_found: &'static str,
    pub err_not_directory: &'static str,
    pub err_project_exists: &'static str,
    pub err_no_project: &'static str,
    pub err_no_skill: &'static str,
    pub err_ambiguous: &'static str,
    pub err_no_skill_in_category: &'static str,
}

const STRINGS_EN: Strings = Strings {
    menu_dashboard: "Dashboard",
    menu_projects: "Projects",
    menu_skills: "Skills",
    menu_tokens: "Tokens",
    menu_settings: "Settings",
    configs_header: "Configs",
    none_detected: "  (none detected)",
    mode_menu: "MENU",
    mode_content: "CONTENT",
    welcome_title: "Welcome to Contexa!",
    welcome_subtitle: "Choose your language and theme to get started.",
    welcome_language: "Language",
    welcome_theme: "Theme",
    welcome_hint: "Tab / ← → switch · ↑ ↓ choose · Enter start",
    theme_midnight: "Midnight",
    theme_forest: "Forest",
    theme_sunset: "Sunset",
    theme_mono: "Mono",
    footer_quit: "quit",
    footer_refresh: "refresh",
    footer_navigate: "navigate",
    footer_pane: "pane",
    footer_scroll: "scroll",
    footer_period: "period",
    footer_help: "help",
    footer_confirm_cancel: "(Enter confirm · Esc cancel)",
    input_add_project: "Add project path: ",
    input_skill_category: "Skill category/name",
    dash_environment: "ENVIRONMENT",
    env_home: "Home directory",
    env_workdir: "Working directory",
    env_configdir: "Config directory",
    env_system: "System",
    env_uptime: "Uptime",
    dash_no_configs: "  (none found — searched home, config dirs and this directory; press r to rescan)\n",
    dash_global_local: "({} global · {} local)",
    dash_projects_stats: "with rules: {} · with memory: {}",
    word_enabled: "enabled",
    dash_categories: "categories",
    dash_tokens_none: "TOKENS: open the Tokens section to load local usage\n\n",
    dash_tokens_total: "TOKENS (last 30 days): {} total ({} in / {} out / {} cache)\n",
    dash_today: "Today",
    dash_busiest: "Busiest day",
    dash_top_models: "Top models (30d)",
    dash_ai_section: "CONNECTING TO AI",
    dash_ai_line: "  contexa status --json · contexa tokens --json · ? — help in the app\n",
    proj_path: "Path",
    proj_markers: "Markers",
    proj_rules: "Rules",
    proj_memory: "Memory",
    proj_memory_create_hint: "press m to create",
    proj_memory_stats: "{} lines · {} headings",
    word_found: "found",
    proj_quick_heading: "--- quick summary (root + src/ only) ---",
    proj_tree_heading: "--- file tree (max depth 3) ---",
    proj_empty: "No projects found.\n\nSearched (up to 3 levels deep):\n  - current directory\n  - ~/Projects, ~/projects, ~/Desktop, ~/Documents, ~/dev, ~/src\n\nA directory is a project when it contains e.g. Cargo.toml, package.json, go.mod, rules.md or .git.\n\nTip: press a to add a directory manually.",
    skill_status_on: "enabled",
    skill_status_off: "disabled",
    skill_status_hint: "(Space toggles)",
    skill_creator: "Creator",
    skills_empty: "No local skills found.\n\nSearched skill directories:\n  - ~/.claude/skills, ~/.config/opencode/skills\n  - ~/.codex/skills, ~/.gemini/skills, ~/.agents/skills\n  - ./.claude/skills, ./.opencode/skills, ./skills\n\nA skill is a directory with SKILL.md (or another .md / script) or a loose .md/.sh/.ps1/.py/.js/.ts file.\nTip: press i to install a bundled skill.",
    sum_package: "Package",
    sum_stack: "Stack",
    sum_languages: "Languages",
    sum_entries: "Entry points",
    sum_branch: "Git branch",
    config_invalid_json: "Invalid JSON — showing raw contents",
    tokens_day_title: " Tokens — by day ",
    tokens_week_title: " Tokens — by week ",
    tokens_month_title: " Tokens — by month ",
    tokens_loading: "Loading local token usage…",
    tokens_empty: "No local token usage found yet.\n\nSearched Claude Code (~/.claude/projects), Codex (~/.codex/sessions), OpenCode (local database) and Gemini CLI (~/.gemini/tmp) transcripts.\n\nUsage appears here after you run those tools locally. Press r to rescan.",
    tokens_shown_total: "Shown total",
    tokens_word: "tokens",
    tokens_breakdown: "({} in / {} out / {} cache)",
    tokens_sources_word: "Sources",
    tokens_sources_tpl: "{} · {} entries, {} files",
    col_day: "Day",
    col_week: "Week (Mon)",
    col_month: "Month",
    col_input: "Input",
    col_output: "Output",
    col_cache_read: "C.read",
    col_cache_write: "C.write",
    col_total: "Total",
    tokens_last_weeks: "Last 26 weeks:",
    tokens_less: "Less",
    tokens_more: "More",
    tokens_by_model: "By model / company (current period):",
    tokens_no_model: "No per-model data in local logs for this period.",
    tokens_keys: "Keys: d/w/m or Left/Right — day/week/month · PgUp/PgDn scroll · dates in UTC",
    weekday_labels: ["Mon   ", "Tue   ", "Wed   ", "Thu   ", "Fri   ", "Sat   ", "Sun   "],
    month_abbr: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    settings_welcome: "Show welcome screen again",
    settings_autoupdate: "Auto-update",
    input_create_skill: "New skill name: ",
    settings_hint: "↑↓ select · ←/→ change · Enter open welcome screen",
    menu_recent: "Recent",
    settings_shortcuts: "Shortcuts: 1-6 sections · ? help · Ctrl+R refresh · h/l pane",
    recent_project: "Project",
    recent_modified: "Modified",
    recent_size: "Size",
    recent_just_now: "just now",
    recent_minutes: "{} min ago",
    recent_hours: "{} h ago",
    recent_days: "{} d ago",
    recent_empty: "No recent file changes in projects (last 30 days).\n\nChanges appear here after AI tools or you modify files in a project. Press r to rescan.",
    diff_no_changes: "No changes since the saved snapshot (b — save current as baseline).",
    diff_baseline_saved: "Saved current content as the diff baseline",
    diff_too_large: "File too large for a line diff — showing raw content instead.",
    help_title: " Help — connecting Contexa to AI ",
    help_text: "CONNECTING CONTEXA WITH AI — SHORTCUT\n(space / PgDn scrolls · Esc, q or ? closes)\n\n1) AI drives Contexa from the terminal — CLI mode (JSON for agents):\n  contexa status --json          contexa tokens --period week --json\n  contexa configs --json         contexa projects --json\n  contexa skills --json          contexa skills catalog\n  contexa skill install ui/ui-review\n  contexa skill toggle ui-review --off\n  contexa project add <path>     contexa project remove <name|path>\n  contexa edit-config opencode   (with --json: only prints the file path)\n  Tip: add the folder with contexa.exe to PATH so the command works everywhere.\n\n2) You edit tool configs in Contexa:\n  e — opens the selected config in your editor ($VISUAL / $EDITOR / Notepad).\n  After saving, Contexa rescans the file (broken JSON is flagged).\n\n3) Skills ready for AI:\n  i — installs a bundled skill by category (ui, usage, code, debug, docs, git)\n  into ~/.claude/skills or ~/.config/opencode/skills; AI tools pick it up automatically.\n  Space toggles a skill on/off (remembered between runs).\n\n4) Projects:\n  a — add a directory, x — remove the selected project (saved in the registry).\n  Contexa shows rules.md / AGENTS.md and project memory — agents read the same files.\n\n5) Everything local: no network, no telemetry; token logs are read-only.\n\nFull tutorial: README.md, “Connecting Contexa to AI” section.",
    notice_removed: "Removed project {}",
    notice_installed: "Installed skill {}",
    notice_created: "Created skill {}",
    notice_memory_created: "Created memory file {}",
    notice_copied: "Copied: {}",
    err_nothing_selected: "Nothing selected here to copy or open",
    editor_prefix: "Editor",
    err_no_file_to_edit: "No file to edit here (select a config, skill, project file or recent file first)",
    err_no_file_to_open: "No file or folder to open here",
    empty_projects: "No projects found. Press r to rescan after adding one.",
    empty_skills: "No local skills found. Press r to rescan.",
    err_empty_input: "empty input",
    err_path_not_found: "{} ({})",
    err_not_directory: "not a directory: {}",
    err_project_exists: "project already on the list",
    err_no_project: "no project matching '{}'",
    err_no_skill: "no skill matching '{}'",
    err_ambiguous: "'{}' is ambiguous: {}",
    err_no_skill_in_category: "no skill '{}' in category '{}'",
};

const STRINGS_PL: Strings = Strings {
    menu_dashboard: "Dashboard",
    menu_projects: "Projekty",
    menu_skills: "Skills",
    menu_tokens: "Tokeny",
    menu_settings: "Ustawienia",
    configs_header: "Configi",
    none_detected: "  (nie wykryto)",
    mode_menu: "MENU",
    mode_content: "TREŚĆ",
    welcome_title: "Witaj w Contexa!",
    welcome_subtitle: "Wybierz język i motyw, aby zacząć.",
    welcome_language: "Język",
    welcome_theme: "Motyw",
    welcome_hint: "Tab / ← → przełącz · ↑ ↓ wybór · Enter rozpocznij",
    theme_midnight: "Północ",
    theme_forest: "Las",
    theme_sunset: "Zachód słońca",
    theme_mono: "Mono",
    footer_quit: "wyjście",
    footer_refresh: "odśwież",
    footer_navigate: "nawigacja",
    footer_pane: "panel",
    footer_scroll: "przewijanie",
    footer_period: "okres",
    footer_help: "pomoc",
    footer_confirm_cancel: "(Enter zatwierdź · Esc anuluj)",
    input_add_project: "Ścieżka projektu: ",
    input_skill_category: "Kategoria/nazwa skilla",
    dash_environment: "ŚRODOWISKO",
    env_home: "Katalog domowy",
    env_workdir: "Katalog roboczy",
    env_configdir: "Katalog configów",
    env_system: "System",
    env_uptime: "Czas działania",
    dash_no_configs: "  (brak — przeszukano katalog domowy, katalogi configów i bieżący katalog; naciśnij r)\n",
    dash_global_local: "({} globalnych · {} lokalnych)",
    dash_projects_stats: "z zasadami: {} · z pamięcią: {}",
    word_enabled: "włączonych",
    dash_categories: "kategorie",
    dash_tokens_none: "TOKENS: otwórz sekcję Tokens, aby wczytać lokalne zużycie\n\n",
    dash_tokens_total: "TOKENS (ostatnie 30 dni): {} tokenów ({} wej. / {} wyj. / {} cache)\n",
    dash_today: "Dzisiaj",
    dash_busiest: "Największe zużycie",
    dash_top_models: "Najpopularniejsze modele (30 dni)",
    dash_ai_section: "POŁĄCZENIE Z AI",
    dash_ai_line: "  contexa status --json · contexa tokens --json · ? — pomoc w aplikacji\n",
    proj_path: "Ścieżka",
    proj_markers: "Znaczniki",
    proj_rules: "Zasady",
    proj_memory: "Pamięć",
    proj_memory_create_hint: "naciśnij m, aby utworzyć",
    proj_memory_stats: "{} linii · {} nagłówków",
    word_found: "znaleziono",
    proj_quick_heading: "--- szybkie podsumowanie (katalog główny + src/) ---",
    proj_tree_heading: "--- drzewko plików (maks. głębokość 3) ---",
    proj_empty: "Brak projektów.\n\nPrzeszukano (do 3 poziomów w głąb):\n  - bieżący katalog\n  - ~/Projects, ~/projects, ~/Desktop, ~/Documents, ~/dev, ~/src\n\nKatalog jest projektem, gdy zawiera np. Cargo.toml, package.json, go.mod, rules.md lub .git.\n\nWskazówka: naciśnij a, aby dodać katalog ręcznie.",
    skill_status_on: "włączony",
    skill_status_off: "wyłączony",
    skill_status_hint: "(Spacja przełącza)",
    skill_creator: "Twórca",
    skills_empty: "Brak lokalnych skilli.\n\nPrzeszukano katalogi skilli:\n  - ~/.claude/skills, ~/.config/opencode/skills\n  - ~/.codex/skills, ~/.gemini/skills, ~/.agents/skills\n  - ./.claude/skills, ./.opencode/skills, ./skills\n\nSkill to katalog z plikiem SKILL.md (lub innym .md / skryptem) albo luźny plik .md/.sh/.ps1/.py/.js/.ts.\nWskazówka: naciśnij i, aby zainstalować gotowy skill.",
    sum_package: "Pakiet",
    sum_stack: "Stos",
    sum_languages: "Języki",
    sum_entries: "Wejścia",
    sum_branch: "Gałąź Git",
    config_invalid_json: "Nieprawidłowy JSON — pokazuję surową zawartość",
    tokens_day_title: " Tokens — wg dnia ",
    tokens_week_title: " Tokens — wg tygodnia ",
    tokens_month_title: " Tokens — wg miesiąca ",
    tokens_loading: "Wczytywanie lokalnego zużycia tokenów…",
    tokens_empty: "Brak lokalnego zużycia tokenów.\n\nPrzeszukano transkrypcje Claude Code (~/.claude/projects), Codex (~/.codex/sessions), OpenCode (lokalna baza) i Gemini CLI (~/.gemini/tmp).\n\nZużycie pojawi się tutaj po użyciu tych narzędzi lokalnie. Naciśnij r, aby przeskanować ponownie.",
    tokens_shown_total: "Suma (widoczne)",
    tokens_word: "tokenów",
    tokens_breakdown: "({} wej. / {} wyj. / {} cache)",
    tokens_sources_word: "Źródła",
    tokens_sources_tpl: "{} · {} zapisów, {} plików",
    col_day: "Dzień",
    col_week: "Tydzień (pon.)",
    col_month: "Miesiąc",
    col_input: "Wejście",
    col_output: "Wyjście",
    col_cache_read: "C.odczyt",
    col_cache_write: "C.zapis",
    col_total: "Razem",
    tokens_last_weeks: "Ostatnie 26 tygodni:",
    tokens_less: "Mniej",
    tokens_more: "Więcej",
    tokens_by_model: "Wg modelu / firmy (bieżący okres):",
    tokens_no_model: "Brak danych per model w lokalnych logach dla tego okresu.",
    tokens_keys: "Klawisze: d/w/m lub ←/→ — dzień/tydzień/miesiąc · PgUp/PgDn przewijanie · daty w UTC",
    weekday_labels: ["pon.  ", "wt.   ", "śr.   ", "czw.  ", "pt.   ", "sob.  ", "niedz "],
    month_abbr: ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"],
    settings_welcome: "Pokaż ekran powitalny ponownie",
    settings_autoupdate: "Auto-aktualizacje",
    input_create_skill: "Nazwa nowego skilla: ",
    settings_hint: "↑↓ wybór · ←/→ zmień · Enter otwórz ekran powitalny",
    menu_recent: "Ostatnie",
    settings_shortcuts: "Skróty: 1-6 sekcje · ? pomoc · Ctrl+R odśwież · h/l panel",
    recent_project: "Projekt",
    recent_modified: "Zmieniono",
    recent_size: "Rozmiar",
    recent_just_now: "przed chwilą",
    recent_minutes: "{} min temu",
    recent_hours: "{} godz. temu",
    recent_days: "{} dni temu",
    recent_empty: "Brak ostatnich zmian w plikach projektów (ostatnie 30 dni).\n\nZmiany pojawią się tutaj po tym, jak narzędzia AI lub Ty zmodyfikujecie pliki w projekcie. Naciśnij r, aby przeskanować ponownie.",
    diff_no_changes: "Brak zmian względem zapisanej migawki (b — zapisz bieżącą jako bazę).",
    diff_baseline_saved: "Zapisano bieżącą zawartość jako bazę diffu",
    diff_too_large: "Plik za duży na diff liniowy — pokazuję surową zawartość.",
    help_title: " Pomoc — jak połączyć Contexa z AI ",
    help_text: "POŁĄCZENIE CONTEKSTA Z AI — SKRÓT\n(space / PgDn przewija · Esc, q lub ? zamyka)\n\n1) AI steruje Contexą z terminala — tryb CLI (JSON dla agentów):\n  contexa status --json          contexa tokens --period week --json\n  contexa configs --json         contexa projects --json\n  contexa skills --json          contexa skills catalog\n  contexa skill install ui/ui-review\n  contexa skill toggle ui-review --off\n  contexa project add <ścieżka>  contexa project remove <nazwa|ścieżka>\n  contexa edit-config opencode   (z --json: tylko wypisuje ścieżkę pliku)\n  Wskazówka: dodaj folder z contexa.exe do PATH, aby polecenie działało wszędzie.\n\n2) Ty edytujesz configi narzędzi w Contexie:\n  e — otwiera wybrany config w edytorze ($VISUAL / $EDITOR / Notepad).\n  Po zapisaniu Contexa skanuje plik ponownie (błędny JSON jest oznaczany).\n\n3) Skille — gotowe do użycia przez AI:\n  i — instaluje skill z katalogu wg kategorii (ui, usage, code, debug, docs, git)\n  do ~/.claude/skills lub ~/.config/opencode/skills; narzędzia AI wykryją go same.\n  Spacja włącza/wyłącza skill (stan pamiętany między uruchomieniami).\n\n4) Projekty:\n  a — dodaje katalog, x — usuwa zaznaczony projekt (zapisane w rejestrze).\n  Contexa pokazuje rules.md / AGENTS.md i pamięć kontekstową projektu — agent przeczyta te same pliki.\n\n5) Wszystko lokalnie: bez sieci i telemetrii; logi tokenów są tylko odczytywane.\n\nPełny tutorial: README.md, sekcja „Połączenie Contexa z AI — tutorial”.",
    notice_removed: "Usunięto projekt {}",
    notice_installed: "Zainstalowano skill {}",
    notice_created: "Utworzono skill {}",
    notice_memory_created: "Utworzono plik pamięci {}",
    notice_copied: "Skopiowano: {}",
    err_nothing_selected: "Brak zaznaczenia do skopiowania lub otwarcia",
    editor_prefix: "Edytor",
    err_no_file_to_edit: "Brak pliku do edycji tutaj (najpierw zaznacz config, skill, plik projektu albo ostatnią zmianę)",
    err_no_file_to_open: "Brak pliku lub folderu do otwarcia tutaj",
    empty_projects: "Nie znaleziono projektów. Naciśnij r, aby przeskanować ponownie po dodaniu projektu.",
    empty_skills: "Nie znaleziono lokalnych skilli. Naciśnij r, aby przeskanować ponownie.",
    err_empty_input: "puste pole",
    err_path_not_found: "{} ({})",
    err_not_directory: "to nie jest katalog: {}",
    err_project_exists: "projekt jest już na liście",
    err_no_project: "brak projektu pasującego do '{}'",
    err_no_skill: "brak skilla pasującego do '{}'",
    err_ambiguous: "'{}' jest niejednoznaczne: {}",
    err_no_skill_in_category: "brak skilla '{}' w kategorii '{}'",
};

const STRINGS_ES: Strings = Strings {
    menu_dashboard: "Panel",
    menu_projects: "Proyectos",
    menu_skills: "Habilidades",
    menu_tokens: "Tokens",
    menu_settings: "Ajustes",
    configs_header: "Configs",
    none_detected: "  (ninguno detectado)",
    mode_menu: "MENÚ",
    mode_content: "CONTENIDO",
    welcome_title: "¡Bienvenido a Contexa!",
    welcome_subtitle: "Elige idioma y tema para empezar.",
    welcome_language: "Idioma",
    welcome_theme: "Tema",
    welcome_hint: "Tab / ← → cambiar · ↑ ↓ elegir · Enter empezar",
    theme_midnight: "Medianoche",
    theme_forest: "Bosque",
    theme_sunset: "Atardecer",
    theme_mono: "Monocromo",
    footer_quit: "salir",
    footer_refresh: "actualizar",
    footer_navigate: "navegar",
    footer_pane: "panel",
    footer_scroll: "desplazar",
    footer_period: "periodo",
    footer_help: "ayuda",
    footer_confirm_cancel: "(Enter confirmar · Esc cancelar)",
    input_add_project: "Ruta del proyecto: ",
    input_skill_category: "Categoría/nombre de la habilidad",
    dash_environment: "ENTORNO",
    env_home: "Carpeta principal",
    env_workdir: "Dir. de trabajo",
    env_configdir: "Carpeta config.",
    env_system: "Sistema",
    env_uptime: "Tiempo activo",
    dash_no_configs: "  (ninguno — se buscó en tu carpeta, carpetas de config y este directorio; pulsa r)\n",
    dash_global_local: "({} globales · {} locales)",
    dash_projects_stats: "con reglas: {} · con memoria: {}",
    word_enabled: "habilitados",
    dash_categories: "categorías",
    dash_tokens_none: "TOKENS: abre la sección Tokens para cargar el uso local\n\n",
    dash_tokens_total: "TOKENS (últimos 30 días): {} total ({} entrada / {} salida / {} caché)\n",
    dash_today: "Hoy",
    dash_busiest: "Día con más uso",
    dash_top_models: "Modelos principales (30 días)",
    dash_ai_section: "CONEXIÓN CON IA",
    dash_ai_line: "  contexa status --json · contexa tokens --json · ? — ayuda en la app\n",
    proj_path: "Ruta",
    proj_markers: "Marcadores",
    proj_rules: "Reglas",
    proj_memory: "Memoria",
    proj_memory_create_hint: "pulsa m para crear",
    proj_memory_stats: "{} líneas · {} encabezados",
    word_found: "encontrado",
    proj_quick_heading: "--- resumen rápido (raíz + src/) ---",
    proj_tree_heading: "--- árbol de archivos (máx. profundidad 3) ---",
    proj_empty: "No se encontraron proyectos.\n\nSe buscó (hasta 3 niveles):\n  - directorio actual\n  - ~/Projects, ~/projects, ~/Desktop, ~/Documents, ~/dev, ~/src\n\nUn directorio es un proyecto si contiene p. ej. Cargo.toml, package.json, go.mod, rules.md o .git.\n\nConsejo: pulsa a para añadir un directorio manualmente.",
    skill_status_on: "activada",
    skill_status_off: "desactivada",
    skill_status_hint: "(Espacio alterna)",
    skill_creator: "Creador",
    skills_empty: "No se encontraron habilidades locales.\n\nSe buscaron directorios de habilidades:\n  - ~/.claude/skills, ~/.config/opencode/skills\n  - ~/.codex/skills, ~/.gemini/skills, ~/.agents/skills\n  - ./.claude/skills, ./.opencode/skills, ./skills\n\nUna habilidad es una carpeta con SKILL.md (u otro .md / script) o un archivo suelto .md/.sh/.ps1/.py/.js/.ts.\nConsejo: pulsa i para instalar una habilidad del catálogo.",
    sum_package: "Paquete",
    sum_stack: "Stack",
    sum_languages: "Lenguajes",
    sum_entries: "Puntos de entrada",
    sum_branch: "Rama Git",
    config_invalid_json: "JSON no válido — mostrando contenido sin procesar",
    tokens_day_title: " Tokens — por día ",
    tokens_week_title: " Tokens — por semana ",
    tokens_month_title: " Tokens — por mes ",
    tokens_loading: "Cargando uso local de tokens…",
    tokens_empty: "Aún no hay uso local de tokens.\n\nSe buscaron transcripciones de Claude Code (~/.claude/projects), Codex (~/.codex/sessions), OpenCode (base local) y Gemini CLI (~/.gemini/tmp).\n\nEl uso aparece aquí tras usar esas herramientas localmente. Pulsa r para volver a escanear.",
    tokens_shown_total: "Total mostrado",
    tokens_word: "tokens",
    tokens_breakdown: "({} entrada / {} salida / {} caché)",
    tokens_sources_word: "Fuentes",
    tokens_sources_tpl: "{} · {} registros, {} archivos",
    col_day: "Día",
    col_week: "Semana (lun.)",
    col_month: "Mes",
    col_input: "Entrada",
    col_output: "Salida",
    col_cache_read: "C.lectura",
    col_cache_write: "C.escritura",
    col_total: "Total",
    tokens_last_weeks: "Últimas 26 semanas:",
    tokens_less: "Menos",
    tokens_more: "Más",
    tokens_by_model: "Por modelo / empresa (periodo actual):",
    tokens_no_model: "Sin datos por modelo en los registros locales para este periodo.",
    tokens_keys: "Teclas: d/w/m o ←/→ — día/semana/mes · PgUp/PgDn desplazar · fechas en UTC",
    weekday_labels: ["lun   ", "mar   ", "mié   ", "jue   ", "vie   ", "sáb   ", "dom   "],
    month_abbr: ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"],
    settings_welcome: "Mostrar pantalla de bienvenida otra vez",
    settings_autoupdate: "Actualización automática",
    input_create_skill: "Nombre de la nueva habilidad: ",
    settings_hint: "↑↓ elegir · ←/→ cambiar · Enter abrir bienvenida",
    menu_recent: "Recientes",
    settings_shortcuts: "Atajos: 1-6 secciones · ? ayuda · Ctrl+R actualizar · h/l panel",
    recent_project: "Proyecto",
    recent_modified: "Modificado",
    recent_size: "Tamaño",
    recent_just_now: "ahora mismo",
    recent_minutes: "hace {} min",
    recent_hours: "hace {} h",
    recent_days: "hace {} días",
    recent_empty: "Sin cambios recientes en archivos de proyectos (últimos 30 días).\n\nLos cambios aparecerán aquí tras modificar archivos con herramientas IA o tú. Pulsa r para volver a escanear.",
    diff_no_changes: "Sin cambios desde la instantánea guardada (b — guardar actual como base).",
    diff_baseline_saved: "Contenido actual guardado como base del diff",
    diff_too_large: "Archivo demasiado grande para un diff por líneas — se muestra el contenido sin procesar.",
    help_title: " Ayuda — conectar Contexa con IA ",
    help_text: "CONECTAR CONTEXA CON IA — RESUMEN\n(space / PgDn desplaza · Esc, q o ? cierra)\n\n1) La IA controla Contexa desde la terminal — modo CLI (JSON para agentes):\n  contexa status --json          contexa tokens --period week --json\n  contexa configs --json         contexa projects --json\n  contexa skills --json          contexa skills catalog\n  contexa skill install ui/ui-review\n  contexa skill toggle ui-review --off\n  contexa project add <ruta>     contexa project remove <nombre|ruta>\n  contexa edit-config opencode   (con --json: solo imprime la ruta del archivo)\n  Consejo: añade la carpeta con contexa.exe al PATH para usar el comando en todas partes.\n\n2) Editas los configs de las herramientas en Contexa:\n  e — abre el config seleccionado en tu editor ($VISUAL / $EDITOR / Bloc de notas).\n  Al guardar, Contexa vuelve a escanear el archivo (JSON roto queda marcado).\n\n3) Habilidades listas para la IA:\n  i — instala una habilidad del catálogo por categoría (ui, usage, code, debug, docs, git)\n  en ~/.claude/skills o ~/.config/opencode/skills; las herramientas IA la detectan solas.\n  Espacio activa/desactiva una habilidad (se recuerda entre sesiones).\n\n4) Proyectos:\n  a — añade un directorio, x — elimina el proyecto seleccionado (guardado en el registro).\n  Contexa muestra rules.md / AGENTS.md y la memoria del proyecto — el agente lee los mismos archivos.\n\n5) Todo local: sin red ni telemetría; los registros de tokens son de solo lectura.\n\nTutorial completo: README.md, sección «Conectar Contexa con IA».",
    notice_removed: "Proyecto eliminado {}",
    notice_installed: "Habilidad instalada {}",
    notice_created: "Habilidad creada {}",
    notice_memory_created: "Archivo de memoria creado {}",
    notice_copied: "Copiado: {}",
    err_nothing_selected: "Nada seleccionado para copiar o abrir",
    editor_prefix: "Editor",
    err_no_file_to_edit: "Sin archivo para editar aquí (selecciona primero un config, skill, archivo de proyecto o reciente)",
    err_no_file_to_open: "Sin archivo ni carpeta para abrir aquí",
    empty_projects: "No se encontraron proyectos. Pulsa r para volver a escanear tras añadir uno.",
    empty_skills: "No se encontraron habilidades locales. Pulsa r para volver a escanear.",
    err_empty_input: "campo vacío",
    err_path_not_found: "{} ({})",
    err_not_directory: "no es un directorio: {}",
    err_project_exists: "el proyecto ya está en la lista",
    err_no_project: "ningún proyecto coincide con '{}'",
    err_no_skill: "ninguna habilidad coincide con '{}'",
    err_ambiguous: "'{}' es ambiguo: {}",
    err_no_skill_in_category: "sin habilidad '{}' en la categoría '{}'",
};

const STRINGS_DE: Strings = Strings {
    menu_dashboard: "Dashboard",
    menu_projects: "Projekte",
    menu_skills: "Skills",
    menu_tokens: "Tokens",
    menu_settings: "Einstellungen",
    configs_header: "Configs",
    none_detected: "  (keine erkannt)",
    mode_menu: "MENÜ",
    mode_content: "INHALT",
    welcome_title: "Willkommen bei Contexa!",
    welcome_subtitle: "Wähle Sprache und Theme, um zu starten.",
    welcome_language: "Sprache",
    welcome_theme: "Theme",
    welcome_hint: "Tab / ← → wechseln · ↑ ↓ wählen · Enter starten",
    theme_midnight: "Mitternacht",
    theme_forest: "Wald",
    theme_sunset: "Sonnenuntergang",
    theme_mono: "Mono",
    footer_quit: "beenden",
    footer_refresh: "aktualisieren",
    footer_navigate: "navigieren",
    footer_pane: "Panel",
    footer_scroll: "scrollen",
    footer_period: "Zeitraum",
    footer_help: "Hilfe",
    footer_confirm_cancel: "(Enter bestätigen · Esc abbrechen)",
    input_add_project: "Projektpfad: ",
    input_skill_category: "Skill-Kategorie/Name",
    dash_environment: "UMGEBUNG",
    env_home: "Basisverzeichnis",
    env_workdir: "Arbeitsdir.",
    env_configdir: "Config-Verzeichnis",
    env_system: "System",
    env_uptime: "Laufzeit",
    dash_no_configs: "  (keine gefunden — Basis-, Config- und dieses Verzeichnis durchsucht; r drücken)\n",
    dash_global_local: "({} global · {} lokal)",
    dash_projects_stats: "mit Regeln: {} · mit Speicher: {}",
    word_enabled: "aktiviert",
    dash_categories: "Kategorien",
    dash_tokens_none: "TOKENS: Öffne den Bereich Tokens, um die lokale Nutzung zu laden\n\n",
    dash_tokens_total: "TOKENS (letzte 30 Tage): {} gesamt ({} ein / {} aus / {} Cache)\n",
    dash_today: "Heute",
    dash_busiest: "Verbrauchsreichster Tag",
    dash_top_models: "Top-Modelle (30 Tage)",
    dash_ai_section: "KI-ANBINDUNG",
    dash_ai_line: "  contexa status --json · contexa tokens --json · ? — Hilfe in der App\n",
    proj_path: "Pfad",
    proj_markers: "Marker",
    proj_rules: "Regeln",
    proj_memory: "Speicher",
    proj_memory_create_hint: "m zum Erstellen drücken",
    proj_memory_stats: "{} Zeilen · {} Überschriften",
    word_found: "gefunden",
    proj_quick_heading: "--- Kurzübersicht (Root + src/) ---",
    proj_tree_heading: "--- Dateibaum (max. Tiefe 3) ---",
    proj_empty: "Keine Projekte gefunden.\n\nDurchsucht (bis zu 3 Ebenen tief):\n  - aktuelles Verzeichnis\n  - ~/Projects, ~/projects, ~/Desktop, ~/Documents, ~/dev, ~/src\n\nEin Verzeichnis ist ein Projekt, wenn es z. B. Cargo.toml, package.json, go.mod, rules.md oder .git enthält.\n\nTipp: Drücke a, um ein Verzeichnis manuell hinzuzufügen.",
    skill_status_on: "aktiviert",
    skill_status_off: "deaktiviert",
    skill_status_hint: "(Leertaste umschalten)",
    skill_creator: "Autor",
    skills_empty: "Keine lokalen Skills gefunden.\n\nDurchsuchte Skill-Verzeichnisse:\n  - ~/.claude/skills, ~/.config/opencode/skills\n  - ~/.codex/skills, ~/.gemini/skills, ~/.agents/skills\n  - ./.claude/skills, ./.opencode/skills, ./skills\n\nEin Skill ist ein Ordner mit SKILL.md (oder anderem .md / Skript) oder eine lose .md/.sh/.ps1/.py/.js/.ts-Datei.\nTipp: Drücke i, um einen gebündelten Skill zu installieren.",
    sum_package: "Paket",
    sum_stack: "Stack",
    sum_languages: "Sprachen",
    sum_entries: "Einstiegspunkte",
    sum_branch: "Git-Branch",
    config_invalid_json: "Ungültiges JSON — Rohinhalt wird gezeigt",
    tokens_day_title: " Tokens — nach Tag ",
    tokens_week_title: " Tokens — nach Woche ",
    tokens_month_title: " Tokens — nach Monat ",
    tokens_loading: "Lade lokale Tokennutzung…",
    tokens_empty: "Noch keine lokale Tokennutzung.\n\nDurchsucht: Claude Code (~/.claude/projects), Codex (~/.codex/sessions), OpenCode (lokale DB) und Gemini CLI (~/.gemini/tmp) Transkripte.\n\nNutzung erscheint hier, nachdem du diese Tools lokal benutzt hast. Drücke r zum erneuten Scannen.",
    tokens_shown_total: "Angezeigte Summe",
    tokens_word: "Tokens",
    tokens_breakdown: "({} ein / {} aus / {} Cache)",
    tokens_sources_word: "Quellen",
    tokens_sources_tpl: "{} · {} Einträge, {} Dateien",
    col_day: "Tag",
    col_week: "Woche (Mo.)",
    col_month: "Monat",
    col_input: "Eingang",
    col_output: "Ausgang",
    col_cache_read: "C.gelesen",
    col_cache_write: "C.geschr.",
    col_total: "Gesamt",
    tokens_last_weeks: "Letzte 26 Wochen:",
    tokens_less: "Weniger",
    tokens_more: "Mehr",
    tokens_by_model: "Nach Modell / Firma (aktueller Zeitraum):",
    tokens_no_model: "Keine Modelldaten in lokalen Logs für diesen Zeitraum.",
    tokens_keys: "Tasten: d/w/m oder ←/→ — Tag/Woche/Monat · PgUp/PgDn scrollen · Daten in UTC",
    weekday_labels: ["Mo    ", "Di    ", "Mi    ", "Do    ", "Fr    ", "Sa    ", "So    "],
    month_abbr: ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"],
    settings_welcome: "Willkommensbildschirm erneut zeigen",
    settings_autoupdate: "Auto-Update",
    input_create_skill: "Name des neuen Skills: ",
    settings_hint: "↑↓ wählen · ←/→ ändern · Enter Willkommensbildschirm öffnen",
    menu_recent: "Zuletzt",
    settings_shortcuts: "Tasten: 1-6 Bereiche · ? Hilfe · Ctrl+R aktualisieren · h/l Panel",
    recent_project: "Projekt",
    recent_modified: "Geändert",
    recent_size: "Größe",
    recent_just_now: "gerade eben",
    recent_minutes: "vor {} Min.",
    recent_hours: "vor {} Std.",
    recent_days: "vor {} Tagen",
    recent_empty: "Keine aktuellen Dateänderungen in Projekten (letzte 30 Tage).\n\nÄnderungen erscheinen hier, nachdem KI-Tools oder du Dateien in einem Projekt geändert hast. Drücke r zum erneuten Scannen.",
    diff_no_changes: "Keine Änderungen seit dem gespeicherten Schnappschuss (b — aktuellen Stand speichern).",
    diff_baseline_saved: "Aktueller Inhalt als Diff-Basis gespeichert",
    diff_too_large: "Datei zu groß für einen Zeilen-Diff — Rohinhalt wird gezeigt.",
    
    help_title: " Hilfe — Contexa mit KI verbinden ",
    help_text: "CONTEXA MIT KI VERBINDEN — KURZANLEITUNG\n(space / PgDn scrollt · Esc, q oder ? schließt)\n\n1) KI steuert Contexa vom Terminal — CLI-Modus (JSON für Agenten):\n  contexa status --json          contexa tokens --period week --json\n  contexa configs --json         contexa projects --json\n  contexa skills --json          contexa skills catalog\n  contexa skill install ui/ui-review\n  contexa skill toggle ui-review --off\n  contexa project add <pfad>     contexa project remove <name|pfad>\n  contexa edit-config opencode   (mit --json: gibt nur den Dateipfad aus)\n  Tipp: Füge den Ordner mit contexa.exe zum PATH hinzu, damit der Befehl überall funktioniert.\n\n2) Du bearbeitest Tool-Configs in Contexa:\n  e — öffnet die gewählte Config in deinem Editor ($VISUAL / $EDITOR / Notepad).\n  Nach dem Speichern scannt Contexa die Datei erneut (kaputtes JSON wird markiert).\n\n3) Skills bereit für KI:\n  i — installiert einen gebündelten Skill nach Kategorie (ui, usage, code, debug, docs, git)\n  nach ~/.claude/skills oder ~/.config/opencode/skills; KI-Tools erkennen ihn automatisch.\n  Leertaste schaltet einen Skill ein/aus (zwischen Starts gespeichert).\n\n4) Projekte:\n  a — fügt ein Verzeichnis hinzu, x — entfernt das gewählte Projekt (in der Registry gespeichert).\n  Contexa zeigt rules.md / AGENTS.md und Projektspeicher — Agenten lesen dieselben Dateien.\n\n5) Alles lokal: kein Netzwerk, keine Telemetrie; Token-Logs werden nur gelesen.\n\nVollständige Anleitung: README.md, Abschnitt „Contexa mit KI verbinden“.",
    notice_removed: "Projekt entfernt: {}",
    notice_installed: "Skill installiert: {}",
    notice_created: "Skill erstellt: {}",
    notice_memory_created: "Speicherdatei erstellt: {}",
    notice_copied: "Kopiert: {}",
    err_nothing_selected: "Nichts zum Kopieren oder Öffnen ausgewählt",
    editor_prefix: "Editor",
    err_no_file_to_edit: "Keine Datei zum Bearbeiten hier (erst eine Config, einen Skill, eine Projektdatei oder eine aktuelle Datei auswählen)",
    err_no_file_to_open: "Keine Datei oder Ordner zum Öffnen hier",
    empty_projects: "Keine Projekte gefunden. Drücke r, um nach dem Hinzufügen erneut zu scannen.",
    empty_skills: "Keine lokalen Skills gefunden. Drücke r, um erneut zu scannen.",
    err_empty_input: "leeres Feld",
    err_path_not_found: "{} ({})",
    err_not_directory: "kein Verzeichnis: {}",
    err_project_exists: "Projekt ist bereits in der Liste",
    err_no_project: "kein Projekt passt zu '{}'",
    err_no_skill: "kein Skill passt zu '{}'",
    err_ambiguous: "'{}' ist mehrdeutig: {}",
    err_no_skill_in_category: "kein Skill '{}' in Kategorie '{}'",
};

const STRINGS_FR: Strings = Strings {
    menu_dashboard: "Tableau de bord",
    menu_projects: "Projets",
    menu_skills: "Compétences",
    menu_tokens: "Tokens",
    menu_settings: "Paramètres",
    configs_header: "Configs",
    none_detected: "  (aucun détecté)",
    mode_menu: "MENU",
    mode_content: "CONTENU",
    welcome_title: "Bienvenue dans Contexa !",
    welcome_subtitle: "Choisissez la langue et le thème pour commencer.",
    welcome_language: "Langue",
    welcome_theme: "Thème",
    welcome_hint: "Tab / ← → changer · ↑ ↓ choisir · Entrée démarrer",
    theme_midnight: "Minuit",
    theme_forest: "Forêt",
    theme_sunset: "Coucher de soleil",
    theme_mono: "Mono",
    footer_quit: "quitter",
    footer_refresh: "actualiser",
    footer_navigate: "naviguer",
    footer_pane: "panneau",
    footer_scroll: "défiler",
    footer_period: "période",
    footer_help: "aide",
    footer_confirm_cancel: "(Entrée confirmer · Échap annuler)",
    input_add_project: "Chemin du projet : ",
    input_skill_category: "Catégorie/nom du skill",
    dash_environment: "ENVIRONNEMENT",
    env_home: "Dossier personnel",
    env_workdir: "Dossier de travail",
    env_configdir: "Dossier de config.",
    env_system: "Système",
    env_uptime: "Durée de session",
    dash_no_configs: "  (aucun — dossiers personnel, de config et courant recherchés ; appuyez sur r)\n",
    dash_global_local: "({} globaux · {} locaux)",
    dash_projects_stats: "avec règles : {} · avec mémoire : {}",
    word_enabled: "activés",
    dash_categories: "catégories",
    dash_tokens_none: "TOKENS : ouvrez la section Tokens pour charger l’utilisation locale\n\n",
    dash_tokens_total: "TOKENS (30 derniers jours) : {} au total ({} en entrée / {} en sortie / {} cache)\n",
    dash_today: "Aujourd’hui",
    dash_busiest: "Jour le plus chargé",
    dash_top_models: "Meilleurs modèles (30 jours)",
    dash_ai_section: "LIAISON À L’IA",
    dash_ai_line: "  contexa status --json · contexa tokens --json · ? — aide dans l’application\n",
    proj_path: "Chemin",
    proj_markers: "Marqueurs",
    proj_rules: "Règles",
    proj_memory: "Mémoire",
    proj_memory_create_hint: "m pour créer",
    proj_memory_stats: "{} lignes · {} titres",
    word_found: "trouvé",
    proj_quick_heading: "--- résumé rapide (racine + src/) ---",
    proj_tree_heading: "--- arborescence (profondeur max. 3) ---",
    proj_empty: "Aucun projet trouvé.\n\nRecherchés (jusqu’à 3 niveaux) :\n  - répertoire courant\n  - ~/Projects, ~/projects, ~/Desktop, ~/Documents, ~/dev, ~/src\n\nUn répertoire est un projet s’il contient p. ex. Cargo.toml, package.json, go.mod, rules.md ou .git.\n\nAstuce : appuyez sur a pour ajouter un répertoire manuellement.",
    skill_status_on: "activée",
    skill_status_off: "désactivée",
    skill_status_hint: "(Espace pour basculer)",
    skill_creator: "Créateur",
    skills_empty: "Aucune compétence locale trouvée.\n\nRépertoires de compétences recherchés :\n  - ~/.claude/skills, ~/.config/opencode/skills\n  - ~/.codex/skills, ~/.gemini/skills, ~/.agents/skills\n  - ./.claude/skills, ./.opencode/skills, ./skills\n\nUne compétence est un dossier avec SKILL.md (ou un autre .md / script) ou un fichier libre .md/.sh/.ps1/.py/.js/.ts.\nAstuce : appuyez sur i pour installer une compétence du catalogue.",
    sum_package: "Paquet",
    sum_stack: "Stack",
    sum_languages: "Langages",
    sum_entries: "Points d’entrée",
    sum_branch: "Branche Git",
    config_invalid_json: "JSON invalide — contenu brut affiché",
    tokens_day_title: " Tokens — par jour ",
    tokens_week_title: " Tokens — par semaine ",
    tokens_month_title: " Tokens — par mois ",
    tokens_loading: "Chargement de l’utilisation locale des tokens…",
    tokens_empty: "Aucune utilisation locale de tokens.\n\nTranscriptions recherchées : Claude Code (~/.claude/projects), Codex (~/.codex/sessions), OpenCode (base locale) et Gemini CLI (~/.gemini/tmp).\n\nL’utilisation apparaîtra ici après usage local de ces outils. Appuyez sur r pour rescanner.",
    tokens_shown_total: "Total affiché",
    tokens_word: "tokens",
    tokens_breakdown: "({} en entrée / {} en sortie / {} cache)",
    tokens_sources_word: "Sources",
    tokens_sources_tpl: "{} · {} entrées, {} fichiers",
    col_day: "Jour",
    col_week: "Semaine (lun.)",
    col_month: "Mois",
    col_input: "Entrée",
    col_output: "Sortie",
    col_cache_read: "C.lu",
    col_cache_write: "C.écrit.",
    col_total: "Total",
    tokens_last_weeks: "26 dernières semaines :",
    tokens_less: "Moins",
    tokens_more: "Plus",
    tokens_by_model: "Par modèle / entreprise (période actuelle) :",
    tokens_no_model: "Pas de données par modèle dans les journaux locaux pour cette période.",
    tokens_keys: "Touches : d/w/m ou ←/→ — jour/semaine/mois · PgUp/PgDn défiler · dates en UTC",
    weekday_labels: ["lun.  ", "mar.  ", "mer.  ", "jeu.  ", "ven.  ", "sam.  ", "dim.  "],
    month_abbr: ["jan", "fév", "mar", "avr", "mai", "jun", "jui", "aoû", "sep", "oct", "nov", "déc"],
    settings_welcome: "Réafficher l’écran de bienvenue",
    settings_autoupdate: "Mise à jour automatique",
    input_create_skill: "Nom du nouveau skill : ",
    settings_hint: "↑↓ choisir · ←/→ changer · Entrée ouvrir l’accueil",
    menu_recent: "Récents",
    settings_shortcuts: "Raccourcis : 1-6 sections · ? aide · Ctrl+R actualiser · h/l panneau",
    recent_project: "Projet",
    recent_modified: "Modifié",
    recent_size: "Taille",
    recent_just_now: "à l’instant",
    recent_minutes: "il y a {} min",
    recent_hours: "il y a {} h",
    recent_days: "il y a {} j",
    recent_empty: "Aucune modification récente dans les fichiers de projets (30 derniers jours).\n\nLes modifications apparaîtront ici après que des outils IA ou vous aurez modifié des fichiers d’un projet. Appuyez sur r pour rescanner.",
    diff_no_changes: "Aucune modification depuis l’instantané enregistré (b — enregistrer l’actuel comme base).",
    diff_baseline_saved: "Contenu actuel enregistré comme base du diff",
    diff_too_large: "Fichier trop grand pour un diff par lignes — contenu brut affiché.",
    help_title: " Aide — connecter Contexa à l’IA ",
    help_text: "CONNECTER CONTEXA À L’IA — RACCOURCI\n(space / PgDn fait défiler · Échap, q ou ? ferme)\n\n1) L’IA pilote Contexa depuis le terminal — mode CLI (JSON pour les agents) :\n  contexa status --json          contexa tokens --period week --json\n  contexa configs --json         contexa projects --json\n  contexa skills --json          contexa skills catalog\n  contexa skill install ui/ui-review\n  contexa skill toggle ui-review --off\n  contexa project add <chemin>   contexa project remove <nom|chemin>\n  contexa edit-config opencode   (avec --json : affiche seulement le chemin du fichier)\n  Astuce : ajoutez le dossier contenant contexa.exe au PATH pour utiliser la commande partout.\n\n2) Vous modifiez les configs des outils dans Contexa :\n  e — ouvre le config sélectionné dans votre éditeur ($VISUAL / $EDITOR / Bloc-notes).\n  Après enregistrement, Contexa rescanne le fichier (JSON cassé signalé).\n\n3) Compétences prêtes pour l’IA :\n  i — installe une compétence du catalogue par catégorie (ui, usage, code, debug, docs, git)\n  dans ~/.claude/skills ou ~/.config/opencode/skills ; les outils IA la détecteront automatiquement.\n  Espace active/désactive une compétence (mémorisé entre les lancements).\n\n4) Projets :\n  a — ajoute un répertoire, x — supprime le projet sélectionné (enregistré dans le registre).\n  Contexa montre rules.md / AGENTS.md et la mémoire du projet — l’agent lit les mêmes fichiers.\n\n5) Tout en local : pas de réseau ni de télémétrie ; les journaux de tokens sont en lecture seule.\n\nTutoriel complet : README.md, section « Connecter Contexa à l’IA ».",
    notice_removed: "Projet supprimé : {}",
    notice_installed: "Compétence installée : {}",
    notice_created: "Compétence créée : {}",
    notice_memory_created: "Fichier mémoire créé : {}",
    notice_copied: "Copié : {}",
    err_nothing_selected: "Rien à copier ou ouvrir ici",
    editor_prefix: "Éditeur",
    err_no_file_to_edit: "Aucun fichier à modifier ici (sélectionnez d’abord un config, une compétence, un fichier du projet ou un fichier récent)",
    err_no_file_to_open: "Aucun fichier ni dossier à ouvrir ici",
    empty_projects: "Aucun projet trouvé. Appuyez sur r pour rescanner après en avoir ajouté un.",
    empty_skills: "Aucune compétence locale trouvée. Appuyez sur r pour rescanner.",
    err_empty_input: "champ vide",
    err_path_not_found: "{} ({})",
    err_not_directory: "ce n’est pas un répertoire : {}",
    err_project_exists: "le projet est déjà dans la liste",
    err_no_project: "aucun projet ne correspond à '{}'",
    err_no_skill: "aucun skill ne correspond à '{}'",
    err_ambiguous: "'{}' est ambigu : {}",
    err_no_skill_in_category: "aucun skill '{}' dans la catégorie '{}'",
};

pub struct App {
    pub scan: ScanResult,
    pub menu_items: Vec<MenuItem>,
    pub selected: usize,
    pub focus: Focus,
    pub should_quit: bool,
    /// Scroll offset of the Dashboard / config text pane.
    pub scroll: u16,
    /// Scroll offset of the project/skill detail pane.
    pub detail_scroll: u16,
    pub project_index: usize,
    pub skill_index: usize,
    /// Pre-rendered body for Dashboard and Config panes.
    pub body: String,
    /// Pre-rendered detail pane text for Projects and Skills.
    pub detail: String,
    skill_state: SkillState,
    /// Cached cheap project introspection, valid until the next rescan.
    project_summaries: HashMap<PathBuf, String>,
    project_trees: HashMap<PathBuf, Vec<TreeEntry>>,
    /// Token usage, loaded lazily on first visit to the Tokens pane.
    pub token_usage: Option<TokenUsageReport>,
    /// Background token-loading thread receiver (see `ensure_token_usage`).
    token_rx: Option<std::sync::mpsc::Receiver<TokenUsageReport>>,
    pub token_period: TokenPeriod,
    /// Active text prompt, if any (see `InputKind`).
    pub input_kind: Option<InputKind>,
    pub input_buffer: String,
    /// Caret position in `input_buffer`, counted in chars (0..=len).
    /// Arrows/Home/End move it; typing inserts at the caret.
    pub input_cursor: usize,
    pub input_error: Option<String>,
    /// One-line transient message shown in the footer (cleared on next key).
    pub notice: Option<String>,
    /// Config file waiting to be opened in an external editor.
    pending_edit: Option<PathBuf>,
    /// File/folder waiting to be launched with the OS default app (`o`).
    pending_open: Option<PathBuf>,
    /// Path text waiting to be copied to the clipboard (`c`).
    pending_copy: Option<String>,
    /// Project folder waiting to open a terminal in it (`T`).
    pending_terminal: Option<PathBuf>,
    /// Recently changed files, loaded lazily on first visit to Recent.
    pub recent_files: Option<Vec<RecentFile>>,
    pub recent_index: usize,
    /// Styled detail lines for the Projects pane (coloured file tree).
    pub detail_lines: Vec<Line<'static>>,
    /// Interactive file-tree browser state (Projects pane, `t` key).
    pub tree_mode: bool,
    pub tree_cursor: usize,
    tree_collapsed: HashSet<PathBuf>,
    tree_all: HashMap<PathBuf, Vec<TreeEntry>>,
    tree_root: Option<PathBuf>,
    /// User text overrides from `<config>/contexa/texts/<lang>.json`.
    overrides: BTreeMap<String, String>,
    /// Help overlay open (`?` key), with its own scroll offset.
    pub show_help: bool,
    pub help_scroll: u16,
    /// User-managed projects registry (added / removed).
    projects_state: ProjectsState,
    /// Process start, for the Dashboard uptime line.
    started: std::time::Instant,
    pub lang: Lang,
    pub theme: Theme,
    pub show_welcome: bool,
    pub welcome_focus: WelcomeFocus,
    pub welcome_lang_index: usize,
    pub welcome_theme_index: usize,
    pub settings_index: usize,
    pub auto_update: bool,
    pub update_available: Option<ReleaseInfo>,
    update_rx: Option<std::sync::mpsc::Receiver<Result<ReleaseInfo, String>>>,
    pending_install: Option<ReleaseInfo>,
    token_anim_start: Option<std::time::Instant>,
    /// Config pane shows the snapshot diff instead of raw content.
    pub config_diff_view: bool,
    /// Editor-style horizontal scrolling instead of wrapping.
    pub config_wrap: bool,
    pub config_hscroll: usize,
    pub config_diff_lines: Vec<Line<'static>>,
    /// Animation frame counter (welcome spinner), advanced by the event
    /// loop's timed ticks while the welcome screen is visible.
    pub anim_tick: u64,
    home: PathBuf,
    cwd: PathBuf,
}

impl App {
    pub fn new() -> Self {
        crate::scanner::ensure_contexa_control_skill(&home_dir());
        let mut scan = scan_all();
        let skill_state = load_skill_state();
        apply_skill_state(&mut scan.skills, &skill_state);
        let projects_state = load_projects_state();
        apply_projects_state(&mut scan, &projects_state);
        let (lang, theme, first_run, auto_update) = load_settings();
        let mut app = Self {
            scan,
            menu_items: Vec::new(),
            selected: 0,
            focus: Focus::Menu,
            should_quit: false,
            scroll: 0,
            detail_scroll: 0,
            project_index: 0,
            skill_index: 0,
            body: String::new(),
            detail: String::new(),
            skill_state,
            project_summaries: HashMap::new(),
            project_trees: HashMap::new(),
            token_usage: None,
            token_rx: None,
            token_period: TokenPeriod::Day,
            input_kind: None,
            input_buffer: String::new(),
            input_cursor: 0,
            input_error: None,
            notice: None,
            pending_edit: None,
            pending_open: None,
            pending_copy: None,
            pending_terminal: None,
            show_help: false,
            help_scroll: 0,
            projects_state,
            started: std::time::Instant::now(),
            lang,
            theme,
            show_welcome: first_run,
            welcome_focus: WelcomeFocus::Language,
            welcome_lang_index: lang.index(),
            welcome_theme_index: theme.index(),
            settings_index: 0,
            auto_update,
            update_available: None,
            update_rx: None,
            pending_install: None,
            token_anim_start: None,
            config_diff_view: false,
            config_wrap: false,
            config_hscroll: 0,
            config_diff_lines: Vec::new(),
            anim_tick: 0,
            recent_files: None,
            recent_index: 0,
            detail_lines: Vec::new(),
            tree_mode: false,
            tree_cursor: 0,
            tree_collapsed: HashSet::new(),
            tree_all: HashMap::new(),
            tree_root: None,
            overrides: load_text_overrides(lang),
            home: home_dir(),
            cwd: std::env::current_dir().unwrap_or_default(),
        };
        app.rebuild_menu();
        app.ensure_navigable();
        app.refresh_content();
        app
    }

    pub fn selected_item(&self) -> MenuItem {
        self.menu_items
            .get(self.selected)
            .copied()
            .unwrap_or(MenuItem::Dashboard)
    }

    fn rebuild_menu(&mut self) {
        let mut items = vec![
            MenuItem::Dashboard,
            MenuItem::Projects,
            MenuItem::Skills,
            MenuItem::Tokens,
            MenuItem::Settings,
            MenuItem::Recent,
            MenuItem::Spacer,
            MenuItem::ConfigsHeader,
        ];
        if self.scan.configs.is_empty() {
            items.push(MenuItem::NoConfigs);
        } else {
            for index in 0..self.scan.configs.len() {
                items.push(MenuItem::Config(index));
            }
        }
        self.menu_items = items;
        if self.selected >= self.menu_items.len() {
            self.selected = self.menu_items.len() - 1;
        }
    }

    fn ensure_navigable(&mut self) {
        if self.selected_item().is_navigable() {
            return;
        }
        for index in (0..self.selected).rev() {
            if self.menu_items[index].is_navigable() {
                self.selected = index;
                return;
            }
        }
        for index in (self.selected + 1)..self.menu_items.len() {
            if self.menu_items[index].is_navigable() {
                self.selected = index;
                return;
            }
        }
    }

    /// Stable identity of the selection, used to restore it after a rescan.
    fn selected_identity(&self) -> String {
        match self.selected_item() {
            MenuItem::Dashboard => "dashboard".to_string(),
            MenuItem::Projects => "projects".to_string(),
            MenuItem::Skills => "skills".to_string(),
            MenuItem::Tokens => "tokens".to_string(),
            MenuItem::Settings => "settings".to_string(),
            MenuItem::Recent => "recent".to_string(),
            MenuItem::Config(index) => self
                .scan
                .configs
                .get(index)
                .map(|config| format!("config:{}", config.path.display()))
                .unwrap_or_else(|| "dashboard".to_string()),
            MenuItem::Spacer => "spacer".to_string(),
            MenuItem::ConfigsHeader => "configs-header".to_string(),
            MenuItem::NoConfigs => "no-configs".to_string(),
        }
    }

    /// Rescan the disk. Selection is restored by identity when possible.
    pub fn refresh(&mut self) {
        let identity = self.selected_identity();
        let mut scan = scan_all();
        apply_skill_state(&mut scan.skills, &self.skill_state);
        apply_projects_state(&mut scan, &self.projects_state);
        self.scan = scan;
        self.rebuild_menu();

        if let Some(position) = self.menu_items.iter().position(|item| match item {
            MenuItem::Dashboard => identity == "dashboard",
            MenuItem::Projects => identity == "projects",
            MenuItem::Skills => identity == "skills",
            MenuItem::Tokens => identity == "tokens",
            MenuItem::Settings => identity == "settings",
            MenuItem::Recent => identity == "recent",
            MenuItem::Config(index) => {
                identity.starts_with("config:")
                    && self
                        .scan
                        .configs
                        .get(*index)
                        .map(|config| format!("config:{}", config.path.display()) == identity)
                        .unwrap_or(false)
            }
            MenuItem::Spacer | MenuItem::ConfigsHeader | MenuItem::NoConfigs => false,
        }) {
            self.selected = position;
        }
        self.ensure_navigable();
        self.clamp_indices();
        // Files may have changed on disk: drop cached introspection.
        self.project_summaries.clear();
        self.project_trees.clear();
        self.token_usage = None;
        self.recent_files = None;
        self.tree_all.clear();
        self.tree_collapsed.clear();
        self.tree_root = None;
        self.tree_mode = false;
        self.tree_cursor = 0;
        self.overrides = load_text_overrides(self.lang);
        self.scroll = 0;
        self.detail_scroll = 0;
        self.refresh_content();
    }

    fn clamp_indices(&mut self) {
        self.project_index = clamp_index(self.project_index, self.scan.projects.len());
        self.skill_index = clamp_index(self.skill_index, self.scan.skills.len());
        if let Some(files) = &self.recent_files {
            self.recent_index = clamp_index(self.recent_index, files.len());
        }
    }

    pub fn toggle_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Menu => Focus::Content,
            Focus::Content => Focus::Menu,
        };
    }

    pub fn nav_up(&mut self) {
        self.nav(-1);
    }

    pub fn nav_down(&mut self) {
        self.nav(1);
    }

    /// Highest useful body scroll (last line of the Dashboard/config body).
    /// The Tokens pane renders generated lines instead of `body` (which is
    /// empty there), so its count is estimated from the token rows:
    /// 3 header + 11 heatmap + 1 column header + day/week/month rows +
    /// blank + by-model title + up to 12 model rows + blank + keys line.
    fn max_body_scroll(&self) -> u16 {
        if self.selected_item() == MenuItem::Tokens {
            let rows = self.token_rows().len();
            let models = match self.token_model_rows().len() {
                0 => 1,
                count => count.min(12),
            };
            return u16::try_from(19 + rows + models).unwrap_or(u16::MAX);
        }
        line_count(&self.body)
    }

    /// Highest useful detail scroll (last line of the detail pane).
    fn max_detail_scroll(&self) -> u16 {
        if self.detail_lines.is_empty() {
            line_count(&self.detail)
        } else {
            u16::try_from(self.detail_lines.len()).unwrap_or(u16::MAX)
        }
    }

    fn nav(&mut self, delta: i32) {
        match self.focus {
            Focus::Menu => self.move_menu(delta),
            Focus::Content => match self.selected_item() {
                MenuItem::Projects => {
                    let len = self.scan.projects.len();
                    let next = self.nav_list(delta, self.project_index, len);
                    let changed = next != self.project_index;
                    self.project_index = next;
                    self.refresh_if_changed(changed);
                }
                MenuItem::Skills => {
                    let len = self.scan.skills.len();
                    let next = self.nav_list(delta, self.skill_index, len);
                    let changed = next != self.skill_index;
                    self.skill_index = next;
                    self.refresh_if_changed(changed);
                }
                MenuItem::Recent => {
                    let len = self.recent_files.as_ref().map(|f| f.len()).unwrap_or(0);
                    let next = self.nav_list(delta, self.recent_index, len);
                    let changed = next != self.recent_index;
                    self.recent_index = next;
                    self.refresh_if_changed(changed);
                }
                MenuItem::Settings => {
                    self.settings_index = step_index(self.settings_index, delta, 5);
                }
                _ => {
                    let max = self.max_body_scroll();
                    self.scroll = step_scroll(self.scroll, delta, max);
                }
            },
        }
    }

    /// Moves a content list selection by `delta`, returning the new
    /// index. When the selection is already at the boundary in that
    /// direction (or the list is empty), the arrow key scrolls the
    /// detail pane instead of doing nothing — previously Down on the
    /// last item was a dead end and the detail could only be scrolled
    /// with PgUp/PgDn.
    fn nav_list(&mut self, delta: i32, index: usize, len: usize) -> usize {
        let next = step_index(index, delta, len);
        if next != index {
            self.detail_scroll = 0;
        } else {
            let max = self.max_detail_scroll();
            self.detail_scroll = step_scroll(self.detail_scroll, delta, max);
        }
        next
    }

    /// Callers store the `nav_list` result into the index field first
    /// (refresh_content reads the fields), then call this to re-render
    /// the detail only when the selection actually changed.
    fn refresh_if_changed(&mut self, changed: bool) {
        if changed {
            self.refresh_content();
        }
    }

    fn move_menu(&mut self, delta: i32) {
        self.move_menu_steps(delta.signum(), delta.unsigned_abs());
    }

    /// Moves the sidebar selection by `steps` navigable items (skipping
    /// spacers/headers). Partial moves land on the last navigable item
    /// reached; when there is none (e.g. Down on the last section with
    /// only the non-navigable header below), the selection stays put.
    fn move_menu_steps(&mut self, direction: i32, steps: u32) {
        let len = self.menu_items.len();
        if len == 0 || steps == 0 {
            return;
        }
        let original = self.selected;
        let mut index = self.selected as i32;
        let mut target = original;
        let mut moved = 0u32;
        while moved < steps {
            let next = index + direction;
            if next < 0 || next as usize >= len {
                break;
            }
            index = next;
            if self.menu_items[index as usize].is_navigable() {
                moved += 1;
                target = index as usize;
            }
        }
        if target != original {
            self.selected = target;
            self.scroll = 0;
            self.detail_scroll = 0;
            self.refresh_content();
        }
    }

    /// Left arrow / `h`: context action in the content pane (cycle a
    /// setting, previous token period, scroll a config left); in panes
    /// without one, or in the menu, it moves focus back to the sidebar.
    pub fn nav_left(&mut self) {
        match self.focus {
            Focus::Menu => {}
            Focus::Content => match self.selected_item() {
                MenuItem::Settings => self.cycle_setting(-1),
                MenuItem::Tokens => self.cycle_token_period(-1),
                MenuItem::Config(_) => self.config_hscroll_by(-1),
                _ => self.focus = Focus::Menu,
            },
        }
    }

    /// Right arrow / `l`: enters the content pane from the menu; in the
    /// content pane it performs the section's rightward action (cycle a
    /// setting, next token period, scroll a config right, open the
    /// project tree browser).
    pub fn nav_right(&mut self) {
        match self.focus {
            Focus::Menu => self.focus = Focus::Content,
            Focus::Content => match self.selected_item() {
                MenuItem::Settings => self.cycle_setting(1),
                MenuItem::Tokens => self.cycle_token_period(1),
                MenuItem::Config(_) => self.config_hscroll_by(1),
                MenuItem::Projects => self.toggle_tree_mode(),
                _ => {}
            },
        }
    }

    fn config_hscroll_by(&mut self, delta: i32) {
        if delta > 0 {
            self.config_hscroll = self.config_hscroll.saturating_add(4);
        } else {
            self.config_hscroll = self.config_hscroll.saturating_sub(4);
        }
    }

    /// Enter key: from the menu it enters the content pane; in the
    /// content pane it activates the focused row (settings value,
    /// project tree, skill toggle).
    pub fn activate(&mut self) {
        if self.focus == Focus::Menu {
            self.focus = Focus::Content;
            return;
        }
        match self.selected_item() {
            MenuItem::Settings => self.activate_setting(),
            MenuItem::Projects => self.toggle_tree_mode(),
            MenuItem::Skills => self.toggle_skill(),
            _ => {}
        }
    }

    /// PgUp/PgDn, focus-aware: moves the menu or the list selection by
    /// page in menu/list panes (falling back to detail scrolling at the
    /// boundary), scrolls text panes, ends up on the first/last setting.
    /// `delta` is the signed page count (sign = direction).
    pub fn page_move(&mut self, delta: i32) {
        if self.focus == Focus::Menu {
            self.move_menu_steps(delta.signum(), delta.unsigned_abs());
            return;
        }
        match self.selected_item() {
            MenuItem::Projects => {
                let len = self.scan.projects.len();
                let next = self.nav_list(delta, self.project_index, len);
                let changed = next != self.project_index;
                self.project_index = next;
                self.refresh_if_changed(changed);
            }
            MenuItem::Skills => {
                let len = self.scan.skills.len();
                let next = self.nav_list(delta, self.skill_index, len);
                let changed = next != self.skill_index;
                self.skill_index = next;
                self.refresh_if_changed(changed);
            }
            MenuItem::Recent => {
                let len = self.recent_files.as_ref().map(|f| f.len()).unwrap_or(0);
                let next = self.nav_list(delta, self.recent_index, len);
                let changed = next != self.recent_index;
                self.recent_index = next;
                self.refresh_if_changed(changed);
            }
            MenuItem::Settings => {
                self.settings_index = if delta > 0 { 4 } else { 0 };
            }
            _ => {
                let max = self.max_body_scroll();
                self.scroll = step_scroll(self.scroll, delta, max);
            }
        }
    }

    /// Home / `g`: first menu item in menu focus, first list item or top
    /// of the detail in content focus, top of a text pane otherwise.
    pub fn go_top(&mut self) {
        if self.focus == Focus::Menu {
            if let Some(index) = self
                .menu_items
                .iter()
                .position(|item| item.is_navigable())
            {
                if index != self.selected {
                    self.selected = index;
                    self.scroll = 0;
                    self.detail_scroll = 0;
                    self.refresh_content();
                }
            }
            return;
        }
        match self.selected_item() {
            MenuItem::Projects if !self.scan.projects.is_empty() => {
                self.project_index = 0;
                self.detail_scroll = 0;
                self.refresh_content();
            }
            MenuItem::Skills if !self.scan.skills.is_empty() => {
                self.skill_index = 0;
                self.detail_scroll = 0;
                self.refresh_content();
            }
            MenuItem::Recent
                if self
                    .recent_files
                    .as_ref()
                    .map(|f| !f.is_empty())
                    .unwrap_or(false) =>
            {
                self.recent_index = 0;
                self.detail_scroll = 0;
                self.refresh_content();
            }
            MenuItem::Settings => self.settings_index = 0,
            MenuItem::Projects | MenuItem::Skills | MenuItem::Recent => {
                self.detail_scroll = 0;
            }
            _ => self.scroll = 0,
        }
    }

    /// End / `G`: mirror of `go_top` for the last item / bottom.
    pub fn go_bottom(&mut self) {
        if self.focus == Focus::Menu {
            if let Some(index) = self
                .menu_items
                .iter()
                .rposition(|item| item.is_navigable())
            {
                if index != self.selected {
                    self.selected = index;
                    self.scroll = 0;
                    self.detail_scroll = 0;
                    self.refresh_content();
                }
            }
            return;
        }
        match self.selected_item() {
            MenuItem::Projects if !self.scan.projects.is_empty() => {
                self.project_index = self.scan.projects.len() - 1;
                self.detail_scroll = 0;
                self.refresh_content();
            }
            MenuItem::Skills if !self.scan.skills.is_empty() => {
                self.skill_index = self.scan.skills.len() - 1;
                self.detail_scroll = 0;
                self.refresh_content();
            }
            MenuItem::Recent => {
                if let Some(files) = &self.recent_files {
                    if !files.is_empty() {
                        self.recent_index = files.len() - 1;
                        self.detail_scroll = 0;
                        self.refresh_content();
                        return;
                    }
                }
                self.detail_scroll = self.max_detail_scroll();
            }
            MenuItem::Settings => self.settings_index = 4,
            MenuItem::Projects | MenuItem::Skills => {
                self.detail_scroll = self.max_detail_scroll();
            }
            _ => {
                let max = self.max_body_scroll();
                self.scroll = max;
            }
        }
    }

    /// Help-overlay scrolling, clamped to the help text length.
    pub fn help_scroll_by(&mut self, delta: i32) {
        let max = line_count(self.lang.strings().help_text);
        self.help_scroll = step_scroll(self.help_scroll, delta, max);
    }

    /// Enable/disable the currently highlighted skill. Persisted to
    /// `<config_dir>/contexa/skills.json` so the choice survives restarts.
    pub fn toggle_skill(&mut self) {
        if self.selected_item() != MenuItem::Skills {
            return;
        }
        let Some(skill) = self.scan.skills.get_mut(self.skill_index) else {
            return;
        };
        skill.enabled = !skill.enabled;
        let key = skill.path.to_string_lossy().into_owned();
        let enabled = skill.enabled;
        self.skill_state.insert(key, enabled);
        save_skill_state(&self.skill_state);
        self.refresh_content();
    }

    fn token_project_roots(&self) -> Vec<PathBuf> {
        self.scan
            .projects
            .iter()
            .map(|project| project.path.clone())
            .collect()
    }

    /// Starts loading local token usage **in the background** on first use
    /// (keeps startup fast — the OpenCode DB scan can take seconds);
    /// `poll_tokens` installs the result when the thread finishes.
    pub fn ensure_token_usage(&mut self) {
        if self.token_usage.is_some() || self.token_rx.is_some() {
            return;
        }
        let roots = self.token_project_roots();
        let home = self.home.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(load_token_usage(&home, &roots));
        });
        self.token_rx = Some(rx);
    }

    /// Loads token usage synchronously (CLI one-shot commands cannot wait
    /// for the next keypress to poll the background thread).
    pub fn ensure_token_usage_blocking(&mut self) {
        if self.token_usage.is_some() {
            return;
        }
        if let Some(rx) = self.token_rx.take() {
            if let Ok(report) = rx.recv() {
                self.token_usage = Some(report);
                return;
            }
        }
        let roots = self.token_project_roots();
        self.token_usage = Some(load_token_usage(&self.home, &roots));
    }

    /// True while the background token load is still running (the event
    /// loop ticks instead of blocking in `read()` so the result is picked
    /// up without waiting for a keypress).
    pub fn token_loading(&self) -> bool {
        self.token_rx.is_some()
    }

    /// Drains the background token load without blocking; called once per
    /// event-loop iteration alongside `poll_update`.
    pub fn poll_tokens(&mut self) {
        let Some(rx) = &self.token_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(report) => {
                self.token_rx = None;
                self.token_usage = Some(report);
                self.refresh_content();
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.token_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    pub fn token_report(&self) -> Option<&TokenUsageReport> {
        self.token_usage.as_ref()
    }

    pub fn set_token_period(&mut self, period: TokenPeriod) {
        if self.selected_item() == MenuItem::Tokens {
            self.token_period = period;
            self.scroll = 0;
            self.touch_token_animation();
        }
    }

    pub fn cycle_token_period(&mut self, delta: i32) {
        if self.selected_item() == MenuItem::Tokens {
            self.token_period = self.token_period.cycle(delta);
            self.scroll = 0;
            self.touch_token_animation();
        }
    }

    /// Aggregates daily usage into day/week/month buckets for the current
    /// period: chronological, trimmed to the most recent buckets with data.
    /// Weeks are ISO weeks (Monday first), labelled by their Monday date.
    pub fn token_rows(&self) -> Vec<TokenRow> {
        let Some(report) = &self.token_usage else {
            return Vec::new();
        };
        let mut grouped: BTreeMap<String, (String, TokenTotals)> = BTreeMap::new();
        for (day, totals) in &report.days {
            let Some(month) = day.get(..7) else {
                continue;
            };
            let (key, label) = match self.token_period {
                TokenPeriod::Day => (day.clone(), day.clone()),
                TokenPeriod::Month => (month.to_string(), month.to_string()),
                TokenPeriod::Week => {
                    let monday = monday_of_day(day);
                    (
                        monday.clone(),
                        format!("{monday} (W{:02})", iso_week_of(day)),
                    )
                }
            };
            grouped
                .entry(key)
                .or_insert_with(|| (label, TokenTotals::default()))
                .1
                .add(*totals);
        }
        let mut rows: Vec<TokenRow> = grouped
            .into_values()
            .map(|(label, totals)| TokenRow { label, totals })
            .collect();
        let keep = self.token_period.max_rows();
        if rows.len() > keep {
            rows.drain(..rows.len() - keep);
        }
        rows
    }

    // --- Text input (add project / install skill) ---------------------------

    fn begin_input(&mut self, kind: InputKind) {
        self.input_kind = Some(kind);
        self.input_buffer.clear();
        self.input_cursor = 0;
        self.input_error = None;
    }

    fn input_char_len(&self) -> usize {
        self.input_buffer.chars().count()
    }

    fn input_clamp_cursor(&mut self) {
        let len = self.input_char_len();
        if self.input_cursor > len {
            self.input_cursor = len;
        }
    }

    pub fn input_move_left(&mut self) {
        self.input_cursor = self.input_cursor.saturating_sub(1);
    }

    pub fn input_move_right(&mut self) {
        let len = self.input_char_len();
        if self.input_cursor < len {
            self.input_cursor += 1;
        }
    }

    pub fn input_home(&mut self) {
        self.input_cursor = 0;
    }

    pub fn input_end(&mut self) {
        self.input_cursor = self.input_char_len();
    }

    /// Deletes the char at the caret (Delete key).
    pub fn input_delete(&mut self) {
        self.input_clamp_cursor();
        let byte = self
            .input_buffer
            .char_indices()
            .nth(self.input_cursor)
            .map(|(index, _)| index);
        if let Some(byte) = byte {
            let next = self.input_buffer[byte..]
                .chars()
                .next()
                .map(|ch| byte + ch.len_utf8())
                .unwrap_or(byte);
            self.input_buffer.replace_range(byte..next, "");
            self.input_error = None;
        }
    }

    /// Clears the whole line (Ctrl+U).
    pub fn input_clear(&mut self) {
        self.input_buffer.clear();
        self.input_cursor = 0;
        self.input_error = None;
    }

    /// Deletes the word before the caret (Ctrl+W): trailing spaces first,
    /// then back to the previous space or path separator (`/` or `\`).
    pub fn input_delete_word_before(&mut self) {
        self.input_clamp_cursor();
        let before: Vec<char> = self.input_buffer.chars().take(self.input_cursor).collect();
        let mut keep = before.len();
        while keep > 0 && before[keep - 1] == ' ' {
            keep -= 1;
        }
        while keep > 0 && !matches!(before[keep - 1], ' ' | '/' | '\\') {
            keep -= 1;
        }
        let remaining: String = self
            .input_buffer
            .chars()
            .take(keep)
            .chain(self.input_buffer.chars().skip(self.input_cursor))
            .collect();
        self.input_buffer = remaining;
        self.input_cursor = keep;
        self.input_error = None;
    }

    pub fn input_active(&self) -> bool {
        self.input_kind.is_some()
    }

    pub fn begin_add_project(&mut self) {
        if self.selected_item() == MenuItem::Projects {
            self.begin_input(InputKind::AddProject);
        }
    }

    pub fn begin_create_skill(&mut self) {
        if self.selected_item() == MenuItem::Skills {
            self.begin_input(InputKind::CreateSkillName);
        }
    }

    pub fn begin_install_skill(&mut self) {
        if self.selected_item() == MenuItem::Skills {
            self.begin_input(InputKind::InstallSkillCategory);
        }
    }

    pub fn input_push_char(&mut self, ch: char) {
        if ch.is_control() {
            return;
        }
        self.input_clamp_cursor();
        let byte = self
            .input_buffer
            .char_indices()
            .nth(self.input_cursor)
            .map(|(index, _)| index)
            .unwrap_or(self.input_buffer.len());
        self.input_buffer.insert(byte, ch);
        self.input_cursor += 1;
        self.input_error = None;
    }

    pub fn input_backspace(&mut self) {
        self.input_clamp_cursor();
        if self.input_cursor == 0 {
            return;
        }
        self.input_cursor -= 1;
        self.input_delete();
    }

    pub fn cancel_input(&mut self) {
        self.input_kind = None;
        self.input_buffer.clear();
        self.input_cursor = 0;
        self.input_error = None;
    }

    pub fn input_label(&self) -> Option<String> {
        match &self.input_kind {
            None => None,
            Some(InputKind::AddProject) => {
                Some(self.lang.strings().input_add_project.to_string())
            }
            Some(InputKind::CreateSkillName) => {
                Some(self.lang.strings().input_create_skill.to_string())
            }
            Some(InputKind::InstallSkillCategory) => Some(format!(
                "{} [{}]: ",
                self.lang.strings().input_skill_category,
                skill_category_names().join(", ")
            )),
            Some(InputKind::InstallSkillName(category)) => Some(format!(
                "{category} skills [{}]: ",
                templates_in_category(category)
                    .iter()
                    .map(|t| t.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    pub fn submit_input(&mut self) {
        let Some(kind) = self.input_kind.clone() else {
            return;
        };
        let value = self.input_buffer.trim().to_string();
        if value.is_empty() {
            self.input_error = Some(self.lang.strings().err_empty_input.to_string());
            return;
        }
        let result: Result<(), String> = match &kind {
            InputKind::AddProject => self.add_project(&value).map(|_| ()),
            InputKind::InstallSkillCategory => {
                if let Some((category, name)) = value.split_once('/') {
                    if templates_in_category(category)
                        .iter()
                        .any(|t| t.name.eq_ignore_ascii_case(name))
                    {
                        self.install_skill_by_name(name).map(|_| ())
                    } else {
                        Err(tpl(
                            self.lang.strings().err_no_skill_in_category,
                            &[name.to_string(), category.to_string()],
                        ))
                    }
                } else if let Some(category) = skill_category_names()
                    .into_iter()
                    .find(|c| c.eq_ignore_ascii_case(&value))
                {
                    // Two-step flow: now ask for a template name.
                    self.input_kind = Some(InputKind::InstallSkillName(category.to_string()));
                    self.input_buffer.clear();
                    self.input_cursor = 0;
                    self.input_error = None;
                    return;
                } else {
                    self.install_skill_by_name(&value).map(|_| ())
                }
            }
            InputKind::InstallSkillName(_) => self.install_skill_by_name(&value).map(|_| ()),
            InputKind::CreateSkillName => self.create_skill_from_name(&value).map(|_| ()),
        };
        match result {
            Ok(()) => self.cancel_input(),
            Err(error) => self.input_error = Some(error),
        }
    }

    // --- Projects registry (add / remove) -----------------------------------

    pub fn add_project(&mut self, raw: &str) -> Result<PathBuf, String> {
        let expanded = expand_home(raw.trim(), &self.home);
        let canon = expanded
            .canonicalize()
            .map_err(|err| {
                tpl(
                    self.lang.strings().err_path_not_found,
                    &[expanded.display().to_string(), err.to_string()],
                )
            })?;
        if !canon.is_dir() {
            return Err(tpl(
                self.lang.strings().err_not_directory,
                &[canon.display().to_string()],
            ));
        }
        if self
            .scan
            .projects
            .iter()
            .any(|project| canonical_key(&project.path) == canon)
        {
            return Err(self.lang.strings().err_project_exists.to_string());
        }
        self.projects_state
            .removed
            .retain(|path| canonical_key(path) != canon);
        if !self
            .projects_state
            .added
            .iter()
            .any(|path| canonical_key(path) == canon)
        {
            self.projects_state.added.push(canon.clone());
        }
        save_projects_state(&self.projects_state);
        self.refresh();
        if let Some(index) = self
            .scan
            .projects
            .iter()
            .position(|project| canonical_key(&project.path) == canon)
        {
            self.project_index = index;
        }
        Ok(canon)
    }

    fn remove_project_path(&mut self, path: &Path) {
        let key = canonical_key(path);
        if self
            .projects_state
            .added
            .iter()
            .any(|added| canonical_key(added) == key)
        {
            self.projects_state
                .added
                .retain(|added| canonical_key(added) != key);
        } else if !self
            .projects_state
            .removed
            .iter()
            .any(|removed| canonical_key(removed) == key)
        {
            self.projects_state.removed.push(key);
        }
        save_projects_state(&self.projects_state);
        self.refresh();
    }

    pub fn remove_selected_project(&mut self) {
        if self.selected_item() != MenuItem::Projects {
            return;
        }
        let Some(project) = self.scan.projects.get(self.project_index).cloned() else {
            return;
        };
        self.remove_project_path(&project.path);
        self.notice = Some(tpl(
            self.lang.strings().notice_removed,
            std::slice::from_ref(&project.name),
        ));
    }

    pub fn remove_project_by_query(&mut self, query: &str) -> Result<PathBuf, String> {
        let expanded = expand_home(query.trim(), &self.home);
        let canon = expanded.canonicalize().ok();
        let found = self
            .scan
            .projects
            .iter()
            .find(|project| {
                canon
                    .as_ref()
                    .map(|c| canonical_key(&project.path) == *c)
                    .unwrap_or(false)
                    || project.name.eq_ignore_ascii_case(query.trim())
                    || project.path.to_string_lossy().eq_ignore_ascii_case(query.trim())
            })
            .cloned();
        let Some(project) = found else {
            return Err(tpl(
                self.lang.strings().err_no_project,
                &[query.to_string()],
            ));
        };
        let path = project.path.clone();
        self.remove_project_path(&path);
        Ok(path)
    }

    // --- Skills: enable/disable by name, quick install -----------------------

    fn find_skill_index(&self, name: &str) -> Result<usize, String> {
        let query = name.trim();
        if let Some(index) = self
            .scan
            .skills
            .iter()
            .position(|skill| skill.name.eq_ignore_ascii_case(query))
        {
            return Ok(index);
        }
        let lowered = query.to_lowercase();
        let matches: Vec<usize> = self
            .scan
            .skills
            .iter()
            .enumerate()
            .filter(|(_, skill)| skill.name.to_lowercase().contains(&lowered))
            .map(|(index, _)| index)
            .collect();
        match matches.len() {
            1 => Ok(matches[0]),
            0 => Err(tpl(self.lang.strings().err_no_skill, &[name.to_string()])),
            _ => Err(tpl(
                self.lang.strings().err_ambiguous,
                &[
                    name.to_string(),
                matches
                    .iter()
                    .map(|index| self.scan.skills[*index].name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                ],
            )),
        }
    }

    /// Sets a skill's enabled state by (partial) name; `None` toggles.
    /// Used by the CLI so AI agents can manage skills without the TUI.
    pub fn set_skill_enabled_by_name(
        &mut self,
        name: &str,
        enabled: Option<bool>,
    ) -> Result<SkillEntry, String> {
        let index = self.find_skill_index(name)?;
        let new_value = enabled.unwrap_or(!self.scan.skills[index].enabled);
        self.scan.skills[index].enabled = new_value;
        let key = self.scan.skills[index].path.to_string_lossy().into_owned();
        self.skill_state.insert(key, new_value);
        save_skill_state(&self.skill_state);
        self.refresh_content();
        Ok(self.scan.skills[index].clone())
    }

    /// Creates a brand-new skill from a typed name (slugified), selects it
    /// and queues its SKILL.md for editing in the external editor.
    pub fn create_skill_from_name(&mut self, name: &str) -> Result<PathBuf, String> {
        let slug = slugify_skill_name(name)?;
        let root = default_skill_root(&self.home);
        let dir = create_skill_file(
            &slug,
            "custom",
            "TODO: describe when to use this skill.",
            &root,
        )?;
        let file = dir.join("SKILL.md");
        self.refresh();
        if let Some(index) = self
            .scan
            .skills
            .iter()
            .position(|skill| skill.name.eq_ignore_ascii_case(&slug))
        {
            self.skill_index = index;
            self.detail_scroll = 0;
            self.refresh_content();
        }
        self.notice = Some(tpl(
            self.lang.strings().notice_created,
            std::slice::from_ref(&slug),
        ));
        self.pending_edit = Some(file.clone());
        Ok(file)
    }

    pub fn install_skill_by_name(&mut self, name: &str) -> Result<PathBuf, String> {
        let template = find_skill_template(name)?;
        let installed = install_skill_template(template, &default_skill_root(&self.home))?;
        self.refresh();
        if let Some(index) = self
            .scan
            .skills
            .iter()
            .position(|skill| skill.name.eq_ignore_ascii_case(template.name))
        {
            self.skill_index = index;
            self.detail_scroll = 0;
            self.refresh_content();
        }
        self.notice = Some(tpl(
            self.lang.strings().notice_installed,
            &[template.name.to_string()],
        ));
        Ok(installed)
    }

    // --- Config editing -------------------------------------------------------

    /// Queues the selected config file to be opened in an external editor;
    /// the event loop suspends the TUI, runs the editor, then resumes.
    pub fn request_edit(&mut self) {
        let target: Option<PathBuf> = match self.selected_item() {
            MenuItem::Config(index) => self
                .scan
                .configs
                .get(index)
                .map(|config| config.path.clone())
                .filter(|path| path.is_file()),
            MenuItem::Projects => {
                if self.tree_mode {
                    self.tree_selected_path()
                        .filter(|path| path.is_file())
                } else {
                    self.scan
                        .projects
                        .get(self.project_index)
                        .and_then(|project| {
                            project
                                .rules
                                .clone()
                                .or_else(|| project.context.clone())
                                .or_else(|| {
                                    project
                                        .markers
                                        .iter()
                                        .map(|marker| project.path.join(marker))
                                        .find(|candidate| candidate.is_file())
                                })
                        })
                        .filter(|path| path.is_file())
                }
            }
            MenuItem::Skills => self
                .scan
                .skills
                .get(self.skill_index)
                .map(|skill| skill.preview_path.clone())
                .filter(|path| path.is_file()),
            MenuItem::Recent => self
                .selected_recent()
                .map(|file| file.path.clone())
                .filter(|path| path.is_file()),
            _ => None,
        };
        match target {
            Some(path) => self.pending_edit = Some(path),
            // Pressing `e` where there is nothing to edit (Dashboard,
            // Tokens, Settings, a directory in the tree, a project
            // without rules/memory markers) used to silently do
            // nothing, which read as a broken editor. Say so.
            None => {
                self.notice = Some(self.lang.strings().err_no_file_to_edit.to_string());
            }
        }
    }

    pub fn take_edit_request(&mut self) -> Option<PathBuf> {
        self.pending_edit.take()
    }

    /// The path the `o`/`c` actions apply to: selected config or recent
    /// file, highlighted tree entry, project folder, or skill folder.
    fn action_target(&self) -> Option<PathBuf> {
        match self.selected_item() {
            MenuItem::Config(index) => {
                self.scan.configs.get(index).map(|config| config.path.clone())
            }
            MenuItem::Projects => {
                if self.tree_mode {
                    self.tree_selected_path()
                } else {
                    self.scan
                        .projects
                        .get(self.project_index)
                        .map(|project| project.path.clone())
                }
            }
            MenuItem::Skills => self
                .scan
                .skills
                .get(self.skill_index)
                .map(|skill| skill.path.clone()),
            MenuItem::Recent => self.selected_recent().map(|file| file.path.clone()),
            _ => None,
        }
    }

    /// Queues the current file/folder to be launched with the OS default
    /// application (`o` key).
    pub fn request_open(&mut self) {
        match self.action_target().filter(|path| path.exists()) {
            Some(path) => self.pending_open = Some(path),
            None => {
                self.notice = Some(self.lang.strings().err_no_file_to_open.to_string());
            }
        }
    }

    pub fn take_open_request(&mut self) -> Option<PathBuf> {
        self.pending_open.take()
    }

    /// Queues the current path text for the clipboard (`c` key).
    pub fn request_copy_path(&mut self) {
        match self.action_target() {
            Some(path) => self.pending_copy = Some(path.display().to_string()),
            None => {
                self.notice = Some(self.lang.strings().err_nothing_selected.to_string());
            }
        }
    }

    pub fn take_copy_request(&mut self) -> Option<String> {
        self.pending_copy.take()
    }

    /// Queues the current project folder (or the highlighted tree
    /// entry's folder) to open a terminal in it (`T` key, Projects only).
    pub fn request_terminal(&mut self) {
        let target = if self.selected_item() == MenuItem::Projects {
            if self.tree_mode {
                self.tree_selected_path().and_then(|path| {
                    if path.is_dir() {
                        Some(path)
                    } else {
                        path.parent().map(|parent| parent.to_path_buf())
                    }
                })
            } else {
                self.scan
                    .projects
                    .get(self.project_index)
                    .map(|project| project.path.clone())
            }
        } else {
            None
        };
        match target.filter(|path| path.is_dir()) {
            Some(path) => self.pending_terminal = Some(path),
            None => {
                self.notice = Some(self.lang.strings().err_nothing_selected.to_string());
            }
        }
    }

    pub fn take_terminal_request(&mut self) -> Option<PathBuf> {
        self.pending_terminal.take()
    }

    pub fn set_notice(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    /// Per-model totals over the currently selected period window
    /// (cutoff = start of its first bucket), busiest first.
    pub fn token_model_rows(&self) -> Vec<TokenModelRow> {
        let Some(report) = &self.token_usage else {
            return Vec::new();
        };
        let rows = self.token_rows();
        let Some(first) = rows.first() else {
            return Vec::new();
        };
        let cutoff = match self.token_period {
            TokenPeriod::Day => first.label.clone(),
            TokenPeriod::Week => first
                .label
                .get(..10)
                .unwrap_or(&first.label)
                .to_string(),
            TokenPeriod::Month => format!("{}-01", first.label),
        };
        let mut out: Vec<TokenModelRow> = report
            .model_days
            .iter()
            .filter_map(|(key, days)| {
                let mut totals = TokenTotals::default();
                for (day, day_totals) in days {
                    if day.as_str() >= cutoff.as_str() {
                        totals.add(*day_totals);
                    }
                }
                if totals.is_zero() {
                    return None;
                }
                let info = report.model_info.get(key);
                Some(TokenModelRow {
                    model: info
                        .map(|info| info.model.clone())
                        .unwrap_or_else(|| key.clone()),
                    company: info
                        .map(|info| info.company.clone())
                        .unwrap_or_else(|| "Unknown".to_string()),
                    provider: info
                        .map(|info| info.provider.clone())
                        .unwrap_or_default(),
                    tool: info.map(|info| info.tool.clone()).unwrap_or_default(),
                    totals,
                })
            })
            .collect();
        out.sort_by_key(|row| std::cmp::Reverse(row.totals.total()));
        out
    }

    /// GitHub-style contribution graph data: `weeks` columns (oldest first)
    /// of 7 daily totals (Mon..Sun), plus the Monday (epoch days) of the
    /// first column. Always the last 26 weeks including the current one.
    pub fn token_heatmap(&self) -> (Vec<Vec<TokenTotals>>, i64) {
        let end_monday = monday_days_of(today_days());
        let weeks = 26;
        let start_monday = end_monday - (weeks as i64 - 1) * 7;
        let empty: BTreeMap<String, TokenTotals> = BTreeMap::new();
        let days = self
            .token_usage
            .as_ref()
            .map(|report| &report.days)
            .unwrap_or(&empty);
        (heatmap_weeks(days, end_monday, weeks), start_monday)
    }

    // --- Welcome screen & settings -------------------------------------------

    fn save_settings(&self) {
        let path = settings_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let file = SettingsFile {
            lang: self.lang.code().to_string(),
            theme: self.theme.code().to_string(),
            auto_update: self.auto_update,
        };
        if let Ok(text) = serde_json::to_string_pretty(&file) {
            let _ = std::fs::write(&path, text);
        }
    }

    pub fn open_welcome(&mut self) {
        self.show_welcome = true;
        self.welcome_focus = WelcomeFocus::Language;
        self.welcome_lang_index = self.lang.index();
        self.welcome_theme_index = self.theme.index();
    }

    pub fn confirm_welcome(&mut self) {
        self.lang = Lang::from_index(self.welcome_lang_index);
        self.theme = Theme::from_index(self.welcome_theme_index);
        self.overrides = load_text_overrides(self.lang);
        self.show_welcome = false;
        self.save_settings();
        self.refresh_content();
    }

    pub fn welcome_move(&mut self, delta: i32) {
        match self.welcome_focus {
            WelcomeFocus::Language => {
                let len = Lang::ALL.len() as i32;
                self.welcome_lang_index =
                    (self.welcome_lang_index as i32 + delta).rem_euclid(len) as usize;
            }
            WelcomeFocus::Theme => {
                let len = Theme::ALL.len() as i32;
                self.welcome_theme_index =
                    (self.welcome_theme_index as i32 + delta).rem_euclid(len) as usize;
            }
        }
    }

    pub fn welcome_toggle_focus(&mut self) {
        self.welcome_focus = match self.welcome_focus {
            WelcomeFocus::Language => WelcomeFocus::Theme,
            WelcomeFocus::Theme => WelcomeFocus::Language,
        };
    }

    pub fn cycle_setting(&mut self, delta: i32) {
        if self.selected_item() != MenuItem::Settings {
            return;
        }
        match self.settings_index {
            0 => {
                self.lang = self.lang.cycle(delta);
                self.overrides = load_text_overrides(self.lang);
                self.save_settings();
                self.refresh_content();
            }
            1 => {
                self.theme = self.theme.cycle(delta);
                self.save_settings();
                self.refresh_content();
            }
            // Action rows react to either arrow direction (Enter too):
            // previously Left on these rows silently did nothing.
            2 => self.open_welcome(),
            3 => self.open_texts_editor(),
            4 => {
                self.auto_update = !self.auto_update;
                self.save_settings();
                if self.auto_update {
                    self.begin_update_check();
                }
            }
            _ => {}
        }
    }

    pub fn activate_setting(&mut self) {
        if self.selected_item() != MenuItem::Settings {
            return;
        }
        match self.settings_index {
            2 => self.open_welcome(),
            3 => self.open_texts_editor(),
            _ => self.cycle_setting(1),
        }
    }

    // --- Recent files, text overrides, section jumps -------------------------

    pub fn ensure_recent(&mut self) {
        if self.recent_files.is_none() {
            self.recent_files = Some(scan_recent_files(
                &self.scan.projects,
                &self.scan.configs,
                100,
            ));
        }
    }

    pub fn selected_recent(&self) -> Option<&RecentFile> {
        self.recent_files
            .as_ref()
            .and_then(|files| files.get(self.recent_index))
    }

    fn recent_detail_text(&self) -> String {
        let s = self.lang.strings();
        let Some(file) = self.selected_recent().cloned() else {
            return s.recent_empty.to_string();
        };
        let mut out = String::new();
        let name = file
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| file.path.display().to_string());
        out.push_str(&format!("{name}\n"));
        out.push_str(&format!("{}: {}\n", s.proj_path, file.path.display()));
        out.push_str(&format!("{}: {}\n", s.recent_project, file.project));
        out.push_str(&format!(
            "{}: {}\n",
            s.recent_modified,
            format_datetime_ms(file.modified_ms)
        ));
        out.push_str(&format!(
            "{}: {} B\n",
            s.recent_size,
            format_count(file.size)
        ));
        let too_big = std::fs::metadata(&file.path)
            .map(|m| m.len() > 256 * 1024)
            .unwrap_or(false);
        if too_big {
            out.push_str("\n…\n");
        } else {
            out.push_str(&format!("\n--- {} ---\n", file.path.display()));
            out.push_str(&read_preview(&file.path, 4096));
            out.push('\n');
        }
        out
    }

    /// Coloured detail lines for the Projects pane: the plain detail text
    /// with the file-tree section rendered as styled spans (dim guides,
    /// accent directory names, white file names).
    fn project_detail_lines(&mut self, plain: &str) -> Vec<Line<'static>> {
        let s = self.lang.strings();
        let pal = self.theme.palette();
        let Some(project) = self.scan.projects.get(self.project_index).cloned() else {
            return plain.lines().map(|l| Line::from(l.to_string())).collect();
        };
        let entries = self
            .project_trees
            .entry(project.path.clone())
            .or_insert_with(|| project_tree_entries(&project.path))
            .clone();

        let plain_lines: Vec<&str> = plain.lines().collect();
        let summary_pos = plain_lines
            .iter()
            .position(|line| line.contains(s.proj_quick_heading))
            .unwrap_or(plain_lines.len());
        let insert_at = plain_lines
            .iter()
            .enumerate()
            .skip(summary_pos + 1)
            .find(|(_, line)| line.starts_with("--- "))
            .map(|(index, _)| index)
            .unwrap_or(plain_lines.len());

        let mut lines: Vec<Line<'static>> = plain_lines[..insert_at]
            .iter()
            .map(|line| Line::from(line.to_string()))
            .collect();
        lines.push(Line::from(Span::styled(
            s.proj_tree_heading.to_string(),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        for entry in &entries {
            let name_style = if entry.name.starts_with('…') {
                Style::default()
                    .fg(pal.dim)
                    .add_modifier(Modifier::ITALIC)
            } else if entry.is_dir {
                Style::default()
                    .fg(pal.accent_projects)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(ratatui::style::Color::White)
            };
            lines.push(Line::from(vec![
                Span::styled(entry.prefix.clone(), Style::default().fg(pal.dim)),
                Span::styled(
                    format!("{}{}", entry.name, if entry.is_dir { "/" } else { "" }),
                    name_style,
                ),
            ]));
        }
        lines.extend(
            plain_lines[insert_at..]
                .iter()
                .map(|line| Line::from(line.to_string())),
        );
        lines
    }

    /// Jumps to the n-th navigable menu section (digit keys 1-6).
    pub fn jump_to_section(&mut self, n: usize) {
        let navigable: Vec<usize> = self
            .menu_items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.is_navigable())
            .map(|(index, _)| index)
            .collect();
        if let Some(&index) = navigable.get(n) {
            if index != self.selected {
                self.selected = index;
                self.scroll = 0;
                self.detail_scroll = 0;
                self.refresh_content();
            }
        }
    }

    /// User-overridden UI text for `key`, falling back to the builtin.
    pub fn txt(&self, key: &str, builtin: &str) -> String {
        self.overrides
            .get(key)
            .cloned()
            .unwrap_or_else(|| builtin.to_string())
    }

    pub fn overrides_count(&self) -> usize {
        self.overrides.len()
    }

    pub fn overrides_map(&self) -> &BTreeMap<String, String> {
        &self.overrides
    }

    pub fn texts_path(&self) -> PathBuf {
        texts_path_for(self.lang)
    }

    /// Opens the per-language text override file in the external editor
    /// (creating it with examples when missing).
    pub fn open_texts_editor(&mut self) {
        let path = texts_path_for(self.lang);
        if !path.is_file() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let s = self.lang.strings();
            let example = serde_json::json!({
                "menu_dashboard": s.menu_dashboard,
                "menu_settings": s.menu_settings,
                "welcome_title": s.welcome_title,
            });
            if let Ok(text) = serde_json::to_string_pretty(&example) {
                let _ = std::fs::write(&path, format!("{text}\n"));
            }
        }
        self.pending_edit = Some(path);
    }

    // --- Self-update -----------------------------------------------------------

    /// Starts a background release check (once), unless disabled in settings.
    pub fn begin_update_check(&mut self) {
        if self.auto_update && self.update_rx.is_none() && self.update_available.is_none() {
            self.update_rx = Some(crate::updater::spawn_check());
        }
    }

    /// Drains a finished background check without blocking; called once per
    /// event-loop iteration (not a busy poll — events drive the loop).
    pub fn poll_update(&mut self) {
        let Some(rx) = &self.update_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(info)) => {
                self.update_rx = None;
                if crate::updater::is_newer(crate::updater::current_version(), &info.version) {
                    let notice = match self.lang {
                        Lang::Pl => {
                            format!("Dostępna aktualizacja {} — naciśnij u", info.version)
                        }
                        _ => format!("Update {} available — press u", info.version),
                    };
                    self.update_available = Some(info);
                    self.notice = Some(notice);
                }
            }
            Ok(Err(_)) => {
                self.update_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.update_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    pub fn request_install(&mut self) {
        if let Some(info) = self.update_available.take() {
            self.pending_install = Some(info);
        }
    }

    pub fn take_install_request(&mut self) -> Option<ReleaseInfo> {
        self.pending_install.take()
    }

    // --- Config diff (snapshot baseline) & recent git diff --------------------

    /// `d` key: in Configs toggles the snapshot diff, in Tokens jumps to
    /// the day period.
    /// `w` key: in Tokens jumps to the week period, in Configs toggles
    /// between wrapped and horizontally-scrolled (editor) rendering.
    pub fn press_w(&mut self) {
        match self.selected_item() {
            MenuItem::Tokens => self.set_token_period(TokenPeriod::Week),
            MenuItem::Config(_) => {
                self.config_wrap = !self.config_wrap;
                if self.config_wrap {
                    self.config_hscroll = 0;
                }
            }
            _ => {}
        }
    }

    /// `m` key: in Tokens jumps to the month period (as before); in
    /// Projects creates the project memory file when missing
    /// (`.contexa/memory.md` skeleton) and opens it — or opens the
    /// existing memory file — in the external editor.
    pub fn press_m(&mut self) {
        match self.selected_item() {
            MenuItem::Tokens => self.set_token_period(TokenPeriod::Month),
            MenuItem::Projects => {
                let Some(project) = self.scan.projects.get(self.project_index).cloned() else {
                    return;
                };
                match crate::scanner::ensure_project_memory(&project.path) {
                    Ok((path, created)) => {
                        self.refresh();
                        if let Some(index) = self
                            .scan
                            .projects
                            .iter()
                            .position(|candidate| candidate.path == project.path)
                        {
                            self.project_index = index;
                        }
                        self.refresh_content();
                        self.pending_edit = Some(path.clone());
                        if created {
                            self.notice = Some(tpl(
                                self.lang.strings().notice_memory_created,
                                std::slice::from_ref(&path.display().to_string()),
                            ));
                        }
                    }
                    Err(error) => self.notice = Some(error),
                }
            }
            _ => {}
        }
    }

    pub fn press_d(&mut self) {
        match self.selected_item() {
            MenuItem::Config(_) => {
                self.config_diff_view = !self.config_diff_view;
                self.scroll = 0;
                self.refresh_content();
            }
            MenuItem::Tokens => self.set_token_period(TokenPeriod::Day),
            _ => {}
        }
    }

    /// `b` key: saves the current config content as the diff baseline.
    pub fn save_config_baseline(&mut self) {
        if let MenuItem::Config(index) = self.selected_item() {
            if let Some(config) = self.scan.configs.get(index).cloned() {
                let content = read_config(&config.path);
                let snap = snapshot_path_for(&config.path, &snapshots_dir());
                if save_snapshot(&snap, &content).is_ok() {
                    self.notice = Some(self.lang.strings().diff_baseline_saved.to_string());
                }
                self.refresh_content();
            }
        }
    }

    fn recent_detail_lines(&self) -> Vec<Line<'static>> {
        let plain = self.recent_detail_text();
        let mut lines: Vec<Line<'static>> = plain
            .lines()
            .map(|line| Line::from(line.to_string()))
            .collect();
        if let Some(file) = self.selected_recent().cloned() {
            let diff = self.git_diff_lines(&file);
            if !diff.is_empty() {
                lines.push(Line::raw(""));
                lines.push(Line::from(Span::styled(
                    "git diff",
                    Style::default().add_modifier(Modifier::BOLD),
                )));
                lines.extend(diff);
            }
        }
        lines
    }

    /// Coloured `git diff` for a recently changed file inside a git
    /// project (untracked files are shown as all-additions).
    fn git_diff_lines(&self, file: &RecentFile) -> Vec<Line<'static>> {
        let Some(project) = self
            .scan
            .projects
            .iter()
            .filter(|project| file.path.starts_with(&project.path))
            .max_by_key(|project| project.path.components().count())
            .cloned()
        else {
            return Vec::new();
        };
        let Ok(rel) = file.path.strip_prefix(&project.path) else {
            return Vec::new();
        };
        let rel_str = rel.to_string_lossy().into_owned();
        let run_git = |args: &[&str]| -> Option<String> {
            let output = std::process::Command::new("git")
                .arg("-C")
                .arg(&project.path)
                .args(args)
                .output()
                .ok()?;
            if !output.status.success() {
                return None;
            }
            Some(String::from_utf8_lossy(&output.stdout).into_owned())
        };

        let diff_text = run_git(&["diff", "--unified=3", "HEAD", "--", &rel_str])
            .unwrap_or_default();
        if diff_text.trim().is_empty() {
            let status = run_git(&["status", "--porcelain", "--", &rel_str])
                .unwrap_or_default();
            if !status.starts_with("??") {
                return Vec::new();
            }
            let content = read_preview(&file.path, 64 * 1024);
            return content
                .lines()
                .take(200)
                .map(|line| {
                    Line::from(Span::styled(
                        format!("+ {line}"),
                        Style::default().fg(Color::Green),
                    ))
                })
                .collect();
        }
        diff_text
            .lines()
            .take(400)
            .map(|line| {
                let style = if line.starts_with('+') && !line.starts_with("+++") {
                    Style::default().fg(Color::Green)
                } else if line.starts_with('-') && !line.starts_with("---") {
                    Style::default().fg(Color::Red)
                } else if line.starts_with("@@") {
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else if line.starts_with("diff --git") || line.starts_with("index ") {
                    Style::default().add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(self.theme.palette().dim)
                };
                Line::from(Span::styled(line.to_string(), style))
            })
            .collect()
    }

    fn touch_token_animation(&mut self) {
        self.token_anim_start = Some(std::time::Instant::now());
    }

    pub fn token_animating(&self) -> bool {
        self.token_anim_start
            .map(|start| start.elapsed() < std::time::Duration::from_millis(750))
            .unwrap_or(false)
    }

    /// Finishes the count-up immediately (used by screenshot generation).
    #[allow(dead_code)]
    pub fn settle_token_animation(&mut self) {
        self.token_anim_start = None;
    }

    /// Count-up progress (0..=1, ease-out cubic) for token numbers/bars.
    pub fn token_anim_factor(&self) -> f64 {
        match self.token_anim_start {
            None => 1.0,
            Some(start) => {
                let x = (start.elapsed().as_millis() as f64 / 700.0).min(1.0);
                1.0 - (1.0 - x).powi(3)
            }
        }
    }

    // --- Interactive file-tree browser (Projects pane) -----------------------

    pub fn toggle_tree_mode(&mut self) {
        if self.selected_item() == MenuItem::Projects {
            self.tree_mode = !self.tree_mode;
            if self.tree_mode {
                // The tree lives in the content pane; focus it so the
                // border/highlight reflect where the keys go, and build
                // the entry list now — otherwise the browser would draw
                // empty (nothing else calls refresh_content on the
                // keypress path).
                self.focus = Focus::Content;
                self.refresh_content();
            }
        }
    }

    pub fn tree_move(&mut self, delta: i32) {
        let len = self.visible_tree_entries().len();
        if len == 0 {
            self.tree_cursor = 0;
            return;
        }
        self.tree_cursor = step_index(self.tree_cursor, delta, len);
    }

    pub fn tree_toggle_expand(&mut self) {
        let Some(entry) = self.visible_tree_entries().get(self.tree_cursor).cloned() else {
            return;
        };
        if entry.is_dir && entry.has_children {
            if self.tree_collapsed.contains(&entry.path) {
                self.tree_collapsed.remove(&entry.path);
            } else {
                self.tree_collapsed.insert(entry.path.clone());
            }
            // Collapsing shrinks the visible list: keep the cursor valid.
            let len = self.visible_tree_entries().len();
            self.tree_cursor = clamp_index(self.tree_cursor, len);
        }
    }

    /// Right arrow in the tree: expands a collapsed directory, or moves
    /// into the first child of an expanded directory.
    pub fn tree_right(&mut self) {
        let visible = self.visible_tree_entries();
        let Some(entry) = visible.get(self.tree_cursor).cloned() else {
            return;
        };
        if entry.is_dir && entry.has_children {
            if entry.expanded {
                self.tree_cursor += 1; // first child is next in the flat list
            } else {
                self.tree_toggle_expand();
            }
        }
    }

    /// Left arrow in the tree: collapses an expanded directory, or jumps
    /// to the parent directory of the current entry.
    pub fn tree_left(&mut self) {
        let visible = self.visible_tree_entries();
        let Some(entry) = visible.get(self.tree_cursor).cloned() else {
            return;
        };
        if entry.is_dir && entry.has_children && entry.expanded {
            self.tree_toggle_expand();
            return;
        }
        if entry.depth > 1 {
            // Nearest preceding directory one level up.
            for (index, candidate) in visible.iter().enumerate().take(self.tree_cursor).rev() {
                if candidate.depth == entry.depth - 1 && candidate.is_dir {
                    self.tree_cursor = index;
                    return;
                }
            }
        }
    }

    pub fn tree_home(&mut self) {
        self.tree_cursor = 0;
    }

    pub fn tree_end(&mut self) {
        let len = self.visible_tree_entries().len();
        self.tree_cursor = len.saturating_sub(1);
    }

    pub fn tree_selected_path(&self) -> Option<PathBuf> {
        self.visible_tree_entries()
            .get(self.tree_cursor)
            .map(|entry| entry.path.clone())
    }

    /// Flat entries visible in the tree browser (collapsed subtrees
    /// omitted), derived from the cached deep entry list.
    pub fn visible_tree_entries(&self) -> Vec<VisibleTreeEntry> {
        let Some(project) = self.scan.projects.get(self.project_index) else {
            return Vec::new();
        };
        let Some(all) = self.tree_all.get(&project.path) else {
            return Vec::new();
        };
        // Parent paths present in the entry list, built once (this runs
        // on every tree keypress/redraw; the previous per-entry scan
        // over all entries was O(n²)).
        let parent_paths: HashSet<&Path> = all
            .iter()
            .filter_map(|entry| entry.path.parent())
            .collect();
        let mut visible = Vec::new();
        let mut skip_below: Option<usize> = None;
        for entry in all {
            if let Some(depth) = skip_below {
                if entry.depth > depth {
                    continue;
                }
                skip_below = None;
            }
            // A directory has visible children when some entry sits
            // directly below it (its path is another entry's parent).
            let has_children = entry.is_dir && parent_paths.contains(entry.path.as_path());
            let collapsed = self.tree_collapsed.contains(&entry.path);
            if entry.is_dir && has_children && collapsed {
                skip_below = Some(entry.depth);
            }
            visible.push(VisibleTreeEntry {
                path: entry.path.clone(),
                name: entry.name.clone(),
                is_dir: entry.is_dir,
                depth: entry.depth,
                has_children,
                expanded: has_children && !collapsed,
            });
        }
        visible
    }

    pub(crate) fn refresh_content(&mut self) {
        let s = self.lang.strings();
        self.clamp_indices();
        self.detail_lines.clear();
        if self.selected_item() == MenuItem::Tokens && !self.token_animating() {
            self.touch_token_animation();
        }
        self.body = match self.selected_item() {
            MenuItem::Dashboard => {
                self.ensure_token_usage();
                self.dashboard_text()
            }
            MenuItem::Config(index) => match self.scan.configs.get(index) {
                Some(config) => {
                    self.config_hscroll = 0;
                    let content = read_config(&config.path);
                    let snap_path = snapshot_path_for(&config.path, &snapshots_dir());
                    if load_snapshot(&snap_path).is_none() {
                        let _ = save_snapshot(&snap_path, &content);
                    }
                    if self.config_diff_view {
                        let baseline = load_snapshot(&snap_path).unwrap_or_default();
                        self.config_diff_lines = build_diff_lines(
                            &baseline,
                            &content,
                            &config.path.display().to_string(),
                            self.lang,
                            self.theme.palette(),
                        );
                    }
                    let warning =
                        if is_json_config(&config.path) && json_is_invalid(&config.path) {
                            format!(
                                "{}\n{}\n\n",
                                s.config_invalid_json,
                                "─".repeat(40)
                            )
                        } else {
                            String::new()
                        };
                    format!(
                        "{}\n{}\n\n{}{}",
                        config.path.display(),
                        "─".repeat(40),
                        warning,
                        content
                    )
                }
                None => String::new(),
            },
            MenuItem::Tokens => {
                self.ensure_token_usage();
                String::new()
            }
            MenuItem::Recent => {
                self.ensure_recent();
                String::new()
            }
            _ => String::new(),
        };
        self.detail = match self.selected_item() {
            MenuItem::Projects => {
                if self.tree_mode {
                    if let Some(project) = self.scan.projects.get(self.project_index).cloned() {
                        if self.tree_root.as_ref() != Some(&project.path) {
                            self.tree_root = Some(project.path.clone());
                            self.tree_collapsed.clear();
                            self.tree_cursor = 0;
                        }
                        self.tree_all
                            .entry(project.path.clone())
                            .or_insert_with(|| {
                                project_tree_entries_deep(&project.path, 6, 800)
                            });
                    }
                }
                let plain = self.project_detail_text();
                self.detail_lines = self.project_detail_lines(&plain);
                plain
            }
            MenuItem::Skills => self.skill_detail_text(),
            MenuItem::Recent => {
                self.ensure_recent();
                let plain = self.recent_detail_text();
                self.detail_lines = self.recent_detail_lines();
                plain
            }
            _ => String::new(),
        };
    }

    fn dashboard_text(&self) -> String {
        let s = self.lang.strings();
        let enabled_skills = self.scan.skills.iter().filter(|s| s.enabled).count();
        let mut out = String::new();
        out.push_str(&format!("{}\n", s.dash_environment));
        out.push_str(&format!("  {:<18}{}\n", s.env_home, self.home.display()));
        out.push_str(&format!("  {:<18}{}\n", s.env_workdir, self.cwd.display()));
        match dirs::config_dir() {
            Some(dir) => {
                out.push_str(&format!("  {:<18}{}\n", s.env_configdir, dir.display()))
            }
            None => out.push_str(&format!("  {:<18}—\n", s.env_configdir)),
        }
        out.push_str(&format!(
            "  {:<18}{}/{}\n",
            s.env_system,
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
        {
            let secs = self.started.elapsed().as_secs();
            out.push_str(&format!(
                "  {:<18}{:02}:{:02}:{:02}\n\n",
                s.env_uptime,
                secs / 3600,
                (secs / 60) % 60,
                secs % 60
            ));
        }

        out.push_str(&format!(
            "CONFIGS ({})  {}\n",
            self.scan.configs.len(),
            count_bar(self.scan.configs.len())
        ));
        if self.scan.configs.is_empty() {
            out.push_str(s.dash_no_configs);
        } else {
            let local_count = self.scan.configs.iter().filter(|c| c.local).count();
            out.push_str(&format!(
                "  {}\n",
                tpl(
                    s.dash_global_local,
                    &[
                        (self.scan.configs.len() - local_count).to_string(),
                        local_count.to_string()
                    ]
                )
            ));
            for config in &self.scan.configs {
                out.push_str(&format!(
                    "  [{}] {} — {}\n",
                    config.brand().monogram,
                    config.tool,
                    config.path.display()
                ));
            }
        }
        out.push('\n');

        out.push_str(&format!(
            "PROJECTS ({})  {}\n",
            self.scan.projects.len(),
            count_bar(self.scan.projects.len())
        ));
        out.push_str(&format!(
            "  {}\n",
            tpl(
                s.dash_projects_stats,
                &[
                    self.scan
                        .projects
                        .iter()
                        .filter(|p| p.rules.is_some())
                        .count()
                        .to_string(),
                    self.scan
                        .projects
                        .iter()
                        .filter(|p| p.context.is_some())
                        .count()
                        .to_string(),
                ]
            )
        ));
        for project in self.scan.projects.iter().take(20) {
            out.push_str(&format!("  - {} — {}\n", project.name, project.path.display()));
        }
        if self.scan.projects.len() > 20 {
            out.push_str(&format!(
                "  … and {} more\n",
                self.scan.projects.len() - 20
            ));
        }
        out.push('\n');

        out.push_str(&format!(
            "SKILLS ({}, {} {})  {}\n",
            self.scan.skills.len(),
            enabled_skills,
            s.word_enabled,
            proportion_bar(enabled_skills, self.scan.skills.len())
        ));
        {
            let mut categories: Vec<&str> = Vec::new();
            for skill in &self.scan.skills {
                if let Some(category) = &skill.category {
                    if !categories.contains(&category.as_str()) {
                        categories.push(category.as_str());
                    }
                }
            }
            if !categories.is_empty() {
                out.push_str(&format!("  {}: {}\n", s.dash_categories, categories.join(", ")));
            }
        }
        for skill in self.scan.skills.iter().take(20) {
            out.push_str(&format!(
                "  - {} [{}]\n",
                skill.name,
                if skill.enabled { "on" } else { "off" }
            ));
        }
        if self.scan.skills.len() > 20 {
            out.push_str(&format!(
                "  … and {} more\n",
                self.scan.skills.len() - 20
            ));
        }
        out.push('\n');
        match &self.token_usage {
            Some(report) => {
                let today = today_days();
                let cutoff = format_day(today - 29);
                let mut recent = TokenTotals::default();
                for (day, totals) in &report.days {
                    if day.as_str() >= cutoff.as_str() {
                        recent.add(*totals);
                    }
                }
                out.push_str(&tpl(
                    s.dash_tokens_total,
                    &[
                        format_count(recent.total()),
                        format_count(recent.input),
                        format_count(recent.output),
                        format_count(recent.cache_read + recent.cache_write),
                    ],
                ));
                if !recent.is_zero() {
                    let today_totals = report
                        .days
                        .get(&format_day(today))
                        .copied()
                        .unwrap_or_default();
                    out.push_str(&format!(
                        "  {}: {} {}\n",
                        s.dash_today,
                        format_count(today_totals.total()),
                        s.tokens_word
                    ));
                    if let Some((day, totals)) = report
                        .days
                        .iter()
                        .filter(|(day, _)| day.as_str() >= cutoff.as_str())
                        .max_by_key(|(_, totals)| (**totals).total())
                    {
                        out.push_str(&format!(
                            "  {}: {day} ({})\n",
                            s.dash_busiest,
                            format_count(totals.total())
                        ));
                    }
                    let mut models: Vec<(&String, TokenTotals)> = report
                        .model_days
                        .iter()
                        .filter_map(|(key, days)| {
                            let mut totals = TokenTotals::default();
                            for (day, day_totals) in days {
                                if day.as_str() >= cutoff.as_str() {
                                    totals.add(*day_totals);
                                }
                            }
                            if totals.is_zero() {
                                None
                            } else {
                                Some((key, totals))
                            }
                        })
                        .collect();
                    models.sort_by_key(|(_, totals)| std::cmp::Reverse(totals.total()));
                    if !models.is_empty() {
                        out.push_str(&format!("  {}:\n", s.dash_top_models));
                        for (key, totals) in models.iter().take(3) {
                            let (model, company, provider, tool) =
                                match report.model_info.get(*key) {
                                    Some(info) => (
                                        info.model.as_str(),
                                        info.company.as_str(),
                                        info.provider.as_str(),
                                        info.tool.as_str(),
                                    ),
                                    None => (key.as_str(), "Unknown", "", ""),
                                };
                            let icon = provider_icon_for(company, provider, model, tool);
                            out.push_str(&format!(
                                "    [{}] {model} ({company}) — {}\n",
                                icon.monogram,
                                format_count(totals.total())
                            ));
                        }
                    }
                }
                out.push('\n');
            }
            None => {
                out.push_str(s.dash_tokens_none)
            }
        }
        if let Some(info) = &self.update_available {
            let line = match self.lang {
                Lang::Pl => format!(
                    "DOSTĘPNA AKTUALIZACJA: v{} (u — zainstaluj)\n",
                    info.version
                ),
                _ => format!("UPDATE AVAILABLE: v{} (u — install)\n", info.version),
            };
            out.push_str(&line);
        }
        out.push_str(&format!("{}\n", s.dash_ai_section));
        out.push_str(s.dash_ai_line);
        out
    }

    fn project_detail_text(&mut self) -> String {
        let s = self.lang.strings();
        let Some(project) = self.scan.projects.get(self.project_index).cloned() else {
            return s.proj_empty.to_string();
        };

        // Cheap introspection: computed once per project, then served from
        // cache until the next rescan (`r` clears both caches).
        let summary = self
            .project_summaries
            .entry(project.path.clone())
            .or_insert_with(|| format_summary(&quick_project_summary(&project), self.lang))
            .clone();
        let mut out = String::new();
        out.push_str(&format!("{}\n", project.name));
        out.push_str(&format!("{}: {}\n", s.proj_path, project.path.display()));
        out.push_str(&format!(
            "{}: {}\n",
            s.proj_markers,
            if project.markers.is_empty() {
                "—".to_string()
            } else {
                project.markers.join(", ")
            }
        ));
        match &project.rules {
            Some(path) => out.push_str(&format!(
                "{}: {} ({})\n",
                s.proj_rules,
                path.display(),
                s.word_found
            )),
            None => out.push_str(&format!(
                "{}: — (rules.md / AGENTS.md / CLAUDE.md)\n",
                s.proj_rules
            )),
        }
        match &project.context {
            Some(path) => {
                let suffix = crate::scanner::project_memory_stats(path)
                    .map(|stats| {
                        format!(
                            " · {}",
                            tpl(
                                s.proj_memory_stats,
                                &[stats.lines.to_string(), stats.headings.to_string()],
                            )
                        )
                    })
                    .unwrap_or_default();
                out.push_str(&format!(
                    "{}: {} ({}{})\n\n",
                    s.proj_memory,
                    path.display(),
                    s.word_found,
                    suffix
                ))
            }
            None => out.push_str(&format!(
                "{}: — (memory.md / .contexa/memory.md · {})\n\n",
                s.proj_memory, s.proj_memory_create_hint
            )),
        }

        out.push_str(&format!("{}\n{summary}\n", s.proj_quick_heading));
        if let Some(rules) = &project.rules {
            out.push_str(&format!("--- {} ---\n", rules.display()));
            out.push_str(&read_preview(rules, 4096));
            out.push_str("\n\n");
        }
        if let Some(context) = &project.context {
            out.push_str(&format!("--- {} ---\n", context.display()));
            out.push_str(&read_preview(context, 4096));
            out.push('\n');
        }
        out
    }

    fn skill_detail_text(&self) -> String {
        let s = self.lang.strings();
        let Some(skill) = self.scan.skills.get(self.skill_index) else {
            return s.skills_empty.to_string();
        };

        let mut out = String::new();
        out.push_str(&format!("{}\n", skill.name));
        out.push_str(&format!(
            "Status: {} {}\n",
            if skill.enabled {
                s.skill_status_on
            } else {
                s.skill_status_off
            },
            s.skill_status_hint
        ));
        out.push_str(&format!(
            "{}: {}\n",
            s.skill_creator,
            skill.author.as_deref().unwrap_or("—")
        ));
        out.push_str(&format!(
            "\n--- {} ---\n",
            skill.preview_path.display()
        ));
        out.push_str(&read_preview(&skill.preview_path, 8192));
        out.push('\n');
        out
    }
}

fn format_summary(summary: &ProjectSummary, lang: Lang) -> String {
    let s = lang.strings();
    fn join_or_dash(items: &[String]) -> String {
        if items.is_empty() {
            "—".to_string()
        } else {
            items.join(", ")
        }
    }
    let languages = if summary.languages.is_empty() {
        "—".to_string()
    } else {
        summary
            .languages
            .iter()
            .map(|(label, count)| format!("{label} ({count})"))
            .collect::<Vec<_>>()
            .join(", ")
    };

    let mut lines: Vec<String> = Vec::new();
    if let Some(name) = &summary.package_name {
        lines.push(format!("{}: {name}", s.sum_package));
    }
    lines.push(format!("{}: {}", s.sum_stack, join_or_dash(&summary.stack)));
    lines.push(format!("{}: {languages}", s.sum_languages));
    lines.push(format!(
        "{}: {}",
        s.sum_entries,
        join_or_dash(&summary.entry_points)
    ));
    lines.push(format!(
        "{}: {}",
        s.sum_branch,
        summary.git_branch.as_deref().unwrap_or("—")
    ));
    lines.join("\n")
}

fn parse_day(day: &str) -> Option<(i64, u32, u32)> {
    let mut parts = day.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let dom: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&dom) {
        return None;
    }
    Some((year, month, dom))
}

fn format_day(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Monday of the week containing `days` (epoch day 0 was a Thursday).
fn monday_days_of(days: i64) -> i64 {
    days - ((days.rem_euclid(7) + 3) % 7)
}

fn monday_of_day(day: &str) -> String {
    parse_day(day)
        .map(|(y, m, d)| format_day(monday_days_of(days_from_civil(y, m as i64, d as i64))))
        .unwrap_or_else(|| day.to_string())
}

/// ISO-8601 week number of a `YYYY-MM-DD` day.
fn iso_week_of(day: &str) -> u32 {
    let Some((y, m, d)) = parse_day(day) else {
        return 0;
    };
    let monday = monday_days_of(days_from_civil(y, m as i64, d as i64));
    // The ISO year is the year of this week's Thursday; week 1 is the week
    // containing January 4th of that year.
    let iso_year = civil_from_days(monday + 3).0;
    let week1_monday = monday_days_of(days_from_civil(iso_year, 1, 4));
    (((monday - week1_monday) / 7) + 1).max(1) as u32
}

fn canonical_key(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn today_days() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_millis() / 86_400_000) as i64)
        .unwrap_or(0)
}

/// `███░░░░…` bar of width 20 with `filled` blocks.
fn count_bar(filled: usize) -> String {
    let filled = filled.min(20);
    "█".repeat(filled) + &"─".repeat(20 - filled)
}

fn proportion_bar(part: usize, total: usize) -> String {
    let filled = part
        .checked_mul(20)
        .and_then(|value| value.checked_div(total))
        .unwrap_or(0)
        .min(20);
    "█".repeat(filled) + &"─".repeat(20 - filled)
}

/// Contribution-graph grid: `weeks` columns (oldest first, ending with the
/// week of `end_monday`) of 7 daily totals indexed Mon..Sun.
fn heatmap_weeks(
    days: &BTreeMap<String, TokenTotals>,
    end_monday: i64,
    weeks: usize,
) -> Vec<Vec<TokenTotals>> {
    let start = end_monday - (weeks as i64 - 1) * 7;
    let mut grid = vec![vec![TokenTotals::default(); 7]; weeks];
    for (day, totals) in days {
        let Some((y, m, d)) = parse_day(day) else {
            continue;
        };
        let days_since = days_from_civil(y, m as i64, d as i64);
        if days_since < start || days_since > end_monday + 6 {
            continue;
        }
        let col = ((days_since - start) / 7) as usize;
        let row = (days_since - monday_days_of(days_since)) as usize;
        if let Some(cell) = grid.get_mut(col).and_then(|week| week.get_mut(row)) {
            *cell = *totals;
        }
    }
    grid
}

fn is_json_config(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("json") || ext.eq_ignore_ascii_case("jsonc"))
        .unwrap_or(false)
}

fn json_is_invalid(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if metadata.len() > 512 * 1024 {
        return false;
    }
    std::fs::read_to_string(path)
        .map(|text| serde_json::from_str::<serde_json::Value>(&text).is_err())
        .unwrap_or(false)
}

fn default_true() -> bool {
    true
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SettingsFile {
    lang: String,
    theme: String,
    #[serde(default = "default_true")]
    auto_update: bool,
}

fn settings_path() -> PathBuf {
    match dirs::config_dir() {
        Some(dir) => dir.join("contexa").join("settings.json"),
        None => home_dir().join(".contexa").join("settings.json"),
    }
}

fn load_settings() -> (Lang, Theme, bool, bool) {
    match std::fs::read_to_string(settings_path()) {
        Ok(text) => match serde_json::from_str::<SettingsFile>(&text) {
            Ok(file) => (
                Lang::from_code(&file.lang),
                Theme::from_code(&file.theme),
                false,
                file.auto_update,
            ),
            Err(_) => (Lang::En, Theme::Midnight, false, true),
        },
        Err(_) => (Lang::En, Theme::Midnight, true, true),
    }
}

/// Fills `{}` placeholders of a translation template in order.
pub fn tpl(template: &str, values: &[String]) -> String {
    let mut out = template.to_string();
    for value in values {
        if let Some(pos) = out.find("{}") {
            out.replace_range(pos..pos + 2, value);
        }
    }
    out
}

fn texts_path_for(lang: Lang) -> PathBuf {
    match dirs::config_dir() {
        Some(dir) => dir
            .join("contexa")
            .join("texts")
            .join(format!("{}.json", lang.code())),
        None => home_dir()
            .join(".contexa")
            .join("texts")
            .join(format!("{}.json", lang.code())),
    }
}

fn load_text_overrides(lang: Lang) -> BTreeMap<String, String> {
    match std::fs::read_to_string(texts_path_for(lang)) {
        Ok(text) => {
            serde_json::from_str::<BTreeMap<String, String>>(&text).unwrap_or_default()
        }
        Err(_) => BTreeMap::new(),
    }
}

fn format_datetime_ms(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let tod = ms.rem_euclid(86_400_000) / 1000;
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", tod / 3600, (tod / 60) % 60)
}

#[derive(Debug, Clone, PartialEq)]
enum DiffOp {
    Context { old: usize, new: usize, text: String },
    Removed { old: usize, text: String },
    Added { new: usize, text: String },
}

/// Line-based LCS diff. Callers must bound the input sizes first
/// (`build_diff_lines` refuses very large products).
fn line_diff(old: &[&str], new: &[&str]) -> Vec<DiffOp> {
    let (n, m) = (old.len(), new.len());
    // dp[i][j] = LCS length of old[i..] and new[j..]
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if old[i] == new[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut ops = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if old[i] == new[j] {
            ops.push(DiffOp::Context {
                old: i + 1,
                new: j + 1,
                text: old[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            ops.push(DiffOp::Removed {
                old: i + 1,
                text: old[i].to_string(),
            });
            i += 1;
        } else {
            ops.push(DiffOp::Added {
                new: j + 1,
                text: new[j].to_string(),
            });
            j += 1;
        }
    }
    while i < n {
        ops.push(DiffOp::Removed {
            old: i + 1,
            text: old[i].to_string(),
        });
        i += 1;
    }
    while j < m {
        ops.push(DiffOp::Added {
            new: j + 1,
            text: new[j].to_string(),
        });
        j += 1;
    }
    ops
}

/// Coloured unified-style diff lines (with old/new line numbers) of a
/// config snapshot baseline against its current content.
fn build_diff_lines(
    baseline: &str,
    current: &str,
    display_path: &str,
    lang: Lang,
    pal: ThemePalette,
) -> Vec<Line<'static>> {
    let s = lang.strings();
    let old_lines: Vec<&str> = baseline.lines().collect();
    let new_lines: Vec<&str> = current.lines().collect();
    if old_lines.len().saturating_mul(new_lines.len()) > 2_000_000 {
        return vec![
            Line::from(Span::styled(
                s.diff_too_large.to_string(),
                Style::default().fg(pal.dim),
            )),
            Line::from(Span::styled(
                display_path.to_string(),
                Style::default().fg(pal.dim),
            )),
        ];
    }
    let ops = line_diff(&old_lines, &new_lines);
    let added = ops.iter().filter(|op| matches!(op, DiffOp::Added { .. })).count();
    let removed = ops
        .iter()
        .filter(|op| matches!(op, DiffOp::Removed { .. }))
        .count();

    let mut lines = vec![
        Line::from(Span::styled(
            format!("--- {display_path} (snapshot)"),
            Style::default().fg(Color::Red),
        )),
        Line::from(Span::styled(
            format!("+++ {display_path} (+{added} −{removed})"),
            Style::default().fg(Color::Green),
        )),
    ];
    if added == 0 && removed == 0 {
        lines.push(Line::from(Span::styled(
            s.diff_no_changes.to_string(),
            Style::default().fg(pal.dim),
        )));
        return lines;
    }
    for op in &ops {
        lines.push(match op {
            DiffOp::Context { old, new, text } => Line::from(Span::styled(
                format!("{old:>4} {new:>4}   {text}"),
                Style::default().fg(pal.dim),
            )),
            DiffOp::Removed { old, text } => Line::from(Span::styled(
                format!("{old:>4}      - {text}"),
                Style::default().fg(Color::Red),
            )),
            DiffOp::Added { new, text } => Line::from(Span::styled(
                format!("     {new:>4} + {text}"),
                Style::default().fg(Color::Green),
            )),
        });
    }
    lines
}

fn clamp_index(index: usize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        index.min(len - 1)
    }
}

fn step_index(index: usize, delta: i32, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    if delta > 0 {
        index.saturating_add(delta as usize).min(len - 1)
    } else {
        index.saturating_sub(delta.unsigned_abs() as usize)
    }
}

/// Scroll offset moved by `delta` lines, clamped to `0..=max` so repeated
/// arrow presses can never scroll past the end of the content into a
/// blank void (the old unbounded scroll made panes look "stuck").
fn step_scroll(scroll: u16, delta: i32, max: u16) -> u16 {
    let moved = if delta > 0 {
        scroll.saturating_add(delta as u16)
    } else {
        scroll.saturating_sub(delta.unsigned_abs() as u16)
    };
    moved.min(max)
}

fn line_count(text: &str) -> u16 {
    u16::try_from(text.lines().count()).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::{ConfigEntry, SkillEntry};

    fn app_with_configs(count: usize) -> App {
        let mut app = App::new();
        app.scan.configs = (0..count)
            .map(|i| ConfigEntry {
                tool: format!("Tool{i}"),
                path: PathBuf::from(format!(r"C:\fake\config{i}.json")),
                local: false,
            })
            .collect();
        app.rebuild_menu();
        app.selected = 0;
        app
    }

    #[test]
    fn navigation_skips_configs_header() {
        let mut app = app_with_configs(2);
        app.nav_down();
        assert_eq!(app.selected_item(), MenuItem::Projects);
        app.nav_down();
        assert_eq!(app.selected_item(), MenuItem::Skills);
        app.nav_down();
        assert_eq!(app.selected_item(), MenuItem::Tokens);
        app.nav_down();
        assert_eq!(app.selected_item(), MenuItem::Settings);
        app.nav_down();
        assert_eq!(app.selected_item(), MenuItem::Recent);
        // Next step must skip the spacer + "Configs" header and land on a config.
        app.nav_down();
        assert_eq!(app.selected_item(), MenuItem::Config(0));
        app.nav_down();
        assert_eq!(app.selected_item(), MenuItem::Config(1));
        // ...and back up, skipping the header again.
        app.nav_up();
        assert_eq!(app.selected_item(), MenuItem::Config(0));
        app.nav_up();
        assert_eq!(app.selected_item(), MenuItem::Recent);
    }

    #[test]
    fn no_configs_means_no_config_items() {
        let mut app = app_with_configs(0);
        assert!(
            !app.menu_items
                .iter()
                .any(|item| matches!(item, MenuItem::Config(_)))
        );
        assert!(app.menu_items.contains(&MenuItem::ConfigsHeader));
        app.selected = 5; // Recent (last navigable item before the header)
        app.nav_down();
        assert_eq!(app.selected_item(), MenuItem::Recent);
    }

    #[test]
    fn token_rows_group_by_day_week_and_month() {
        let mut app = App::new();
        let mut days: BTreeMap<String, TokenTotals> = BTreeMap::new();
        let mut add = |day: &str, input: u64| {
            days.insert(
                day.to_string(),
                TokenTotals {
                    input,
                    ..Default::default()
                },
            );
        };
        add("2026-12-07", 10); // Monday
        add("2026-12-13", 5); // Sunday, same ISO week
        add("2026-12-14", 7); // next Monday
        app.token_usage = Some(TokenUsageReport {
            days,
            ..Default::default()
        });

        app.token_period = TokenPeriod::Week;
        let rows = app.token_rows();
        assert_eq!(
            rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(),
            vec!["2026-12-07 (W50)", "2026-12-14 (W51)"]
        );
        assert_eq!(rows[0].totals.input, 15);

        app.token_period = TokenPeriod::Month;
        let rows = app.token_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "2026-12");
        assert_eq!(rows[0].totals.input, 22);

        app.token_period = TokenPeriod::Day;
        let rows = app.token_rows();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].label, "2026-12-07");
    }

    #[test]
    fn heatmap_weeks_places_days_by_weekday() {
        let mut days: BTreeMap<String, TokenTotals> = BTreeMap::new();
        days.insert(
            "2026-12-07".to_string(),
            TokenTotals {
                input: 10,
                ..Default::default()
            },
        );
        days.insert(
            "2026-12-13".to_string(),
            TokenTotals {
                input: 5,
                ..Default::default()
            },
        );
        let end_monday = days_from_civil(2026, 12, 7);
        let grid = heatmap_weeks(&days, end_monday, 2);
        assert_eq!(grid.len(), 2);
        assert_eq!(grid[1][0].input, 10); // Monday
        assert_eq!(grid[1][6].input, 5); // Sunday
        assert_eq!(grid[0][0].input, 0);
    }

    #[test]
    fn add_project_input_flow_reports_errors() {
        let mut app = App::new();
        app.menu_items = vec![MenuItem::Projects];
        app.selected = 0;
        app.begin_add_project();
        assert!(app.input_active());
        app.input_push_char('x');
        app.submit_input();
        // Nonexistent path: error shown, input stays open for correction.
        assert!(app.input_active());
        assert!(app.input_error.is_some());
        app.cancel_input();
        assert!(!app.input_active());
    }

    #[test]
    fn token_model_rows_aggregate_current_period() {
        let mut app = App::new();
        let mut report = TokenUsageReport::default();
        for day in ["2026-12-07", "2026-12-13", "2026-12-14"] {
            report.days.insert(
                day.to_string(),
                TokenTotals {
                    input: 1,
                    ..Default::default()
                },
            );
        }
        report.model_days.insert(
            "anthropic/claude-sonnet-4".to_string(),
            BTreeMap::from([
                (
                    "2026-12-07".to_string(),
                    TokenTotals {
                        input: 100,
                        ..Default::default()
                    },
                ),
                (
                    "2026-12-13".to_string(),
                    TokenTotals {
                        input: 50,
                        ..Default::default()
                    },
                ),
            ]),
        );
        report.model_days.insert(
            "openai/gpt-5".to_string(),
            BTreeMap::from([(
                "2026-12-14".to_string(),
                TokenTotals {
                    input: 30,
                    ..Default::default()
                },
            )]),
        );
        report.model_info.insert(
            "anthropic/claude-sonnet-4".to_string(),
            crate::scanner::ModelInfo {
                model: "claude-sonnet-4".to_string(),
                provider: "anthropic".to_string(),
                company: "Anthropic".to_string(),
                tool: "Claude Code".to_string(),
            },
        );
        report.model_info.insert(
            "openai/gpt-5".to_string(),
            crate::scanner::ModelInfo {
                model: "gpt-5".to_string(),
                provider: "openai".to_string(),
                company: "OpenAI".to_string(),
                tool: "Codex CLI".to_string(),
            },
        );
        app.token_usage = Some(report);
        app.token_period = TokenPeriod::Week;

        let rows = app.token_model_rows();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].model, "claude-sonnet-4");
        assert_eq!(rows[0].company, "Anthropic");
        assert_eq!(rows[0].provider, "anthropic");
        assert_eq!(rows[0].totals.input, 150);
        assert_eq!(rows[1].company, "OpenAI");
        assert_eq!(rows[1].tool, "Codex CLI");
    }

    #[test]
    fn lang_and_theme_codes_roundtrip_and_cycle() {
        assert_eq!(Lang::from_code(Lang::Es.code()), Lang::Es);
        assert_eq!(Lang::from_code("xx"), Lang::En);
        assert_eq!(Lang::Pl.cycle(1), Lang::Es);
        assert_eq!(Lang::En.cycle(-1), Lang::Fr);
        assert_eq!(Theme::from_code(Theme::Sunset.code()), Theme::Sunset);
        assert_eq!(Theme::Mono.cycle(1), Theme::Tokyonight);
        assert_eq!(Theme::Solarized.cycle(1), Theme::RosePine);
        assert_eq!(Theme::RosePine.cycle(1), Theme::Kanagawa);
        assert_eq!(Theme::Kanagawa.cycle(1), Theme::Everforest);
        assert_eq!(Theme::Everforest.cycle(1), Theme::Midnight);
        assert_eq!(Theme::Midnight.cycle(-1), Theme::Everforest);
        assert_eq!(Theme::from_code("rosepine"), Theme::RosePine);
        assert_eq!(Theme::from_code("kanagawa"), Theme::Kanagawa);
        assert_eq!(Theme::from_code("everforest"), Theme::Everforest);
        for lang in Lang::ALL {
            let s = lang.strings();
            assert!(!s.menu_settings.is_empty());
            assert!(!s.welcome_title.is_empty());
            assert!(!s.help_text.is_empty());
            assert_eq!(s.weekday_labels.len(), 7);
            assert_eq!(s.month_abbr.len(), 12);
        }
    }

    #[test]
    fn line_diff_marks_added_and_removed() {
        let ops = line_diff(&["a", "b", "c"], &["a", "x", "c", "d"]);
        assert_eq!(
            ops,
            vec![
                DiffOp::Context {
                    old: 1,
                    new: 1,
                    text: "a".to_string()
                },
                DiffOp::Removed {
                    old: 2,
                    text: "b".to_string()
                },
                DiffOp::Added {
                    new: 2,
                    text: "x".to_string()
                },
                DiffOp::Context {
                    old: 3,
                    new: 3,
                    text: "c".to_string()
                },
                DiffOp::Added {
                    new: 4,
                    text: "d".to_string()
                },
            ]
        );
    }

    #[test]
    fn recent_detail_lines_include_git_diff() {
        use crate::scanner::{ProjectEntry, RecentFile};
        let base = std::env::temp_dir().join(format!("contexa-gitdiff-{}", std::process::id()));
        let repo = base.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let file = repo.join("file.rs");
        std::fs::write(&file, "fn a() {}\n").unwrap();
        let git = |args: &[&str]| {
            let output = std::process::Command::new("git")
                .args(args)
                .current_dir(&repo)
                .output()
                .expect("git available");
            assert!(
                output.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&output.stderr)
            );
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&[
            "-c",
            "user.email=t@example.com",
            "-c",
            "user.name=Test",
            "commit",
            "-qm",
            "init",
        ]);
        std::fs::write(&file, "fn changed() {}\n").unwrap();

        let mut app = App::new();
        app.scan.projects = vec![ProjectEntry {
            name: "demo".to_string(),
            path: repo.clone(),
            markers: vec![".git".to_string()],
            rules: None,
            context: None,
        }];
        app.recent_files = Some(vec![RecentFile {
            path: file.clone(),
            project: "demo".to_string(),
            modified_ms: 0,
            size: 15,
        }]);
        app.menu_items = vec![MenuItem::Recent];
        app.selected = 0;
        app.recent_index = 0;
        app.refresh_content();

        let joined = app
            .detail_lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("git diff"), "missing heading:\n{joined}");
        assert!(joined.contains("fn changed"), "missing diff:\n{joined}");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn token_animation_factor_rises_and_completes() {
        let mut app = App::new();
        assert_eq!(app.token_anim_factor(), 1.0);
        app.token_anim_start = Some(std::time::Instant::now());
        assert!(app.token_anim_factor() < 0.1);
        assert!(app.token_animating());
        app.token_anim_start =
            Some(std::time::Instant::now() - std::time::Duration::from_secs(5));
        assert_eq!(app.token_anim_factor(), 1.0);
        assert!(!app.token_animating());
    }

    #[test]
    fn tree_browser_expands_and_collapses_dirs() {
        let base =
            std::env::temp_dir().join(format!("contexa-tree-{}", std::process::id()));
        let proj = base.join("proj");
        std::fs::create_dir_all(proj.join("a/c")).unwrap();
        std::fs::write(proj.join("a/b.txt"), "b").unwrap();
        std::fs::write(proj.join("a/c/d.txt"), "d").unwrap();
        std::fs::write(proj.join("root.txt"), "r").unwrap();

        let mut app = App::new();
        app.scan.projects = vec![crate::scanner::ProjectEntry {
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

        let names: Vec<String> = app
            .visible_tree_entries()
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        assert!(names.contains(&"b.txt".to_string()), "visible: {names:?}");
        assert!(names.contains(&"d.txt".to_string()), "visible: {names:?}");

        // Cursor starts on the first entry (directory `a`): collapse it.
        assert_eq!(app.visible_tree_entries()[0].name, "a");
        app.tree_toggle_expand();
        let names: Vec<String> = app
            .visible_tree_entries()
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        assert!(!names.contains(&"b.txt".to_string()), "visible: {names:?}");
        assert!(!names.contains(&"d.txt".to_string()), "visible: {names:?}");
        assert!(names.contains(&"root.txt".to_string()), "visible: {names:?}");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn step_helpers_respect_magnitude_and_clamp() {
        assert_eq!(step_index(0, 10, 20), 10);
        assert_eq!(step_index(18, 10, 20), 19);
        assert_eq!(step_index(5, -3, 20), 2);
        assert_eq!(step_index(1, -10, 20), 0);
        assert_eq!(step_index(0, 1, 0), 0);
        assert_eq!(step_scroll(9, 5, 10), 10);
        assert_eq!(step_scroll(5, -2, 10), 3);
        assert_eq!(step_scroll(0, -1, 10), 0);
    }

    fn temp_project(base_name: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("contexa-{base_name}-{}", std::process::id()));
        let proj = base.join("proj");
        std::fs::create_dir_all(proj.join("a/c")).unwrap();
        std::fs::write(proj.join("a/b.txt"), "b").unwrap();
        std::fs::write(proj.join("a/c/d.txt"), "d").unwrap();
        std::fs::write(proj.join("root.txt"), "r").unwrap();
        (base, proj)
    }

    #[test]
    fn arrows_move_focus_and_cycle_only_in_content() {
        let mut app = app_with_configs(1);
        // Tokens section with the sidebar focused: Right only moves
        // focus into the pane; it must not change the period yet.
        app.selected = 3; // Tokens
        app.focus = Focus::Menu;
        app.token_period = TokenPeriod::Day;
        app.nav_right();
        assert_eq!(app.focus, Focus::Content);
        assert_eq!(app.token_period, TokenPeriod::Day);
        // Now Right cycles the period; Left cycles back.
        app.nav_right();
        assert_eq!(app.token_period, TokenPeriod::Week);
        app.nav_left();
        assert_eq!(app.token_period, TokenPeriod::Day);
        // Left in a pane without a left-action returns focus to the menu.
        app.selected = 0; // Dashboard
        app.refresh_content();
        app.nav_left();
        assert_eq!(app.focus, Focus::Menu);
        // Left in the menu is a no-op (does not quit, does not move).
        app.nav_left();
        assert_eq!(app.selected_item(), MenuItem::Dashboard);
    }

    #[test]
    fn content_list_arrows_scroll_detail_at_boundary() {
        let base =
            std::env::temp_dir().join(format!("contexa-navlist-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let preview = base.join("SKILL.md");
        let body = (0..30)
            .map(|line| format!("line {line}\n"))
            .collect::<String>();
        std::fs::write(&preview, &body).unwrap();

        let mut app = App::new();
        app.scan.skills = (0..2)
            .map(|i| SkillEntry {
                name: format!("skill{i}"),
                path: base.clone(),
                preview_path: preview.clone(),
                description: None,
                category: None,
                author: None,
                enabled: true,
            })
            .collect();
        app.menu_items = vec![MenuItem::Skills];
        app.selected = 0;
        app.focus = Focus::Content;
        app.skill_index = 1; // last item
        app.refresh_content();

        // Down on the last item no longer dead-ends: detail scrolls.
        app.nav_down();
        assert_eq!(app.skill_index, 1);
        assert_eq!(app.detail_scroll, 1);
        // Repeated Down clamps at the end of the detail instead of
        // scrolling into a blank void.
        for _ in 0..100 {
            app.nav_down();
        }
        assert!(app.detail_scroll <= app.max_detail_scroll());
        assert!(app.detail_scroll > 1);
        // Up moves the selection again and resets the detail scroll.
        app.nav_up();
        assert_eq!(app.skill_index, 0);
        assert_eq!(app.detail_scroll, 0);
        // Up on the first item scrolls the detail up (clamped at 0).
        app.nav_up();
        assert_eq!(app.skill_index, 0);
        assert_eq!(app.detail_scroll, 0);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn page_and_home_end_work_in_menu_and_lists() {
        let mut app = app_with_configs(2);
        // Menu focus: PgDn moves five navigable sections.
        app.page_move(5);
        assert_eq!(app.selected_item(), MenuItem::Recent);
        app.page_move(-5);
        assert_eq!(app.selected_item(), MenuItem::Dashboard);
        app.go_bottom();
        assert_eq!(app.selected_item(), MenuItem::Config(1));
        app.go_top();
        assert_eq!(app.selected_item(), MenuItem::Dashboard);

        // Content focus on a project list: page moves the selection,
        // Home/End jump to the first/last project.
        let (base, proj) = temp_project("navpage");
        app.scan.projects = (0..10)
            .map(|i| crate::scanner::ProjectEntry {
                name: format!("proj{i}"),
                path: proj.join(format!("p{i}")),
                markers: Vec::new(),
                rules: None,
                context: None,
            })
            .collect();
        app.menu_items = vec![MenuItem::Projects];
        app.selected = 0;
        app.focus = Focus::Content;
        app.project_index = 0;
        app.refresh_content();
        app.page_move(5);
        assert_eq!(app.project_index, 5);
        app.page_move(-5);
        assert_eq!(app.project_index, 0);
        app.go_bottom();
        assert_eq!(app.project_index, 9);
        app.go_top();
        assert_eq!(app.project_index, 0);
        // Settings rows: Up/Down clamp to the five rows.
        app.menu_items = vec![MenuItem::Settings];
        app.selected = 0;
        app.settings_index = 4;
        app.refresh_content();
        app.nav_down();
        assert_eq!(app.settings_index, 4);
        app.nav_up();
        assert_eq!(app.settings_index, 3);
        app.go_top();
        assert_eq!(app.settings_index, 0);
        app.go_bottom();
        assert_eq!(app.settings_index, 4);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn token_usage_loads_in_background() {
        let mut app = App::new();
        app.show_welcome = false;
        app.home = std::env::temp_dir().join(format!("contexa-bgtokens-{}", std::process::id()));
        std::fs::create_dir_all(&app.home).unwrap();
        app.scan.projects = Vec::new();
        app.token_usage = None;
        app.token_rx = None;

        app.ensure_token_usage();
        assert!(app.token_rx.is_some(), "background load started");
        assert!(
            app.token_usage.is_none(),
            "ensure must not block on the scan"
        );
        // Second call is a no-op while loading.
        app.ensure_token_usage();

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while app.token_usage.is_none() && std::time::Instant::now() < deadline {
            app.poll_tokens();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(app.token_usage.is_some(), "background load delivered");
        assert!(app.token_rx.is_none());

        let _ = std::fs::remove_dir_all(&app.home);
    }

    #[test]
    fn tokens_pane_scrolls_with_arrows_and_pages() {
        // Regression: the Tokens body text is empty, so the scroll clamp
        // used to be 0 and the pane could not scroll at all.
        let mut app = App::new();
        app.show_welcome = false;
        let mut days: BTreeMap<String, TokenTotals> = BTreeMap::new();
        for day in ["2026-12-11", "2026-12-12", "2026-12-13"] {
            days.insert(
                day.to_string(),
                TokenTotals {
                    input: 10,
                    ..Default::default()
                },
            );
        }
        app.token_usage = Some(TokenUsageReport {
            days,
            ..Default::default()
        });
        app.menu_items = vec![MenuItem::Tokens];
        app.selected = 0;
        app.focus = Focus::Content;
        app.refresh_content();
        assert_eq!(app.max_body_scroll(), 19 + 3 + 1);

        for _ in 0..5 {
            app.nav_down();
        }
        assert_eq!(app.scroll, 5);
        app.page_move(5);
        assert_eq!(app.scroll, 10);
        app.go_bottom();
        assert_eq!(app.scroll, 23);
        for _ in 0..100 {
            app.nav_down();
        }
        assert_eq!(app.scroll, 23, "clamped at the estimated last line");
        app.go_top();
        assert_eq!(app.scroll, 0);
    }

    #[test]
    fn dashboard_scroll_is_clamped_to_body() {
        let mut app = App::new();
        app.menu_items = vec![MenuItem::Dashboard];
        app.selected = 0;
        app.focus = Focus::Content;
        app.refresh_content();
        app.body = "a\nb\nc".to_string();
        for _ in 0..10 {
            app.nav_down();
        }
        assert_eq!(app.scroll, 3);
        app.go_top();
        assert_eq!(app.scroll, 0);
        app.go_bottom();
        assert_eq!(app.scroll, 3);
    }

    #[test]
    fn activate_enters_content_before_acting() {
        let mut app = App::new();
        let path = PathBuf::from(r"C:\fake\skills\activate-demo");
        app.scan.skills = vec![SkillEntry {
            name: "activate-demo".to_string(),
            path: path.clone(),
            preview_path: path.clone(),
            description: None,
            category: None,
            author: None,
            enabled: true,
        }];
        app.menu_items = vec![MenuItem::Skills];
        app.selected = 0;
        app.focus = Focus::Menu;
        // First Enter only moves focus (previously it toggled the skill
        // straight from the menu).
        app.activate();
        assert_eq!(app.focus, Focus::Content);
        assert!(app.scan.skills[0].enabled);
        // Second Enter toggles.
        app.activate();
        assert!(!app.scan.skills[0].enabled);
        // Restore the real skill-state file.
        app.skill_state.remove(&path.to_string_lossy().into_owned());
        save_skill_state(&app.skill_state);
    }

    #[test]
    fn settings_right_in_menu_only_focuses() {
        let mut app = App::new();
        app.show_welcome = false; // hermetic: clean machines start on welcome
        app.menu_items = vec![MenuItem::Settings];
        app.selected = 0;
        app.focus = Focus::Menu;
        app.settings_index = 2; // "show welcome screen again"
        app.refresh_content();
        app.nav_right();
        assert_eq!(app.focus, Focus::Content);
        assert!(!app.show_welcome);
        app.nav_right();
        assert!(app.show_welcome);
        app.show_welcome = false;
        // Left activates action rows too.
        app.nav_left();
        assert!(app.show_welcome);
        app.show_welcome = false;
    }

    #[test]
    fn tree_left_right_home_end_and_page_magnitude() {
        let (base, proj) = temp_project("treenav");
        let mut app = App::new();
        app.scan.projects = vec![crate::scanner::ProjectEntry {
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
        assert_eq!(app.focus, Focus::Content);
        app.refresh_content();

        let len = app.visible_tree_entries().len();
        assert!(len >= 4, "entries: {:?}", app.visible_tree_entries());
        // Page magnitude actually moves by that many entries now.
        app.tree_move(10);
        assert_eq!(app.tree_cursor, len - 1);
        app.tree_home();
        assert_eq!(app.tree_cursor, 0);
        app.tree_end();
        assert_eq!(app.tree_cursor, len - 1);

        // Left on the expanded root dir collapses it; Right re-expands.
        app.tree_home();
        assert_eq!(app.visible_tree_entries()[0].name, "a");
        app.tree_left();
        let names: Vec<String> = app
            .visible_tree_entries()
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        assert!(!names.contains(&"b.txt".to_string()), "visible: {names:?}");
        app.tree_right(); // re-expands the collapsed dir (cursor stays)
        assert_eq!(app.tree_cursor, 0);
        // Right on the expanded dir moves into its first child.
        app.tree_right();
        assert_eq!(app.tree_cursor, 1);
        // Left on a file jumps back to the parent directory.
        let file_index = app
            .visible_tree_entries()
            .iter()
            .position(|entry| entry.name == "b.txt")
            .expect("b.txt visible");
        app.tree_cursor = file_index;
        app.tree_left();
        assert_eq!(app.tree_cursor, 0);
        assert_eq!(app.visible_tree_entries()[0].name, "a");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn text_input_cursor_edits_in_the_middle() {
        let mut app = App::new();
        app.menu_items = vec![MenuItem::Projects];
        app.selected = 0;
        app.begin_add_project();
        for ch in "abc".chars() {
            app.input_push_char(ch);
        }
        assert_eq!(app.input_buffer, "abc");
        assert_eq!(app.input_cursor, 3);
        app.input_move_left();
        app.input_move_left();
        app.input_push_char('X');
        assert_eq!(app.input_buffer, "aXbc");
        assert_eq!(app.input_cursor, 2);
        app.input_backspace(); // deletes X
        assert_eq!(app.input_buffer, "abc");
        app.input_delete(); // deletes b
        assert_eq!(app.input_buffer, "ac");
        app.input_home();
        app.input_push_char('Z');
        assert_eq!(app.input_buffer, "Zac");
        app.input_end();
        app.input_push_char('!');
        assert_eq!(app.input_buffer, "Zac!");
        // Unicode-safe caret movement and deletion.
        app.input_clear();
        app.input_push_char('ą');
        app.input_push_char('ć');
        app.input_move_left();
        app.input_backspace();
        assert_eq!(app.input_buffer, "ć");
        // Ctrl+W-style word deletion stops at path separators.
        app.input_clear();
        for ch in "foo/bar baz".chars() {
            app.input_push_char(ch);
        }
        app.input_delete_word_before();
        assert_eq!(app.input_buffer, "foo/bar ");
        app.input_delete_word_before();
        assert_eq!(app.input_buffer, "foo/");
        app.cancel_input();
        assert_eq!(app.input_cursor, 0);
        assert!(!app.input_active());
    }

    #[test]
    fn request_edit_queues_existing_files_and_notices_otherwise() {
        let base = std::env::temp_dir().join(format!("contexa-edit-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let config_file = base.join("config.json");
        std::fs::write(&config_file, "{}").unwrap();
        let rules = base.join("RULES.md");
        std::fs::write(&rules, "# rules\n").unwrap();

        let mut app = App::new();
        // Dashboard: no file → notice, no editor launch.
        app.menu_items = vec![MenuItem::Dashboard];
        app.selected = 0;
        app.request_edit();
        assert!(app.take_edit_request().is_none());
        assert!(app.notice.is_some());

        // Existing config file → queued.
        app.scan.configs = vec![ConfigEntry {
            tool: "Demo".to_string(),
            path: config_file.clone(),
            local: false,
        }];
        app.menu_items = vec![MenuItem::Config(0)];
        app.selected = 0;
        app.notice = None;
        app.request_edit();
        assert_eq!(app.take_edit_request(), Some(config_file.clone()));

        // Config that vanished from disk → notice instead of launching
        // an editor on a missing path.
        app.scan.configs[0].path = base.join("gone.json");
        app.request_edit();
        assert!(app.take_edit_request().is_none());
        assert!(app.notice.is_some());

        // Project rules file → queued.
        app.scan.projects = vec![crate::scanner::ProjectEntry {
            name: "demo".to_string(),
            path: base.clone(),
            markers: Vec::new(),
            rules: Some(rules.clone()),
            context: None,
        }];
        app.menu_items = vec![MenuItem::Projects];
        app.selected = 0;
        app.project_index = 0;
        app.tree_mode = false;
        app.request_edit();
        assert_eq!(app.take_edit_request(), Some(rules));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn request_copy_and_terminal_queue_paths() {
        let base =
            std::env::temp_dir().join(format!("contexa-copyterm-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("settings.json");
        std::fs::write(&file, "{}").unwrap();

        let mut app = App::new();
        app.show_welcome = false;
        app.scan.configs = vec![ConfigEntry {
            tool: "Demo".to_string(),
            path: file.clone(),
            local: false,
        }];
        app.menu_items = vec![MenuItem::Config(0), MenuItem::Dashboard];
        app.selected = 0;
        app.request_copy_path();
        assert_eq!(app.take_copy_request(), Some(file.display().to_string()));
        // Terminal only applies to Projects.
        app.request_terminal();
        assert!(app.take_terminal_request().is_none());
        assert!(app.notice.is_some());

        app.menu_items = vec![MenuItem::Projects];
        app.selected = 0;
        app.scan.projects = vec![crate::scanner::ProjectEntry {
            name: "demo".to_string(),
            path: base.clone(),
            markers: Vec::new(),
            rules: None,
            context: None,
        }];
        app.project_index = 0;
        app.tree_mode = false;
        app.request_terminal();
        assert_eq!(app.take_terminal_request(), Some(base.clone()));

        // Dashboard: nothing to copy.
        app.menu_items = vec![MenuItem::Dashboard];
        app.selected = 0;
        app.request_copy_path();
        assert!(app.take_copy_request().is_none());
        assert!(app.notice.is_some());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn press_m_creates_project_memory_and_queues_editor() {
        let base =
            std::env::temp_dir().join(format!("contexa-memory-{}", std::process::id()));
        let proj = base.join("demo");
        std::fs::create_dir_all(&proj).unwrap();

        let make_app = |path: PathBuf| {
            let mut app = App::new();
            app.show_welcome = false;
            app.scan.projects = vec![crate::scanner::ProjectEntry {
                name: "demo".to_string(),
                path,
                markers: Vec::new(),
                rules: None,
                context: None,
            }];
            app.menu_items = vec![MenuItem::Projects];
            app.selected = 0;
            app.project_index = 0;
            app
        };

        // Missing memory -> skeleton created, queued for the editor.
        // (press_m rescans afterwards, so each scenario uses a fresh App
        // instead of pressing twice on the same one.)
        let mut app = make_app(proj.clone());
        app.press_m();
        let expected = proj.join(".contexa/memory.md");
        assert!(expected.is_file(), "memory skeleton created");
        assert_eq!(app.take_edit_request(), Some(expected.clone()));
        assert!(app.notice.is_some(), "creation notice shown");

        // Existing memory -> opened as-is, no notice, content untouched.
        let proj2 = base.join("legacy");
        std::fs::create_dir_all(proj2.join(".contexa")).unwrap();
        let existing = proj2.join(".contexa/memory.md");
        std::fs::write(&existing, "# my notes\n").unwrap();
        let mut app = make_app(proj2);
        app.press_m();
        assert_eq!(app.take_edit_request(), Some(existing.clone()));
        assert_eq!(std::fs::read_to_string(&existing).unwrap(), "# my notes\n");
        assert!(app.notice.is_none(), "no creation notice for existing file");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn request_open_queues_existing_targets() {
        let base =
            std::env::temp_dir().join(format!("contexa-open-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("settings.json");
        std::fs::write(&file, "{}").unwrap();

        let mut app = App::new();
        app.show_welcome = false;
        // Dashboard: nothing to open -> notice, nothing queued.
        app.menu_items = vec![MenuItem::Dashboard];
        app.selected = 0;
        app.request_open();
        assert!(app.take_open_request().is_none());
        assert!(app.notice.is_some());

        app.scan.configs = vec![ConfigEntry {
            tool: "Demo".to_string(),
            path: file.clone(),
            local: false,
        }];
        app.menu_items = vec![MenuItem::Config(0)];
        app.selected = 0;
        app.request_open();
        assert_eq!(app.take_open_request(), Some(file));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn help_scroll_is_clamped() {
        let mut app = App::new();
        app.help_scroll_by(10000);
        assert_eq!(
            app.help_scroll,
            line_count(app.lang.strings().help_text)
        );
        app.help_scroll_by(-10000);
        assert_eq!(app.help_scroll, 0);
    }

    #[test]
    fn toggling_skill_flips_enabled_state() {
        let mut app = App::new();
        let path = PathBuf::from(r"C:\fake\skills\demo");
        app.scan.skills = vec![SkillEntry {
            name: "demo".to_string(),
            path: path.clone(),
            preview_path: path.clone(),
            description: None,
            category: None,
            author: None,
            enabled: true,
        }];
        app.menu_items = vec![MenuItem::Skills];
        app.selected = 0;
        app.skill_index = 0;

        app.toggle_skill();
        assert!(!app.scan.skills[0].enabled);
        app.toggle_skill();
        assert!(app.scan.skills[0].enabled);

        // Do not leave test-only state behind in the real state file.
        let key = path.to_string_lossy().into_owned();
        app.skill_state.remove(&key);
        save_skill_state(&app.skill_state);
    }
}
