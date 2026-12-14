//! Disk scanning: AI tool configs, local projects and AI skills.
//!
//! Everything here is plain filesystem walking over a small, fixed set of
//! well-known locations. No recursion into huge trees (bounded depth,
//! `target`/`node_modules`/hidden dirs skipped) and no file is read fully
//! into memory unless it is small.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ConfigEntry {
    pub tool: String,
    pub path: PathBuf,
    /// True for project-local configs found in the current directory
    /// (e.g. `./opencode.json`), false for user-global ones (e.g. `~/opencode.json`).
    pub local: bool,
}

impl ConfigEntry {
    pub fn brand(&self) -> Brand {
        brand_for_tool(&self.tool)
    }
}

/// Company branding for a tool: a short monogram shown as a coloured tile
/// in the sidebar, in the vendor's brand colours.
#[derive(Debug, Clone)]
pub struct Brand {
    pub monogram: String,
    pub bg: (u8, u8, u8),
    pub fg: (u8, u8, u8),
}

fn tool_initials(tool: &str) -> String {
    let words: Vec<&str> = tool.split_whitespace().collect();
    let initials = if words.len() == 1 {
        words[0].chars().take(2).collect::<String>()
    } else {
        words
            .iter()
            .filter_map(|word| word.chars().next())
            .take(2)
            .collect()
    };
    if initials.is_empty() {
        "?".to_string()
    } else {
        initials
    }
}

/// One provider icon: a glyph (Nerd Font / custom PUA / ASCII depending on
/// mode) plus the vendor's brand colour.
#[derive(Debug, Clone, Copy)]
pub struct ProviderIcon {
    pub glyph: char,
    pub monogram: &'static str,
}

// (Pixel-art patterns removed: vendor icons are no longer rendered.)

type IconSpec = (char, &'static str);

/// Icon for a model row, resolved from company/provider/model/tool naming
/// (same heuristics as `company_for_model`).
pub fn provider_icon_for(
    company: &str,
    provider: &str,
    model: &str,
    tool: &str,
) -> ProviderIcon {
    let p = provider.to_lowercase();
    let m = model.to_lowercase();
    // (ascii, nerd, custom-PUA, brand rgb, monogram, 8x6 pixel pattern)
    let (glyph, monogram): IconSpec =
        if p.contains("anthropic") || company == "Anthropic" || m.starts_with("claude") {
        ('\u{f06a9}', "An")
    } else if p.contains("openai")
        || company == "OpenAI"
        || m.starts_with("gpt")
        || m.starts_with("o1")
        || m.starts_with("o3")
        || m.starts_with("o4")
        || m.contains("codex")
    {
        ('\u{f0618}', "OA")
    } else if p.contains("google") || company == "Google" || m.starts_with("gemini") {
        ('\u{f1a0}', "Go")
    } else if p.contains("meta") || company == "Meta" || m.contains("llama") {
        ('\u{f0365}', "Me")
    } else if p.contains("deepseek") || company == "DeepSeek" || m.contains("deepseek") {
        ('\u{f06a9}', "DS")
    } else if p.contains("xai") || company == "xAI" || m.starts_with("grok") {
        ('\u{f06a9}', "xA")
    } else if p.contains("z.ai")
        || p.contains("zhipu")
        || company == "Z.AI"
        || m.starts_with("glm")
    {
        ('\u{f06a9}', "ZA")
    } else if p.contains("openrouter") || m.contains("openrouter") {
        ('\u{f06f3}', "OR")
    } else if p.contains("opencode") || company == "OpenCode" || tool == "OpenCode" {
        ('\u{f120}', "Op")
    } else if company == "MiniMax" || m.contains("minimax") {
        ('\u{f06a9}', "MM")
    } else if company == "Moonshot AI" || m.starts_with("kimi") {
        ('\u{f06a9}', "KM")
    } else if company == "Alibaba" || m.starts_with("qwen") {
        ('\u{f06a9}', "Qw")
    } else {
        ('\u{f06a9}', "AI")
    };
    ProviderIcon { glyph, monogram }
}

pub fn brand_for_tool(tool: &str) -> Brand {
    let (monogram, bg, fg) =
        if tool.starts_with("Claude") {
            ("Cl", (217, 119, 87), (255, 255, 255)) // Anthropic / Claude coral
        } else if tool.contains("Antigravity") {
            ("An", (66, 133, 244), (255, 255, 255)) // Google blue
        } else if tool.contains("Gemini") {
            ("Ge", (66, 133, 244), (255, 255, 255)) // Google blue
        } else if tool.starts_with("Codex") {
            ("Cx", (245, 245, 245), (17, 17, 17)) // OpenAI monochrome
        } else if tool.contains("OpenCode") {
            ("Op", (82, 82, 91), (255, 255, 255)) // OpenCode zinc
        } else if tool.starts_with("Aider") {
            ("Ai", (22, 163, 74), (255, 255, 255)) // Aider green
        } else {
            return Brand {
                monogram: tool_initials(tool),
                bg: (71, 85, 105),
                fg: (255, 255, 255),
            };
        };
    Brand {
        monogram: monogram.to_string(),
        bg,
        fg,
    }
}

#[derive(Debug, Clone)]
pub struct ProjectEntry {
    pub name: String,
    pub path: PathBuf,
    /// Marker files/dirs found in the project root (`Cargo.toml`, `.git`, ...).
    pub markers: Vec<String>,
    /// `rules.md`, falling back to `AGENTS.md` / `CLAUDE.md` / `.cursorrules`.
    pub rules: Option<PathBuf>,
    /// Memory/context file, if any (`.contexa/memory.md`, `memory.md`, ...).
    pub context: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct SkillEntry {
    pub name: String,
    /// Skill directory, or the skill file itself for loose-file skills.
    pub path: PathBuf,
    /// File whose contents are shown as the preview (`SKILL.md` usually).
    pub preview_path: PathBuf,
    pub description: Option<String>,
    /// `category:` from the skill's frontmatter, when present.
    pub category: Option<String>,
    /// `author:` from the skill's frontmatter, when present.
    pub author: Option<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ScanResult {
    pub configs: Vec<ConfigEntry>,
    pub projects: Vec<ProjectEntry>,
    pub skills: Vec<SkillEntry>,
}

/// (tool display name, path relative to the home directory).
/// A tool shows up in the `Configs` section only if its file exists.
const CONFIG_SPECS: &[(&str, &str)] = &[
    ("Claude Code", ".claude/settings.json"),
    ("Claude Code", ".claude.json"),
    ("Gemini CLI", ".gemini/settings.json"),
    ("Codex CLI", ".codex/config.toml"),
    ("Aider", ".aider.conf.yml"),
    ("OpenCode", ".config/opencode/opencode.json"),
];

/// Additional user-global locations used in the wild (notably on Windows):
/// OpenCode also reads `~/opencode.json(.jsonc)` and `.jsonc` variants, the
/// Gemini CLI successor (Antigravity CLI) keeps its settings in
/// `~/.gemini/antigravity-cli/settings.json`, and Aider accepts `.yaml`.
const EXTRA_HOME_SPECS: &[(&str, &str)] = &[
    ("OpenCode", "opencode.json"),
    ("OpenCode", "opencode.jsonc"),
    ("OpenCode", ".config/opencode/opencode.jsonc"),
    ("Antigravity CLI", ".gemini/antigravity-cli/settings.json"),
    ("Aider", ".aider.conf.yaml"),
    ("Cursor", ".cursor/mcp.json"),
    ("Windsurf", ".codeium/windsurf/mcp_config.json"),
    ("Continue", ".continue/config.yaml"),
];

/// Project-local configs in the current directory — every tool reads these
/// when launched inside a project. Shown with a `(local)` marker.
const LOCAL_SPECS: &[(&str, &str)] = &[
    ("Claude Code", ".claude/settings.json"),
    ("Claude Code", ".claude/settings.local.json"),
    ("Gemini CLI", ".gemini/settings.json"),
    ("Codex CLI", ".codex/config.toml"),
    ("Aider", ".aider.conf.yml"),
    ("Aider", ".aider.conf.yaml"),
    ("OpenCode", "opencode.json"),
    ("OpenCode", "opencode.jsonc"),
];

const PROJECT_MARKERS: &[&str] = &[
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "requirements.txt",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "rules.md",
    "AGENTS.md",
    "CLAUDE.md",
    ".git",
];

const RULES_CANDIDATES: &[&str] = &["rules.md", "AGENTS.md", "CLAUDE.md", ".cursorrules"];
const CONTEXT_CANDIDATES: &[&str] = &[
    ".contexa/memory.md",
    "memory.md",
    "MEMORY.md",
    "context.md",
    "CONTEXT.md",
    ".memory.md",
];

const SKILL_ROOTS_REL: &[&str] = &[
    ".claude/skills",
    ".config/opencode/skills",
    ".codex/skills",
    ".gemini/skills",
    ".agents/skills",
    ".config/skills",
];

const MAX_PROJECTS: usize = 200;
/// Config files larger than this are truncated in the preview.
const MAX_CONFIG_BYTES: usize = 512 * 1024;

pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

pub fn scan_all() -> ScanResult {
    let home = home_dir();
    ScanResult {
        configs: scan_configs(&home),
        projects: scan_projects(&home),
        skills: scan_skills(&home),
    }
}

/// One entry per *existing* config file. Non-existent files yield nothing.
///
/// Search order: the well-known home locations, extra Windows/fallback
/// locations (`%APPDATA%`, XDG, `~/opencode.json`, `.jsonc` variants),
/// environment overrides (`OPENCODE_CONFIG`, `OPENCODE_CONFIG_DIR`,
/// `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `XDG_CONFIG_HOME`), and finally
/// project-local configs in the current directory. Duplicates (the same
/// file reached via several candidates) are reported only once.
pub fn scan_configs(home: &Path) -> Vec<ConfigEntry> {
    let mut candidates: Vec<ConfigEntry> = Vec::new();
    let mut push = |tool: &str, path: PathBuf, local: bool| {
        candidates.push(ConfigEntry {
            tool: tool.to_string(),
            path,
            local,
        });
    };

    for (tool, rel) in CONFIG_SPECS {
        push(tool, home.join(rel), false);
    }
    for (tool, rel) in EXTRA_HOME_SPECS {
        push(tool, home.join(rel), false);
    }

    if let Some(config_dir) = dirs::config_dir() {
        push(
            "OpenCode",
            config_dir.join("opencode").join("opencode.json"),
            false,
        );
        push(
            "OpenCode",
            config_dir.join("opencode").join("opencode.jsonc"),
            false,
        );
        push(
            "Claude Desktop",
            config_dir.join("Claude").join("claude_desktop_config.json"),
            false,
        );
        push(
            "Antigravity IDE",
            config_dir.join("Antigravity").join("User").join("settings.json"),
            false,
        );
        // The current Antigravity desktop app is an Electron app whose
        // settings live in its Roaming data dir instead of a VS Code
        // style User/settings.json.
        push(
            "Antigravity IDE",
            config_dir.join("Antigravity").join("app_storage.json"),
            false,
        );
        push("Zed", config_dir.join("Zed").join("settings.json"), false);
    }
    // Packaged (MSIX) Claude Desktop keeps its data — including
    // claude_desktop_config.json — under
    // %LOCALAPPDATA%\Claude-Data\<package-family>\ instead of Roaming.
    if let Some(local_data) = dirs::data_local_dir() {
        for path in claude_desktop_package_configs(&local_data) {
            push("Claude Desktop", path, false);
        }
    }
    if let Some(xdg) = env_path("XDG_CONFIG_HOME") {
        push("OpenCode", xdg.join("opencode").join("opencode.json"), false);
        push(
            "OpenCode",
            xdg.join("opencode").join("opencode.jsonc"),
            false,
        );
    }
    if let Some(path) = env_path("OPENCODE_CONFIG") {
        push("OpenCode", path, false);
    }
    if let Some(dir) = env_path("OPENCODE_CONFIG_DIR") {
        push("OpenCode", dir.join("opencode.json"), false);
        push("OpenCode", dir.join("opencode.jsonc"), false);
    }
    if let Some(dir) = env_path("CLAUDE_CONFIG_DIR") {
        push("Claude Code", dir.join("settings.json"), false);
    }
    if let Some(dir) = env_path("CODEX_HOME") {
        push("Codex CLI", dir.join("config.toml"), false);
    }

    if let Ok(cwd) = std::env::current_dir() {
        for (tool, rel) in LOCAL_SPECS {
            push(tool, cwd.join(rel), true);
        }
    }

    let mut seen: HashSet<PathBuf> = HashSet::new();
    candidates
        .into_iter()
        .filter(|entry| entry.path.is_file())
        .filter(|entry| {
            let key = entry
                .path
                .canonicalize()
                .unwrap_or_else(|_| entry.path.clone());
            seen.insert(key)
        })
        .collect()
}

/// `claude_desktop_config.json` candidates inside the MSIX package-data
/// dirs (`<local_data>/Claude-Data/<family>/…`), sorted for determinism.
fn claude_desktop_package_configs(local_data: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(local_data.join("Claude-Data")) {
        for entry in entries.filter_map(|entry| entry.ok()) {
            let candidate = entry.path().join("claude_desktop_config.json");
            if candidate.is_file() {
                out.push(candidate);
            }
        }
    }
    out.sort();
    out
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn is_ignored_dir_name(name: &str) -> bool {
    // Hidden dirs are skipped entirely (with the exception that we never
    // start from one: project markers are checked before descending).
    name.starts_with('.')
        || matches!(
            name,
            "target"
                | "node_modules"
                | "dist"
                | "build"
                | "out"
                | "vendor"
                | "__pycache__"
                | ".venv"
                | "venv"
        )
}

struct DirListing {
    names: HashSet<String>,
    files: HashSet<String>,
    subdirs: Vec<PathBuf>,
}

/// One `read_dir` pass over a directory: all entry names, file names and
/// subdirectory paths (replaces dozens of per-marker `exists()` stats).
fn dir_listing(path: &Path) -> DirListing {
    let mut listing = DirListing {
        names: HashSet::new(),
        files: HashSet::new(),
        subdirs: Vec::new(),
    };
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.filter_map(|entry| entry.ok()) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let entry_path = entry.path();
            let file_type = entry.file_type();
            let is_file = file_type.as_ref().map(|t| t.is_file()).unwrap_or(false);
            let is_dir = file_type.as_ref().map(|t| t.is_dir()).unwrap_or(false);
            if is_file {
                listing.files.insert(name.clone());
            }
            if is_dir {
                listing.subdirs.push(entry_path);
            }
            listing.names.insert(name);
        }
    }
    listing
}

fn make_project(path: PathBuf) -> ProjectEntry {
    let listing = dir_listing(&path);
    make_project_from_listing(path, &listing.names, &listing.files)
}

fn make_project_from_listing(
    path: PathBuf,
    names: &HashSet<String>,
    file_names: &HashSet<String>,
) -> ProjectEntry {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let markers = PROJECT_MARKERS
        .iter()
        .filter(|marker| names.contains(**marker))
        .map(|marker| marker.to_string())
        .collect();
    let rules = RULES_CANDIDATES
        .iter()
        .find(|rel| file_names.contains(**rel))
        .map(|rel| path.join(rel));
    let context = CONTEXT_CANDIDATES
        .iter()
        .find(|rel| {
            file_names.contains(**rel)
                || (**rel == ".contexa/memory.md"
                    && names.contains(".contexa")
                    && path.join(rel).is_file())
        })
        .map(|rel| path.join(rel));
    ProjectEntry {
        name,
        path,
        markers,
        rules,
        context,
    }
}

// --- Cheap project introspection -------------------------------------------
//
// `project_tree` and `quick_project_summary` are deliberately *cheap*:
// bounded depth/entry counts, no deep recursion into the whole tree, and
// only small marker files are read (capped). The UI caches their output
// per project until the next rescan (`r`), so revisiting a project is free.

const TREE_MAX_ENTRIES: usize = 150;
const TREE_MAX_DEPTH: u8 = 3;
const QUICK_MAX_ENTRIES: usize = 400;
const QUICK_MAX_PACKAGE_BYTES: usize = 64 * 1024;

// The file tree is rendered by the UI from `project_tree_entries` below
// (guides dimmed, directory names highlighted), so no plain-text variant
// is kept.
/// One row of a project file tree, split so the UI can style the guide
/// prefix (dim) apart from the name (dirs/files coloured differently).
#[derive(Debug, Clone)]
pub struct TreeEntry {
    pub prefix: String,
    pub name: String,
    pub is_dir: bool,
    pub path: PathBuf,
    pub depth: usize,
}

/// Structured variant of `project_tree` (same bounds and ordering).
pub fn project_tree_entries(root: &Path) -> Vec<TreeEntry> {
    project_tree_entries_deep(root, TREE_MAX_DEPTH, TREE_MAX_ENTRIES)
}

/// Deeper/larger variant used by the interactive tree browser.
pub fn project_tree_entries_deep(root: &Path, max_depth: u8, cap: usize) -> Vec<TreeEntry> {
    let mut entries: Vec<TreeEntry> = Vec::new();
    let mut truncated = false;
    collect_tree_entries(root, "", 1, max_depth, cap, &mut entries, &mut truncated);
    if truncated {
        entries.push(TreeEntry {
            prefix: String::new(),
            name: format!("… (truncated at {cap} entries)"),
            is_dir: false,
            path: root.to_path_buf(),
            depth: 0,
        });
    }
    entries
}

fn collect_tree_entries(
    dir: &Path,
    prefix: &str,
    depth: u8,
    max_depth: u8,
    cap: usize,
    entries: &mut Vec<TreeEntry>,
    truncated: &mut bool,
) {
    if *truncated {
        return;
    }
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    let mut visible: Vec<(bool, String, PathBuf)> = Vec::new();
    for entry in read_dir.filter_map(|entry| entry.ok()).take(1000) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir && is_tree_ignored(&name) {
            continue;
        }
        visible.push((is_dir, name, entry.path()));
    }
    visible.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));

    let total = visible.len();
    for (index, (is_dir, name, path)) in visible.into_iter().enumerate() {
        if entries.len() >= cap {
            *truncated = true;
            return;
        }
        let last = index + 1 == total;
        let connector = if last { "└── " } else { "├── " };
        entries.push(TreeEntry {
            prefix: format!("{prefix}{connector}"),
            name,
            is_dir,
            path: path.clone(),
            depth: depth as usize,
        });
        if is_dir && depth < max_depth {
            let extension = if last { "    " } else { "│   " };
            collect_tree_entries(
                &path,
                &format!("{prefix}{extension}"),
                depth + 1,
                max_depth,
                cap,
                entries,
                truncated,
            );
        }
    }
}

fn is_tree_ignored(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "target"
            | "node_modules"
            | "dist"
            | "build"
            | "out"
            | "vendor"
            | "__pycache__"
            | ".venv"
            | "venv"
    )
}

/// A recently modified file (by an AI tool or the user) inside a project,
/// or a tool config file itself.
#[derive(Debug, Clone)]
pub struct RecentFile {
    pub path: PathBuf,
    /// Project name, or tool name for config files.
    pub project: String,
    pub modified_ms: i64,
    pub size: u64,
}

fn modified_ms(path: &Path) -> Option<i64> {
    let metadata = fs::metadata(path).ok()?;
    let modified = metadata.modified().ok()?;
    let millis = modified.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
    Some(i64::try_from(millis).unwrap_or(i64::MAX))
}

/// Files changed in the last 30 days across the given projects (bounded
/// walk: depth <= 4, entry cap) plus the given config files, newest first.
pub fn recent_files(
    projects: &[ProjectEntry],
    configs: &[ConfigEntry],
    limit: usize,
) -> Vec<RecentFile> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    let cutoff = now_ms - 30 * 86_400_000;
    let mut out: Vec<RecentFile> = Vec::new();
    let mut visited: usize = 0;
    for project in projects {
        collect_recent(
            &project.path,
            &project.name,
            0,
            cutoff,
            &mut visited,
            &mut out,
        );
    }
    for config in configs {
        if let Ok(metadata) = fs::metadata(&config.path) {
            if let Some(ms) = modified_ms(&config.path) {
                if ms >= cutoff {
                    out.push(RecentFile {
                        path: config.path.clone(),
                        project: config.tool.clone(),
                        modified_ms: ms,
                        size: metadata.len(),
                    });
                }
            }
        }
    }
    out.sort_by_key(|file| std::cmp::Reverse(file.modified_ms));
    let mut seen: HashSet<PathBuf> = HashSet::new();
    out.retain(|file| {
        let key = file
            .path
            .canonicalize()
            .unwrap_or_else(|_| file.path.clone());
        seen.insert(key)
    });
    out.truncate(limit);
    out
}

fn collect_recent(
    dir: &Path,
    project: &str,
    depth: u8,
    cutoff_ms: i64,
    visited: &mut usize,
    out: &mut Vec<RecentFile>,
) {
    if *visited > 20_000 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|entry| entry.ok()) {
        *visited += 1;
        if *visited > 20_000 {
            return;
        }
        let path = entry.path();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            let name = entry.file_name().to_string_lossy().into_owned();
            if depth < 4 && !is_tree_ignored(&name) {
                collect_recent(&path, project, depth + 1, cutoff_ms, visited, out);
            }
            continue;
        }
        let Some(ms) = modified_ms(&path) else {
            continue;
        };
        if ms < cutoff_ms {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        out.push(RecentFile {
            path,
            project: project.to_string(),
            modified_ms: ms,
            size,
        });
    }
}

/// One-pass, shallow summary of a project: detected stack, package name,
/// language histogram (project root + `src/` only), entry points and the
/// current git branch. See the module note above for the cost bounds.
#[derive(Debug, Clone, Default)]
pub struct ProjectSummary {
    pub stack: Vec<String>,
    pub package_name: Option<String>,
    pub languages: Vec<(String, usize)>,
    pub entry_points: Vec<String>,
    pub git_branch: Option<String>,
}

pub fn quick_project_summary(project: &ProjectEntry) -> ProjectSummary {
    let root = &project.path;

    // Stack: derived from markers already collected during the scan (no I/O).
    let mut stack: Vec<String> = Vec::new();
    for marker in &project.markers {
        let label = match marker.as_str() {
            "Cargo.toml" => "Rust",
            "package.json" => "Node.js",
            "pyproject.toml" | "requirements.txt" => "Python",
            "go.mod" => "Go",
            "pom.xml" | "build.gradle" => "Java",
            _ => continue,
        };
        if !stack.iter().any(|existing| existing == label) {
            stack.push(label.to_string());
        }
    }

    // Languages: shallow histogram over the root and src/ only.
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut scanned = 0usize;
    let mut relative_paths: HashSet<String> = HashSet::new();
    for (dir_index, dir) in [root.clone(), root.join("src")].into_iter().enumerate() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(|entry| entry.ok()) {
            if scanned >= QUICK_MAX_ENTRIES {
                break;
            }
            scanned += 1;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if dir_index == 0 {
                relative_paths.insert(file_name);
            } else {
                relative_paths.insert(format!("src/{file_name}"));
            }
            if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
                *counts.entry(language_label(&ext.to_lowercase())).or_insert(0) += 1;
            }
        }
    }
    let mut languages: Vec<(String, usize)> = counts.into_iter().collect();
    languages.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    languages.truncate(6);

    const ENTRY_CANDIDATES: &[&str] = &[
        "src/main.rs",
        "src/main.py",
        "main.py",
        "app.py",
        "manage.py",
        "index.html",
        "src/index.ts",
        "src/index.js",
        "index.js",
        "main.go",
        "Program.cs",
        "src/Program.cs",
    ];
    let entry_points: Vec<String> = ENTRY_CANDIDATES
        .iter()
        .filter(|rel| relative_paths.contains(**rel))
        .map(|rel| rel.to_string())
        .collect();

    ProjectSummary {
        stack,
        package_name: package_name(root),
        languages,
        entry_points,
        git_branch: git_branch(root),
    }
}

fn language_label(ext: &str) -> String {
    let label = match ext {
        "rs" => "Rust",
        "py" => "Python",
        "js" | "mjs" | "cjs" | "jsx" => "JavaScript",
        "ts" | "tsx" => "TypeScript",
        "json" => "JSON",
        "jsonc" => "JSONC",
        "toml" => "TOML",
        "md" => "Markdown",
        "html" | "htm" => "HTML",
        "css" => "CSS",
        "scss" => "SCSS",
        "go" => "Go",
        "c" | "h" => "C/C++",
        "cpp" | "cc" | "cxx" => "C++",
        "cs" => "C#",
        "java" => "Java",
        "rb" => "Ruby",
        "sh" | "ps1" => "Shell",
        "yml" | "yaml" => "YAML",
        "xml" => "XML",
        "sql" => "SQL",
        other => return other.to_uppercase(),
    };
    label.to_string()
}

/// Package name from `package.json` (JSON parse) or `[package] name` in
/// `Cargo.toml` (capped, line-based). Small files only.
fn package_name(root: &Path) -> Option<String> {
    let package_json = root.join("package.json");
    if package_json.is_file() {
        if let Ok(text) = fs::read_to_string(&package_json) {
            if text.len() <= QUICK_MAX_PACKAGE_BYTES {
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(name) = value.get("name").and_then(|n| n.as_str()) {
                        if !name.is_empty() {
                            return Some(name.to_string());
                        }
                    }
                }
            }
        }
    }

    let cargo_toml = root.join("Cargo.toml");
    if cargo_toml.is_file() {
        let text = read_preview(&cargo_toml, 8192);
        let mut in_package = false;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_package = trimmed == "[package]";
                continue;
            }
            if in_package {
                if let Some(rest) = trimmed.strip_prefix("name") {
                    if let Some(value) = rest.trim_start().strip_prefix('=') {
                        let name = value.trim().trim_matches('"');
                        if !name.is_empty() {
                            return Some(name.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

/// Current git branch from `.git/HEAD` (a tiny file), or `detached <sha7>`.
fn git_branch(root: &Path) -> Option<String> {
    let text = fs::read_to_string(root.join(".git").join("HEAD")).ok()?;
    if text.len() > 1024 {
        return None;
    }
    let trimmed = text.trim();
    if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
        if !branch.is_empty() {
            return Some(branch.to_string());
        }
    }
    if trimmed.len() >= 7 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(format!("detached {}", &trimmed[..7]));
    }
    None
}

/// Bounded walk (depth <= 3) from a handful of sane roots. A directory that
/// looks like a project is collected and not descended into (avoids walking
/// `target/`, nested repos, ...).
pub fn scan_projects(home: &Path) -> Vec<ProjectEntry> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    for rel in ["Projects", "projects", "Desktop", "Documents", "dev", "src"] {
        let root = home.join(rel);
        if root.is_dir() {
            roots.push(root);
        }
    }

    let mut found: Vec<ProjectEntry> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for root in roots {
        collect_projects(&root, 0, &mut found, &mut seen);
        if found.len() >= MAX_PROJECTS {
            break;
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found.truncate(MAX_PROJECTS);
    found
}

fn collect_projects(
    dir: &Path,
    depth: u8,
    found: &mut Vec<ProjectEntry>,
    seen: &mut HashSet<PathBuf>,
) {
    if found.len() >= MAX_PROJECTS {
        return;
    }
    // One listing decides both "is this a project?" and its markers/rules.
    let listing = dir_listing(dir);
    let is_project = PROJECT_MARKERS
        .iter()
        .any(|marker| listing.names.contains(*marker));
    // The current-directory root itself counts as a project too.
    let is_root = depth == 0;
    if is_project && (is_root || !is_ignored_dir_name(dir_name(dir))) {
        let key = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        if seen.insert(key) {
            found.push(make_project_from_listing(
                dir.to_path_buf(),
                &listing.names,
                &listing.files,
            ));
        }
        return;
    }
    if depth >= 3 {
        return;
    }
    let mut subdirs = listing.subdirs;
    subdirs.sort();
    for subdir in subdirs {
        if is_ignored_dir_name(dir_name(&subdir)) {
            continue;
        }
        collect_projects(&subdir, depth + 1, found, seen);
        if found.len() >= MAX_PROJECTS {
            return;
        }
    }
}

fn dir_name(path: &Path) -> &str {
    path.file_name()
        .map(|n| n.to_str().unwrap_or(""))
        .unwrap_or("")
}

pub fn scan_skills(home: &Path) -> Vec<SkillEntry> {
    let mut roots: Vec<PathBuf> = SKILL_ROOTS_REL.iter().map(|rel| home.join(rel)).collect();
    if let Ok(cwd) = std::env::current_dir() {
        for rel in [".claude/skills", ".opencode/skills", "skills"] {
            roots.push(cwd.join(rel));
        }
    }

    let mut found: Vec<SkillEntry> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for root in roots {
        scan_skill_root(&root, &mut found, &mut seen);
    }
    // The bundled control skill always stays on top of the list.
    found.sort_by_key(|skill| (skill.name != "contexa-control", skill.name.to_lowercase()));
    found
}

fn scan_skill_root(root: &Path, found: &mut Vec<SkillEntry>, seen: &mut HashSet<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .collect();
    paths.sort();

    for path in paths {
        if path.is_dir() {
            // A skill is a directory holding a markdown entry file, or at
            // least some regular file (scripts).
            let preview = ["SKILL.md", "skill.md", "Skill.md", "README.md", "readme.md"]
                .iter()
                .map(|name| path.join(name))
                .find(|candidate| candidate.is_file())
                .or_else(|| first_file_with_extensions(&path, &["md"]))
                .or_else(|| first_file_with_extensions(&path, &["sh", "ps1", "py", "js", "ts"]));
            let Some(preview) = preview else { continue };
            let key = path.canonicalize().unwrap_or_else(|_| path.clone());
            if !seen.insert(key) {
                continue;
            }
            let name = dir_name(&path).to_string();
            let description = skill_description(&preview);
            let category = skill_frontmatter_value(&preview, "category");
            let author = skill_frontmatter_value(&preview, "author");
            found.push(SkillEntry {
                name,
                path,
                preview_path: preview,
                description,
                category,
                author,
                enabled: true,
            });
        } else if path.is_file() {
            let is_skill_file = path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| matches!(ext, "md" | "sh" | "ps1" | "py" | "js" | "ts"))
                .unwrap_or(false);
            if !is_skill_file {
                continue;
            }
            let key = path.canonicalize().unwrap_or_else(|_| path.clone());
            if !seen.insert(key) {
                continue;
            }
            let name = path
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            let description = skill_description(&path);
            let category = skill_frontmatter_value(&path, "category");
            let author = skill_frontmatter_value(&path, "author");
            found.push(SkillEntry {
                name,
                path: path.clone(),
                preview_path: path,
                description,
                category,
                author,
                enabled: true,
            });
        }
    }
}

fn first_file_with_extensions(dir: &Path, extensions: &[&str]) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    files.into_iter().find(|path| {
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| extensions.contains(&ext))
            .unwrap_or(false)
    })
}

/// Description from a skill file: frontmatter `description:` if present,
/// otherwise the first heading is skipped and the first prose line is used.
/// Reads at most `max_bytes` of a text file (skill frontmatter lives at
/// the top; whole-file reads of large skill files are wasted work).
fn read_text_capped(path: &Path, max_bytes: usize) -> String {
    use std::io::Read;
    let Ok(mut file) = fs::File::open(path) else {
        return String::new();
    };
    let mut buf: Vec<u8> = Vec::new();
    let _ = file.by_ref().take(max_bytes as u64).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

fn skill_description(path: &Path) -> Option<String> {
    let text = read_text_capped(path, 8192);
    const MAX_LEN: usize = 160;
    let mut in_frontmatter = false;
    let mut first_line = true;

    for line in text.lines().take(48) {
        let trimmed = line.trim();
        if first_line && trimmed == "---" {
            in_frontmatter = true;
            first_line = false;
            continue;
        }
        first_line = false;
        if in_frontmatter {
            if trimmed == "---" {
                in_frontmatter = false;
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("description:") {
                let value = rest.trim().trim_matches('"').trim_matches('\'');
                if !value.is_empty() {
                    return Some(truncate_str(value, MAX_LEN));
                }
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        return Some(truncate_str(trimmed, MAX_LEN));
    }
    None
}

/// One `key: value` pair from a skill file's YAML frontmatter.
fn skill_frontmatter_value(path: &Path, key: &str) -> Option<String> {
    let text = read_text_capped(path, 8192);
    let prefix = format!("{key}:");
    let mut in_frontmatter = false;
    let mut first_line = true;
    for line in text.lines().take(48) {
        let trimmed = line.trim();
        if first_line && trimmed == "---" {
            in_frontmatter = true;
            first_line = false;
            continue;
        }
        first_line = false;
        if !in_frontmatter {
            break;
        }
        if trimmed == "---" {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix(&prefix) {
            let value = rest.trim().trim_matches('"').trim_matches('\'');
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn truncate_str(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        value.to_string()
    } else {
        let mut out: String = value.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

fn truncate_bytes(value: &str, max_bytes: usize) -> &str {
    if value.len() <= max_bytes {
        return value;
    }
    let mut end = max_bytes;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

/// Config file contents for display. JSON is pretty-printed; everything else
/// is shown raw. Oversized files are truncated instead of loading fully.
pub fn read_config(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => {
            let text = text.replace("\r\n", "\n");
            if text.len() > MAX_CONFIG_BYTES {
                return format!(
                    "{}\n\n… (truncated at {} KiB)\n",
                    truncate_bytes(&text, MAX_CONFIG_BYTES),
                    MAX_CONFIG_BYTES / 1024
                );
            }
            let is_json = path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("json") || ext.eq_ignore_ascii_case("jsonc"))
                .unwrap_or(false);
            if is_json {
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Ok(pretty) = serde_json::to_string_pretty(&value) {
                        return pretty;
                    }
                }
            }
            text
        }
        Err(err) => format!("(could not read file: {err})"),
    }
}

/// Bounded text preview for project rules / memory and skill files.
pub fn read_preview(path: &Path, max_bytes: usize) -> String {
    match fs::read_to_string(path) {
        Ok(text) => {
            let text = text.replace("\r\n", "\n");
            if text.len() > max_bytes {
                format!(
                    "{}\n\n… (preview truncated)",
                    truncate_bytes(&text, max_bytes)
                )
            } else {
                text
            }
        }
        Err(err) => format!("(could not read file: {err})"),
    }
}

// --- Local token usage ------------------------------------------------------
//
// Aggregates token consumption from the JSONL transcripts / databases that
// AI tools leave on disk, bucketed by UTC day:
//   * Claude Code  ~/.claude/projects/**/*.jsonl   (message.usage)
//   * Codex CLI    ~/.codex/sessions/**/*.jsonl    (token_count events)
//   * OpenCode     ~/.local/share/opencode/opencode.db (SQLite, see below)
//                  with a legacy storage/*.json fallback
//   * Gemini CLI   ~/.gemini/tmp/**/chats/*.jsonl  (tokens field)
// Aider keeps no structured local usage log, so it is not included.
// Loading is lazy (only when the Tokens pane is shown) and every source is
// bounded: capped file counts, streamed line-by-line JSONL, size-capped
// single-file reads.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct TokenTotals {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

impl TokenTotals {
    pub fn total(self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }

    pub fn is_zero(self) -> bool {
        self.total() == 0
    }

    pub fn add(&mut self, other: TokenTotals) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
    }
}

#[derive(Debug, Clone, Default)]
pub struct TokenUsageReport {
    /// UTC day (`YYYY-MM-DD`) -> totals across all tools.
    pub days: BTreeMap<String, TokenTotals>,
    /// Tool name -> all-time totals.
    pub tool_totals: BTreeMap<String, TokenTotals>,
    /// Model key (`provider/model`) -> per-day totals.
    pub model_days: BTreeMap<String, BTreeMap<String, TokenTotals>>,
    /// Model key -> display info (model, provider, company, tool).
    pub model_info: BTreeMap<String, ModelInfo>,
    pub files_scanned: usize,
    pub entries: usize,
}

/// Per-entry model attribution as recorded by a tool's log.
#[derive(Debug, Clone)]
pub struct ModelUsage {
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelInfo {
    pub model: String,
    pub provider: String,
    pub company: String,
    pub tool: String,
}

fn model_key(provider: &str, model: &str) -> String {
    if provider.is_empty() || provider.eq_ignore_ascii_case(model) {
        model.to_string()
    } else {
        format!("{provider}/{model}")
    }
}

/// Vendor/company behind a model, derived from provider + model ids
/// (e.g. OpenCode's Zen router) with tool-based fallbacks.
pub fn company_for_model(provider: &str, model: &str, tool: &str) -> String {
    let p = provider.to_lowercase();
    let m = model.to_lowercase();
    let has = |needle: &str| p.contains(needle) || m.contains(needle);
    if has("anthropic") || m.starts_with("claude") {
        "Anthropic"
    } else if has("openai")
        || m.starts_with("gpt")
        || m.starts_with("o1")
        || m.starts_with("o3")
        || m.starts_with("o4")
        || m.contains("codex")
    {
        "OpenAI"
    } else if has("google") || m.starts_with("gemini") {
        "Google"
    } else if has("xai") || m.starts_with("grok") {
        "xAI"
    } else if has("mistral") {
        "Mistral"
    } else if has("deepseek") {
        "DeepSeek"
    } else if has("meta") || m.contains("llama") {
        "Meta"
    } else if m.starts_with("glm") {
        "Z.AI"
    } else if has("minimax") {
        "MiniMax"
    } else if has("moonshot") || m.starts_with("kimi") {
        "Moonshot AI"
    } else if m.starts_with("qwen") {
        "Alibaba"
    } else if !provider.is_empty()
        && p != "opencode"
        && !matches!(
            tool,
            "Claude Code"
                | "Claude Desktop"
                | "Codex CLI"
                | "Gemini CLI"
                | "Antigravity IDE"
                | "Antigravity CLI"
        )
    {
        // Genuine provider id (anthropic/openai/... beyond the cases above);
        // "opencode" is a router and the tools above have reliable
        // tool-based companies, so those fall through to the tool rules.
        let mut chars = provider.chars();
        return match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => provider.to_string(),
        };
    } else {
        return match tool {
            "Claude Code" | "Claude Desktop" => "Anthropic".to_string(),
            "Codex CLI" => "OpenAI".to_string(),
            "Gemini CLI" | "Antigravity IDE" | "Antigravity CLI" => "Google".to_string(),
            "OpenCode" => "OpenCode".to_string(),
            _ => "Unknown".to_string(),
        };
    }
    .to_string()
}

impl TokenUsageReport {
    pub fn total(&self) -> TokenTotals {
        let mut total = TokenTotals::default();
        for day in self.days.values() {
            total.add(*day);
        }
        total
    }

    fn record(&mut self, tool: &str, day: String, totals: TokenTotals) {
        self.record_full(tool, day, totals, None);
    }

    fn record_full(
        &mut self,
        tool: &str,
        day: String,
        totals: TokenTotals,
        model: Option<&ModelUsage>,
    ) {
        if totals.is_zero() {
            return;
        }
        self.entries += 1;
        self.days.entry(day.clone()).or_default().add(totals);
        self.tool_totals.entry(tool.to_string()).or_default().add(totals);
        if let Some(model) = model {
            if model.model.is_empty() {
                return;
            }
            let key = model_key(&model.provider, &model.model);
            self.model_days
                .entry(key.clone())
                .or_default()
                .entry(day)
                .or_default()
                .add(totals);
            self.model_info.entry(key).or_insert_with(|| ModelInfo {
                model: model.model.clone(),
                provider: model.provider.clone(),
                company: company_for_model(&model.provider, &model.model, tool),
                tool: tool.to_string(),
            });
        }
    }
}

/// Compact count for table cells: `1234` -> `"1.2K"`, `586543000` -> `"586.5M"`.
pub fn format_count_short(n: u64) -> String {
    fn scaled(n: u64, divisor: f64, suffix: &str) -> String {
        let value = n as f64 / divisor;
        if value.fract() == 0.0 {
            format!("{}{suffix}", value as u64)
        } else {
            format!("{value:.1}{suffix}")
        }
    }
    if n < 1_000 {
        n.to_string()
    } else if n < 1_000_000 {
        scaled(n, 1_000.0, "K")
    } else if n < 1_000_000_000 {
        scaled(n, 1_000_000.0, "M")
    } else {
        scaled(n, 1_000_000_000.0, "B")
    }
}

/// `1234567` -> `"1,234,567"`.
pub fn format_count(mut n: u64) -> String {
    if n < 1000 {
        return n.to_string();
    }
    let mut parts: Vec<String> = Vec::new();
    while n > 0 {
        let chunk = n % 1000;
        if n >= 1000 {
            parts.push(format!("{chunk:03}"));
        } else {
            parts.push(chunk.to_string());
        }
        n /= 1000;
    }
    parts.reverse();
    parts.join(",")
}

// Calendar helpers (Howard Hinnant's civil-date algorithms), so day/week
// bucketing needs no date crate.

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

pub fn date_from_epoch_ms(ms: i64) -> String {
    let (y, m, d) = civil_from_days(ms.div_euclid(86_400_000));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Validates and extracts the `YYYY-MM-DD` prefix of an ISO-8601 timestamp.
fn iso_day(timestamp: &str) -> Option<String> {
    let bytes = timestamp.as_bytes();
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let digits = |range: std::ops::Range<usize>| bytes[range].iter().all(|b| b.is_ascii_digit());
    if !digits(0..4) || !digits(5..7) || !digits(8..10) {
        return None;
    }
    let month: u32 = timestamp[5..7].parse().ok()?;
    let day: u32 = timestamp[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(timestamp[..10].to_string())
}

fn u64_field(value: &serde_json::Value, key: &str) -> u64 {
    value.get(key).and_then(|v| v.as_u64()).unwrap_or(0)
}

fn dedup_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    paths
        .into_iter()
        .filter(|path| {
            let key = path.canonicalize().unwrap_or_else(|_| path.clone());
            seen.insert(key)
        })
        .collect()
}

fn collect_files(root: &Path, extensions: &[&str], max_depth: u8, cap: usize) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    collect_files_into(root, extensions, 0, max_depth, cap, &mut out);
    out.sort();
    out
}

fn collect_files_into(
    dir: &Path,
    extensions: &[&str],
    depth: u8,
    max_depth: u8,
    cap: usize,
    out: &mut Vec<PathBuf>,
) {
    if out.len() >= cap {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in entries.filter_map(|entry| entry.ok()) {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_tree_ignored(&name) {
                subdirs.push(path);
            }
        } else if path.is_file() {
            let ext_ok = path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| extensions.iter().any(|e| ext.eq_ignore_ascii_case(e)))
                .unwrap_or(false);
            if ext_ok {
                out.push(path);
                if out.len() >= cap {
                    return;
                }
            }
        }
    }
    if depth < max_depth {
        subdirs.sort();
        for subdir in subdirs {
            collect_files_into(&subdir, extensions, depth + 1, max_depth, cap, out);
            if out.len() >= cap {
                return;
            }
        }
    }
}

/// Streams a JSONL file line by line (never loads it whole). Lines over
/// 2 MiB and unparseable lines are skipped. `needles` is a cheap prefilter:
/// lines containing none of them are never JSON-parsed (big transcripts
/// become much faster to scan).
fn for_each_jsonl<F: FnMut(&serde_json::Value)>(
    path: &Path,
    needles: &[&str],
    mut on_value: F,
) {
    let Ok(file) = fs::File::open(path) else {
        return;
    };
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                if line.len() > 2_000_000 {
                    continue;
                }
                if !needles.is_empty() && !needles.iter().any(|n| line.contains(n)) {
                    continue;
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
                    on_value(&value);
                }
            }
        }
    }
}

pub fn load_token_usage(home: &Path, project_roots: &[PathBuf]) -> TokenUsageReport {
    let mut report = TokenUsageReport::default();
    scan_claude(&mut report, home);
    scan_codex(&mut report, home);
    scan_opencode(&mut report, home);
    scan_gemini(&mut report, home);
    scan_antigravity(&mut report, home);
    scan_aider_histories(&mut report, project_roots);
    report
}

/// Antigravity (IDE desktop app and the `agy` CLI) records every agent
/// step in `brain/<conversation>/.system_generated/logs/transcript.jsonl`
/// with per-step `model` + `input_tokens` / `output_tokens` /
/// `cache_read_tokens` and an ISO `created_at`. The `chunks/` directory
/// next to it holds the same transcript split into 100 KiB pieces and
/// `transcript_full.jsonl` is a fuller copy of the same steps — reading
/// those too would double-count, so only `transcript.jsonl` is parsed
/// (depth-limited collection also keeps `chunks/` out). Steps are
/// deduplicated by `step_index` within a file.
fn scan_antigravity(report: &mut TokenUsageReport, home: &Path) {
    let roots: [(PathBuf, &str); 2] = [
        (
            home.join(".gemini").join("antigravity").join("brain"),
            "Antigravity IDE",
        ),
        (
            home.join(".gemini")
                .join("antigravity-cli")
                .join("brain"),
            "Antigravity CLI",
        ),
    ];
    for (brain_root, tool) in &roots {
        for file in collect_files(brain_root, &["jsonl"], 3, 2000) {
            let is_transcript = file
                .file_name()
                .map(|name| name == "transcript.jsonl")
                .unwrap_or(false);
            if !is_transcript {
                continue;
            }
            report.files_scanned += 1;
            let mut seen_steps: HashSet<i64> = HashSet::new();
            let mut last_model: Option<String> = None;
            for_each_jsonl(
                &file,
                &["\"input_tokens\"", "\"output_tokens\""],
                &mut |value: &serde_json::Value| {
                    if let Some(model) = value
                        .get("model")
                        .and_then(|m| m.as_str())
                        .filter(|m| !m.is_empty())
                    {
                        last_model = Some(model.to_string());
                    }
                    let Some(day) = value
                        .get("created_at")
                        .and_then(|t| t.as_str())
                        .and_then(iso_day)
                    else {
                        return;
                    };
                    if let Some(step) =
                        value.get("step_index").and_then(|s| s.as_i64())
                    {
                        if !seen_steps.insert(step) {
                            return;
                        }
                    }
                    let totals = TokenTotals {
                        input: u64_field(value, "input_tokens"),
                        output: u64_field(value, "output_tokens"),
                        cache_read: u64_field(value, "cache_read_tokens")
                            + u64_field(value, "cached_tokens"),
                        cache_write: u64_field(value, "cache_write_tokens")
                            + u64_field(value, "cache_creation_tokens"),
                    };
                    if totals.is_zero() {
                        return;
                    }
                    // Provider is tool-specific so the same Gemini model
                    // used from the IDE and the CLI stays two rows (with
                    // the right tool) in the per-model breakdown instead
                    // of merging under whichever tool was scanned first.
                    let model = last_model.as_ref().map(|model| ModelUsage {
                        provider: if *tool == "Antigravity IDE" {
                            "antigravity-ide".to_string()
                        } else {
                            "antigravity-cli".to_string()
                        },
                        model: model.clone(),
                    });
                    report.record_full(tool, day, totals, model.as_ref());
                },
            );
        }
    }
}

/// Line/heading counts of a project memory file (for the detail pane).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryStats {
    pub lines: usize,
    pub headings: usize,
}

pub fn project_memory_stats(path: &Path) -> Option<MemoryStats> {
    let text = read_text_capped(path, 1_000_000);
    if text.is_empty() && !path.is_file() {
        return None;
    }
    let mut lines = 0usize;
    let mut headings = 0usize;
    for line in text.lines() {
        lines += 1;
        if line.trim_start().starts_with('#') {
            headings += 1;
        }
    }
    Some(MemoryStats { lines, headings })
}

/// Skeleton written when a project has no memory file yet (`m` key).
/// Includes a design-system section so agents record visual tokens in
/// one canonical place instead of inventing them per task.
fn project_memory_skeleton(project_dir: &Path) -> String {
    let title = project_dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Project".to_string());
    format!(
        "# {title} — project memory\n\n\
         _Read by agents before working here. Keep it short and current._\n\n\
         ## Overview\n\n\
         ## Stack & entry points\n\n\
         ## Architecture\n\n\
         ## Conventions\n\n\
         ## Design system\n\n\
         - Colours:\n\
         - Typography:\n\
         - Spacing & layout:\n\
         - Components / UI rules:\n\n\
         ## Decisions\n\n\
         ## TODO / known issues\n"
    )
}

/// Returns the project's memory file (`.contexa/memory.md` or `memory.md`
/// when one already exists), creating `.contexa/memory.md` with a
/// skeleton otherwise. The bool is `true` when a new file was created.
pub fn ensure_project_memory(project_dir: &Path) -> Result<(PathBuf, bool), String> {
    for rel in [".contexa/memory.md", "memory.md"] {
        let candidate = project_dir.join(rel);
        if candidate.is_file() {
            return Ok((candidate, false));
        }
    }
    let dir = project_dir.join(".contexa");
    fs::create_dir_all(&dir)
        .map_err(|err| format!("nie można utworzyć {}: {err}", dir.display()))?;
    let file = dir.join("memory.md");
    if file.is_file() {
        return Ok((file, false));
    }
    fs::write(&file, project_memory_skeleton(project_dir))
        .map_err(|err| format!("nie można zapisać {}: {err}", file.display()))?;
    Ok((file, true))
}

/// Aider keeps no structured usage log, but its chat histories contain
/// per-turn `Tokens: X sent, Y received` lines. They have no timestamps,
/// so usage is attributed to the history file's last-modified day.
fn scan_aider_histories(report: &mut TokenUsageReport, project_roots: &[PathBuf]) {
    for root in project_roots {
        for file in collect_files(root, &["md"], 2, 50) {
            let is_history = file
                .file_name()
                .map(|name| name == ".aider.chat.history.md")
                .unwrap_or(false);
            if !is_history {
                continue;
            }
            report.files_scanned += 1;
            let Some(day) = modified_ms(&file).map(date_from_epoch_ms) else {
                continue;
            };
            let text = read_text_capped(&file, 2_000_000);
            for line in text.lines() {
                let Some(idx) = line.find("Tokens:") else {
                    continue;
                };
                let segment = line[idx + 7..]
                    .split("Total cost")
                    .next()
                    .unwrap_or("");
                let amounts: Vec<f64> = segment
                    .split_whitespace()
                    .filter_map(parse_aider_amount)
                    .collect();
                if amounts.len() >= 2 {
                    report.record(
                        "Aider",
                        day.clone(),
                        TokenTotals {
                            input: amounts[0] as u64,
                            output: amounts[1] as u64,
                            cache_read: 0,
                            cache_write: 0,
                        },
                    );
                }
            }
        }
    }
}

fn parse_aider_amount(token: &str) -> Option<f64> {
    let token = token.trim().trim_end_matches(',');
    let (number, multiplier) = match token.chars().last() {
        Some('k') | Some('K') => (&token[..token.len() - 1], 1_000.0),
        Some('M') => (&token[..token.len() - 1], 1_000_000.0),
        _ => (token, 1.0),
    };
    let number: String = number
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    number.parse::<f64>().ok().map(|value| value * multiplier)
}

fn scan_claude(report: &mut TokenUsageReport, home: &Path) {
    let mut roots = vec![home.join(".claude").join("projects")];
    if let Some(dir) = env_path("CLAUDE_CONFIG_DIR") {
        roots.push(dir.join("projects"));
    }
    // One assistant message can appear in several transcript lines (stream
    // snapshots / resumed sessions). Snapshots grow monotonically, so per
    // message id we keep the largest usage seen and record it once.
    let mut by_id: HashMap<String, (String, TokenTotals, Option<ModelUsage>)> =
        HashMap::new();
    for root in dedup_paths(roots) {
        for file in collect_files(&root, &["jsonl"], 3, 2000) {
            report.files_scanned += 1;
            for_each_jsonl(&file, &["\"usage\""], &mut |value: &serde_json::Value| {
                let Some(day) = value
                    .get("timestamp")
                    .and_then(|t| t.as_str())
                    .and_then(iso_day)
                else {
                    return;
                };
                let Some(message) = value.get("message") else {
                    return;
                };
                let Some(usage) = message.get("usage") else {
                    return;
                };
                let model = message
                    .get("model")
                    .and_then(|m| m.as_str())
                    .filter(|m| !m.is_empty())
                    .map(|m| ModelUsage {
                        provider: "anthropic".to_string(),
                        model: m.to_string(),
                    });
                let totals = TokenTotals {
                    input: u64_field(usage, "input_tokens"),
                    output: u64_field(usage, "output_tokens"),
                    cache_read: u64_field(usage, "cache_read_input_tokens"),
                    cache_write: u64_field(usage, "cache_creation_input_tokens"),
                };
                match message.get("id").and_then(|id| id.as_str()) {
                    Some(id) => {
                        let entry =
                            by_id.entry(id.to_string()).or_insert_with(|| {
                                (day.clone(), totals, model.clone())
                            });
                        entry.1.input = entry.1.input.max(totals.input);
                        entry.1.output = entry.1.output.max(totals.output);
                        entry.1.cache_read = entry.1.cache_read.max(totals.cache_read);
                        entry.1.cache_write = entry.1.cache_write.max(totals.cache_write);
                        if entry.2.is_none() {
                            entry.2 = model.clone();
                        }
                    }
                    None => report.record_full("Claude Code", day, totals, model.as_ref()),
                }
            });
        }
    }

    for (day, totals, model) in by_id.into_values() {
        report.record_full("Claude Code", day, totals, model.as_ref());
    }
}

fn codex_usage_tuple(usage: &serde_json::Value) -> (u64, u64, u64) {
    (
        u64_field(usage, "input_tokens"),
        u64_field(usage, "cached_input_tokens"),
        u64_field(usage, "output_tokens"),
    )
}

fn scan_codex(report: &mut TokenUsageReport, home: &Path) {
    let mut roots = vec![
        home.join(".codex").join("sessions"),
        home.join(".codex").join("archived_sessions"),
    ];
    if let Some(dir) = env_path("CODEX_HOME") {
        roots.push(dir.join("sessions"));
        roots.push(dir.join("archived_sessions"));
    }
    for root in dedup_paths(roots) {
        for file in collect_files(&root, &["jsonl"], 3, 2000) {
            report.files_scanned += 1;
            // (input, cached, output) cumulative totals from the previous
            // token_count event in this file, for delta fallback.
            let mut previous: Option<(u64, u64, u64)> = None;
            // Model from the latest turn_context event in this file.
            let mut current_model: Option<String> = None;
            for_each_jsonl(
                &file,
                &["\"token_count\"", "\"turn_context\""],
                &mut |value: &serde_json::Value| {
                let Some(payload) = value.get("payload") else {
                    return;
                };
                let payload_type = payload.get("type").and_then(|t| t.as_str());
                let top_type = value.get("type").and_then(|t| t.as_str());
                if payload_type == Some("turn_context") || top_type == Some("turn_context") {
                    if let Some(model) =
                        payload.get("model").and_then(|m| m.as_str())
                    {
                        if !model.is_empty() {
                            current_model = Some(model.to_string());
                        }
                    }
                }
                if payload.get("type").and_then(|t| t.as_str()) != Some("token_count") {
                    return;
                }
                let Some(day) = value
                    .get("timestamp")
                    .and_then(|t| t.as_str())
                    .and_then(iso_day)
                else {
                    return;
                };
                let Some(info) = payload.get("info") else {
                    return;
                };
                let cumulative = info.get("total_token_usage").map(codex_usage_tuple);
                let totals = match info.get("last_token_usage") {
                    Some(last) => {
                        let (input, cached, output) = codex_usage_tuple(last);
                        TokenTotals {
                            input,
                            output,
                            cache_read: cached,
                            cache_write: 0,
                        }
                    }
                    None => match (cumulative, previous) {
                        (Some(cur), Some(prev)) => TokenTotals {
                            input: cur.0.saturating_sub(prev.0),
                            output: cur.2.saturating_sub(prev.2),
                            cache_read: cur.1.saturating_sub(prev.1),
                            cache_write: 0,
                        },
                        _ => TokenTotals::default(),
                    },
                };
                if let Some(cur) = cumulative {
                    previous = Some(cur);
                }
                let model_usage = current_model.as_ref().map(|model| ModelUsage {
                    provider: "openai".to_string(),
                    model: model.clone(),
                });
                report.record_full("Codex CLI", day, totals, model_usage.as_ref());
            });
        }
    }
}

fn scan_gemini(report: &mut TokenUsageReport, home: &Path) {
    let root = home.join(".gemini").join("tmp");
    for file in collect_files(&root, &["jsonl"], 3, 2000) {
        report.files_scanned += 1;
        for_each_jsonl(
            &file,
            &["\"tokens\"", "\"inputTokens\"", "\"usage\""],
            &mut |value: &serde_json::Value| {
            let tokens = value.get("tokens").or_else(|| value.get("usage"));
            let field = |keys: &[&str]| -> u64 {
                if let Some(tokens) = tokens {
                    for key in keys {
                        let found = u64_field(tokens, key);
                        if found > 0 {
                            return found;
                        }
                    }
                }
                for key in keys {
                    let found = u64_field(value, key);
                    if found > 0 {
                        return found;
                    }
                }
                0
            };
            let Some(day) = value
                .get("timestamp")
                .and_then(|t| t.as_str())
                .and_then(iso_day)
            else {
                return;
            };
            let model = value
                .get("model")
                .or_else(|| value.get("modelId"))
                .and_then(|m| m.as_str())
                .filter(|m| !m.is_empty())
                .map(|m| ModelUsage {
                    provider: "google".to_string(),
                    model: m.to_string(),
                });
            report.record_full(
                "Gemini CLI",
                day,
                TokenTotals {
                    input: field(&["input", "inputTokens", "promptTokens"]),
                    output: field(&["output", "outputTokens", "completionTokens"]),
                    cache_read: field(&["cached", "cacheRead", "cachedInputTokens"]),
                    cache_write: 0,
                },
                model.as_ref(),
            );
        });
    }
}

fn opencode_tokens(tokens: &serde_json::Value) -> TokenTotals {
    let cache = tokens.get("cache");
    TokenTotals {
        input: u64_field(tokens, "input"),
        // Reasoning tokens are generated output too, stored separately.
        output: u64_field(tokens, "output") + u64_field(tokens, "reasoning"),
        cache_read: cache.map(|c| u64_field(c, "read")).unwrap_or(0),
        cache_write: cache.map(|c| u64_field(c, "write")).unwrap_or(0),
    }
}

fn scan_opencode(report: &mut TokenUsageReport, home: &Path) {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(xdg_data) = env_path("XDG_DATA_HOME") {
        roots.push(xdg_data.join("opencode"));
    }
    roots.push(home.join(".local").join("share").join("opencode"));
    if let Some(data_dir) = dirs::data_dir() {
        roots.push(data_dir.join("opencode"));
    }
    let roots = dedup_paths(roots);

    let mut any_from_db = false;
    for root in &roots {
        let db_path = root.join("opencode.db");
        if db_path.is_file() && scan_opencode_db(report, &db_path) {
            any_from_db = true;
        }
    }
    if any_from_db {
        return;
    }

    // Legacy installs: one JSON file per message under storage/message/.
    for root in &roots {
        let message_root = root.join("storage").join("message");
        for file in collect_files(&message_root, &["json"], 2, 5000) {
            report.files_scanned += 1;
            let Ok(metadata) = fs::metadata(&file) else {
                continue;
            };
            if metadata.len() > 1_000_000 {
                continue;
            }
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
                continue;
            };
            let Some(tokens) = value.get("tokens") else {
                continue;
            };
            let Some(created) = value
                .get("time")
                .and_then(|t| t.get("created"))
                .and_then(|c| c.as_i64())
            else {
                continue;
            };
            let model_id = value
                .get("modelID")
                .and_then(|m| m.as_str())
                .or_else(|| {
                    value.get("model").and_then(|m| {
                        m.get("id")
                            .or_else(|| m.get("modelID"))
                            .and_then(|id| id.as_str())
                    })
                });
            let provider_id = value
                .get("providerID")
                .and_then(|p| p.as_str())
                .or_else(|| {
                    value
                        .get("model")
                        .and_then(|m| m.get("providerID"))
                        .and_then(|p| p.as_str())
                })
                .unwrap_or_default();
            let model = model_id
                .filter(|m| !m.is_empty())
                .map(|m| ModelUsage {
                    provider: provider_id.to_string(),
                    model: m.to_string(),
                });
            report.record_full(
                "OpenCode",
                date_from_epoch_ms(created),
                opencode_tokens(tokens),
                model.as_ref(),
            );
        }
    }
}

#[cfg(any(windows, unix))]
fn scan_opencode_db(report: &mut TokenUsageReport, db_path: &Path) -> bool {
    opencode_sqlite::scan_db(report, db_path)
}

#[cfg(not(any(windows, unix)))]
fn scan_opencode_db(_report: &mut TokenUsageReport, _db_path: &Path) -> bool {
    false
}

/// Minimal read-only SQLite reader for OpenCode's `opencode.db`, loaded
/// dynamically from the system SQLite library (`winsqlite3.dll` on
/// Windows, `libsqlite3` on macOS/Linux — all export the standard C API)
/// — no C compiler and no extra crate needed. Falls back gracefully
/// (returns false) when the library or tables are absent.
#[cfg(any(windows, unix))]
mod opencode_sqlite {
    use super::{date_from_epoch_ms, opencode_tokens, ModelUsage, TokenTotals, TokenUsageReport};
    use std::collections::HashSet;
    use std::ffi::{c_char, c_void, CString};
    use std::path::Path;

    type OpenV2 =
        unsafe extern "C" fn(*const c_char, *mut *mut c_void, i32, *const c_char) -> i32;
    type PrepareV2 = unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        i32,
        *mut *mut c_void,
        *mut *const c_char,
    ) -> i32;
    type Step = unsafe extern "C" fn(*mut c_void) -> i32;
    type Finalize = unsafe extern "C" fn(*mut c_void) -> i32;
    type Close = unsafe extern "C" fn(*mut c_void) -> i32;
    type ColumnInt64 = unsafe extern "C" fn(*mut c_void, i32) -> i64;
    type ColumnText = unsafe extern "C" fn(*mut c_void, i32) -> *const c_char;
    type BusyTimeout = unsafe extern "C" fn(*mut c_void, i32) -> i32;

    #[cfg(windows)]
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
    }

    #[cfg(unix)]
    extern "C" {
        fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> i32;
    }

    /// System SQLite library file names to try, per platform.
    fn sqlite_library_candidates() -> [&'static str; 2] {
        #[cfg(windows)]
        {
            ["winsqlite3.dll", "sqlite3.dll"]
        }
        #[cfg(target_os = "macos")]
        {
            ["libsqlite3.dylib", "/usr/lib/libsqlite3.dylib"]
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            ["libsqlite3.so.0", "libsqlite3.so"]
        }
    }

    fn load_library(name: &str) -> *mut c_void {
        #[cfg(windows)]
        {
            let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe { LoadLibraryW(wide.as_ptr()) }
        }
        #[cfg(unix)]
        {
            const RTLD_NOW: i32 = 2;
            match CString::new(name) {
                Ok(c_name) => unsafe { dlopen(c_name.as_ptr(), RTLD_NOW) },
                Err(_) => std::ptr::null_mut(),
            }
        }
    }

    fn unload_library(module: *mut c_void) {
        #[cfg(windows)]
        unsafe {
            FreeLibrary(module);
        }
        #[cfg(unix)]
        unsafe {
            dlclose(module);
        }
    }

    fn symbol(module: *mut c_void, name: &str) -> *mut c_void {
        let Ok(c_name) = CString::new(name) else {
            return std::ptr::null_mut();
        };
        #[cfg(windows)]
        {
            unsafe { GetProcAddress(module, c_name.as_ptr()) }
        }
        #[cfg(unix)]
        {
            unsafe { dlsym(module, c_name.as_ptr()) }
        }
    }

    #[derive(Clone, Copy)]
    struct Api {
        open_v2: OpenV2,
        prepare_v2: PrepareV2,
        step: Step,
        finalize: Finalize,
        close: Close,
        column_int64: ColumnInt64,
        column_text: ColumnText,
        busy_timeout: Option<BusyTimeout>,
    }

    fn load<T>(module: *mut c_void, name: &str) -> Option<T>
    where
        T: Copy,
    {
        let ptr = symbol(module, name);
        if ptr.is_null() {
            return None;
        }
        Some(unsafe { std::mem::transmute_copy(&ptr) })
    }

    fn load_api(module: *mut c_void) -> Option<Api> {
        Some(Api {
            open_v2: load(module, "sqlite3_open_v2")?,
            prepare_v2: load(module, "sqlite3_prepare_v2")?,
            step: load(module, "sqlite3_step")?,
            finalize: load(module, "sqlite3_finalize")?,
            close: load(module, "sqlite3_close")?,
            column_int64: load(module, "sqlite3_column_int64")?,
            column_text: load(module, "sqlite3_column_text")?,
            busy_timeout: load(module, "sqlite3_busy_timeout"),
        })
    }

    struct Row(*mut c_void, Api);

    impl Row {
        fn int64(&self, index: i32) -> i64 {
            unsafe { (self.1.column_int64)(self.0, index) }
        }
        fn text(&self, index: i32) -> Option<String> {
            let ptr = unsafe { (self.1.column_text)(self.0, index) };
            if ptr.is_null() {
                None
            } else {
                Some(unsafe { std::ffi::CStr::from_ptr(ptr) }.to_string_lossy().into_owned())
            }
        }
    }

    struct Db {
        api: Api,
        module: *mut c_void,
        db: *mut c_void,
    }

    impl Db {
        fn open_readonly(path: &Path) -> Option<Self> {
            let c_path = CString::new(path.to_string_lossy().into_owned()).ok()?;
            // SQLITE_OPEN_READONLY | SQLITE_OPEN_FULLMUTEX
            const FLAGS: i32 = 0x1 | 0x1_0000;
            for dll in sqlite_library_candidates() {
                let module = load_library(dll);
                if module.is_null() {
                    continue;
                }
                let Some(api) = load_api(module) else {
                    unload_library(module);
                    continue;
                };
                let mut db: *mut c_void = std::ptr::null_mut();
                let rc = unsafe {
                    (api.open_v2)(
                        c_path.as_ptr(),
                        &mut db,
                        FLAGS,
                        std::ptr::null(),
                    )
                };
                if rc == 0 && !db.is_null() {
                    if let Some(busy_timeout) = api.busy_timeout {
                        unsafe {
                            busy_timeout(db, 2000);
                        }
                    }
                    return Some(Self { api, module, db });
                }
                if !db.is_null() {
                    unsafe {
                        (api.close)(db);
                    }
                }
                unload_library(module);
            }
            None
        }

        /// Runs a query, invoking `on_row` per result row. Returns false
        /// when the statement cannot be prepared (e.g. table missing)
        /// or stepping fails (e.g. database locked).
        fn query(&self, sql: &str, on_row: &mut dyn FnMut(&Row)) -> bool {
            let Ok(c_sql) = CString::new(sql) else {
                return false;
            };
            let mut stmt: *mut c_void = std::ptr::null_mut();
            let rc = unsafe {
                (self.api.prepare_v2)(
                    self.db,
                    c_sql.as_ptr(),
                    -1,
                    &mut stmt,
                    std::ptr::null_mut(),
                )
            };
            if rc != 0 {
                if !stmt.is_null() {
                    unsafe {
                        (self.api.finalize)(stmt);
                    }
                }
                return false;
            }
            let mut ok = true;
            loop {
                let rc = unsafe { (self.api.step)(stmt) };
                match rc {
                    100 => on_row(&Row(stmt, self.api)), // SQLITE_ROW
                    101 => break,                      // SQLITE_DONE
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
            unsafe {
                (self.api.finalize)(stmt);
            }
            ok
        }
    }

    impl Drop for Db {
        fn drop(&mut self) {
            if !self.db.is_null() {
                unsafe {
                    (self.api.close)(self.db);
                }
                self.db = std::ptr::null_mut();
            }
            if !self.module.is_null() {
                unload_library(self.module);
                self.module = std::ptr::null_mut();
            }
        }
    }

    pub fn scan_db(report: &mut TokenUsageReport, db_path: &Path) -> bool {
        let Some(db) = Db::open_readonly(db_path) else {
            return false;
        };
        report.files_scanned += 1;

        // Preferred: per-message tokens (current and older schemas).
        // Forked sessions can duplicate messages; count each id once.
        let mut seen_ids: HashSet<String> = HashSet::new();
        for table in ["session_message", "message"] {
            let mut any = false;
            let sql = format!("SELECT time_created, id, data FROM {table}");
            let ok = db.query(&sql, &mut |row| {
                let Some(text) = row.text(2) else {
                    return;
                };
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
                    return;
                };
                let Some(tokens) = value.get("tokens") else {
                    return;
                };
                if let Some(id) = row.text(1) {
                    if !id.is_empty() && !seen_ids.insert(id) {
                        return;
                    }
                }
                any = true;
                let model = value
                    .get("model")
                    .and_then(|m| {
                        // v2 messages use {"id": ..., "providerID": ...},
                        // older ones {"modelID": ..., "providerID": ...}.
                        let model_id = m
                            .get("modelID")
                            .or_else(|| m.get("id"))
                            .and_then(|id| id.as_str())?;
                        let provider = m
                            .get("providerID")
                            .and_then(|p| p.as_str())
                            .unwrap_or_default();
                        Some(ModelUsage {
                            provider: provider.to_string(),
                            model: model_id.to_string(),
                        })
                    })
                    .filter(|mu| !mu.model.is_empty());
                report.record_full(
                    "OpenCode",
                    date_from_epoch_ms(row.int64(0)),
                    opencode_tokens(tokens),
                    model.as_ref(),
                );
            });
            if ok && any {
                return true;
            }
        }

        // Fallback: per-session cumulative columns, bucketed by the
        // session's last-update day.
        let mut any = false;
        let ok = db.query(
            "SELECT time_updated, COALESCE(tokens_input,0), COALESCE(tokens_output,0), \
             COALESCE(tokens_cache_read,0), COALESCE(tokens_cache_write,0), \
             COALESCE(tokens_reasoning,0) FROM session_v2",
            &mut |row| {
                let totals = TokenTotals {
                    input: row.int64(1).max(0) as u64,
                    output: (row.int64(2).max(0) + row.int64(5).max(0)) as u64,
                    cache_read: row.int64(3).max(0) as u64,
                    cache_write: row.int64(4).max(0) as u64,
                };
                if !totals.is_zero() {
                    any = true;
                }
                report.record("OpenCode", date_from_epoch_ms(row.int64(0)), totals);
            },
        );
        ok && any
    }
}

// --- Bundled skill templates (quick install by category) -------------------

#[derive(Debug, Clone, Copy)]
pub struct SkillTemplate {
    pub category: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub author: &'static str,
    pub body: &'static str,
}

/// Built-in skill templates that can be installed instantly (no network):
/// `contexa skill install <category>/<name>` or the `i` key in the Skills pane.
pub const SKILL_CATALOG: &[SkillTemplate] = &[
    SkillTemplate {
        category: "contexa",
        name: "contexa-control",
        description: "Control Contexa via CLI/TUI: configs, projects, skills, tokens, settings, updates.",
        author: "Contexa",
        body: r##"<!--contexa-control:v2-->
Use when the task touches Contexa itself (configs, projects, skills, tokens, settings, update). Pinned first — load before acting.

CLI preferred (`contexa <cmd> --json`; add the exe folder to PATH if needed):
- Read: `status`, `configs`, `projects`, `skills`, `skills catalog`, `tokens --period day|week|month`, `recent`, `texts`, `edit-config <tool> --json` (path only; without --json opens the editor), `open <path>` (launch with the default app)
- Write: `project add|remove <path|name>`; `skill toggle <name> --on|--off`; `skill install <category>/<name>`; `skill create <name> [--category X] [--description "..."] [--edit]`; `update [--check]` (SHA-256 verified)
Exit codes: 0 ok, 1 runtime error, 2 usage error. JSON on stdout, JSON errors on stderr.
Rule: read with --json first, smallest change, re-read to verify.

Paths: `<config>/contexa/settings.json`, `texts/<lang>.json`, `snapshots/`; skills in ~/.claude/skills or ~/.config/opencode/skills (this file's dir).

Conventions: after editing a tool config, tell the user to restart that tool; don't hand-edit settings.json while Contexa runs (use the Settings tab or CLI); TUI keys: e edit, o open, d/b config diff, ? help.
"##,
    },
    SkillTemplate {
        category: "ui",
        name: "ui-review",
        description: "Review UI code for layout, consistency and accessibility.",
        author: "",
        body: r##"## When to use
While building or changing screens, components and styles.

## Steps
1. Inspect the changed components; note the design tokens in use (spacing, typography, colours) and flag one-off values.
2. Check responsive behaviour: does the layout hold at narrow widths, are hit targets usable?
3. Check states: loading, empty, error and disabled must all be designed, not left as defaults.
4. Report findings grouped P0/P1/P2 with file:line references; separate taste from defects.
"##,
    },
    SkillTemplate {
        category: "ui",
        name: "a11y-audit",
        description: "Audit interfaces against WCAG basics: contrast, focus, labels, keyboard.",
        author: "",
        body: r##"## When to use
Before shipping any user-facing interface change.

## Steps
1. Semantics first: landmarks, headings order, list/table markup, no div-buttons.
2. Every control needs an accessible name (visible label or aria-label); images need alt text.
3. Keyboard only: logical tab order, visible focus, Esc closes dialogs, focus returns sensibly.
4. Contrast: text >= 4.5:1 (3:1 for large text); do not convey state by colour alone.
5. Respect prefers-reduced-motion and 200% zoom without horizontal scrolling.
"##,
    },
    SkillTemplate {
        category: "usage",
        name: "token-saver",
        description: "Minimise token usage while working: targeted reads, batched calls, no repetition.",
        author: "",
        body: r##"## When to use
Always, unless the task explicitly needs exhaustive exploration.

## Steps
1. Grep for symbols/files first; read only the ranges you will change.
2. Batch independent tool calls into one block instead of round-tripping.
3. Summarise large outputs yourself; never paste whole files into the chat when a path + line range suffices.
4. Prefer diffs and targeted edits over rewriting whole files.
5. Stop as soon as the goal is verified; do not re-check what did not change.
"##,
    },
    SkillTemplate {
        category: "usage",
        name: "prompt-precision",
        description: "Handle ambiguous requests by stating assumptions and choosing the smallest correct change.",
        author: "",
        body: r##"## When to use
When a request could be read two ways, or the codebase contradicts the request.

## Steps
1. Restate the goal in one sentence and list the assumptions you had to make.
2. If one assumption changes the design materially, ask before building; otherwise proceed and note it.
3. Choose the smallest change that satisfies the goal; no speculative helpers or flags.
4. Define acceptance checks up front (tests, commands, visible behaviour) and run them at the end.
"##,
    },
    SkillTemplate {
        category: "code",
        name: "code-review",
        description: "Review a diff for correctness, security, performance and missing tests.",
        author: "",
        body: r##"## When to use
For pull requests and any change touching more than a couple of files.

## Steps
1. Read the diff first, then the surrounding code; check callers of changed APIs.
2. Correctness: edge cases, error paths, concurrency, off-by-one, null/empty inputs.
3. Security: injection, authz checks, secrets in logs/diffs, unsafe deserialisation.
4. Performance: N+1 queries, unbounded loops, allocations in hot paths.
5. Report as P0/P1/P2 with file:line; praise nothing, padding wastes tokens — be specific or be quiet.
"##,
    },
    SkillTemplate {
        category: "code",
        name: "tests-first",
        description: "Reproduce bugs with a failing test before fixing; add tests for new behaviour.",
        author: "",
        body: r##"## When to use
For every bugfix and every new piece of logic with observable behaviour.

## Steps
1. Write the smallest failing test that reproduces the bug or pins the new behaviour.
2. Run it: confirm it fails for the expected reason (not a setup error).
3. Fix the code minimally until it passes.
4. Run the surrounding suite; check neighbouring edge cases (empty, boundary, error).
5. If the area has no tests yet, add the harness minimally instead of skipping.
"##,
    },
    SkillTemplate {
        category: "code",
        name: "refactor-safe",
        description: "Refactor in small verified steps without changing behaviour.",
        author: "",
        body: r##"## When to use
When improving structure of working code.

## Steps
1. Establish a green baseline (tests/build) before touching anything.
2. One transformation at a time; keep the tree green after each step.
3. Rename/move before restructuring; no drive-by behaviour changes mixed in.
4. Delete dead code found along the way only when it is provably unused.
5. Finish with the same baseline checks plus a quick smoke of the touched flows.
"##,
    },
    SkillTemplate {
        category: "debug",
        name: "debug-session",
        description: "Systematic debugging: reproduce, isolate, hypothesise, fix the root cause.",
        author: "",
        body: r##"## When to use
For any bug whose cause is not obvious from reading the code.

## Steps
1. Reproduce reliably; write down exact input, environment and expected vs actual.
2. Bisect: narrow by toggling features/flags/commits until a minimal failing case remains.
3. Form one hypothesis at a time; test it with the smallest possible probe (log, breakpoint, test).
4. Fix the root cause, not the symptom; add a regression test.
5. Re-run the reproduction and the surrounding suite before declaring done.
"##,
    },
    SkillTemplate {
        category: "debug",
        name: "perf-profiling",
        description: "Measure before optimising: find the real hotspot, then fix and re-measure.",
        author: "",
        body: r##"## When to use
For slowness, high CPU/memory, or timeouts.

## Steps
1. Quantify: which operation, how long, how often, with what input size.
2. Profile with the platform tool (sampler/profiler/timing logs); do not guess hotspots.
3. Fix the top hotspot only; keep the change boring and measurable.
4. Re-measure with the same workload and report before/after numbers.
5. Guard the win with a benchmark or a test where practical.
"##,
    },
    SkillTemplate {
        category: "docs",
        name: "readme-writer",
        description: "Write a README a newcomer can act on: install, run, configure, extend.",
        author: "",
        body: r##"## When to use
For new projects or when the README no longer matches reality.

## Steps
1. Lead with what the project does and for whom, in two sentences.
2. Quick start that actually works: prerequisites, install, one runnable example.
3. Configuration table: every option, default and where it lives.
4. Architecture in a few lines + pointers to the key files; no marketing paragraphs.
5. Verify every command in the README by running it.
"##,
    },
    SkillTemplate {
        category: "docs",
        name: "changelog",
        description: "Maintain a human-readable changelog grouped by change kind.",
        author: "",
        body: r##"## When to use
At release time, or continuously for user-facing repos.

## Steps
1. One section per release, newest on top, with the date (and tag if any).
2. Group entries: Added / Changed / Deprecated / Removed / Fixed / Security.
3. Write for users: behaviour change first, implementation detail second; link issues/PRs.
4. Call out breaking changes and migration steps explicitly.
5. Never rewrite published sections; corrections go in the next release.
"##,
    },
    SkillTemplate {
        category: "git",
        name: "conventional-commits",
        description: "Write Conventional Commits: type(scope): summary, body explains why.",
        author: "",
        body: r##"## When to use
For every commit in a repo that follows Conventional Commits.

## Steps
1. Subject: type(scope): imperative summary, <= 72 chars (feat/fix/docs/refactor/test/perf/chore).
2. Body: WHY the change, constraints and trade-offs — not what the diff already shows.
3. Mark breaking changes with `!` after the scope and a BREAKING CHANGE: footer.
4. One logical change per commit; if the subject needs "and", split the commit.
"##,
    },
    SkillTemplate {
        category: "git",
        name: "pr-summary",
        description: "Pull request descriptions: why, what changed, how it was tested, risks.",
        author: "",
        body: r##"## When to use
When opening any pull request with more than a trivial diff.

## Steps
1. Title states the outcome (not the branch name).
2. Why: the problem and the cost of doing nothing.
3. What changed: grouped by module/behaviour, with the key files linked.
4. Testing: exact commands run and their results; screenshots for UI changes.
5. Risks & rollback: what could break, how we would notice, how to revert.
"##,
    },
];

pub fn skill_category_names() -> Vec<&'static str> {
    let mut categories: Vec<&'static str> = Vec::new();
    for template in SKILL_CATALOG {
        if !categories.contains(&template.category) {
            categories.push(template.category);
        }
    }
    categories
}

pub fn templates_in_category(category: &str) -> Vec<&'static SkillTemplate> {
    SKILL_CATALOG
        .iter()
        .filter(|template| template.category.eq_ignore_ascii_case(category))
        .collect()
}

pub fn find_skill_template(name: &str) -> Result<&'static SkillTemplate, String> {
    SKILL_CATALOG
        .iter()
        .find(|template| template.name.eq_ignore_ascii_case(name.trim()))
        .ok_or_else(|| {
            format!(
                "brak wbudowanego skilla '{name}' (kategorie: {})",
                skill_category_names().join(", ")
            )
        })
}

/// Where quick-installed skills go: the primary skill root that already
/// exists on this machine, else `~/.claude/skills`.
pub fn default_skill_root(home: &Path) -> PathBuf {
    let claude_root = home.join(".claude").join("skills");
    if home.join(".claude").exists() {
        return claude_root;
    }
    let opencode_root = home.join(".config").join("opencode").join("skills");
    if home.join(".config").join("opencode").exists() {
        return opencode_root;
    }
    claude_root
}

fn skill_title(name: &str) -> String {
    name.split('-')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Writes `<root>/<name>/SKILL.md` for a bundled template. Refuses to
/// overwrite an existing installation.
pub fn install_skill_template(template: &SkillTemplate, root: &Path) -> Result<PathBuf, String> {
    let dir = root.join(template.name);
    let file = dir.join("SKILL.md");
    if file.is_file() {
        return Err(format!(
            "skill '{}' jest już zainstalowany w {}",
            template.name,
            dir.display()
        ));
    }
    fs::create_dir_all(&dir)
        .map_err(|err| format!("nie można utworzyć {}: {err}", dir.display()))?;
    fs::write(&file, render_skill_template(template))
        .map_err(|err| format!("nie można zapisać {}: {err}", file.display()))?;
    Ok(dir)
}

/// The exact `SKILL.md` bytes a template installs.
fn render_skill_template(template: &SkillTemplate) -> String {
    let author_line = if template.author.is_empty() {
        String::new()
    } else {
        format!("author: {}\n", template.author)
    };
    format!(
        "---\nname: {}\ndescription: {}\ncategory: {}\n{}---\n\n# {}\n\n{}",
        template.name,
        template.description,
        template.category,
        author_line,
        skill_title(template.name),
        template.body
    )
}

/// Installs every template of a category, skipping ones already present.
/// Returns (installed dirs, skipped/error notes).
pub fn install_category_templates(
    category: &str,
    root: &Path,
) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    let templates = templates_in_category(category);
    if templates.is_empty() {
        return Err(format!(
            "nieznana kategoria skilli '{category}' (dostępne: {})",
            skill_category_names().join(", ")
        ));
    }
    let mut installed: Vec<PathBuf> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for template in templates {
        match install_skill_template(template, root) {
            Ok(dir) => installed.push(dir),
            Err(error) => skipped.push(format!("{}: {error}", template.name)),
        }
    }
    Ok((installed, skipped))
}

/// SHA-256 of the v1 (verbose) `contexa-control` SKILL.md renderings —
/// with and without the `author:` frontmatter line — so `ensure` can
/// upgrade untouched v1 installs to the compact v2 text while leaving
/// any user-modified copy alone.
const CONTEXA_CONTROL_V1_HASHES: [&str; 2] = [
    "b825563542c45e11f8a54bf0f97c0eb158193b9639b5ebc5149a55e9fdeb56ca",
    "29ba47002fd6dc3aa663fb2ce26f694821ee648427eb3f5a5fe757c0db213bf6",
];

/// Installs the bundled `contexa-control` skill into the primary skill
/// root when it is not there yet, so it is always present (and pinned
/// first by `scan_skills`). An untouched v1 install is upgraded in place
/// to the compact v2 text. Returns the install dir when it created or
/// upgraded the file.
pub fn ensure_contexa_control_skill(home: &Path) -> Option<PathBuf> {
    let template = SKILL_CATALOG.first()?;
    if template.name != "contexa-control" {
        return None;
    }
    let root = default_skill_root(home);
    let dir = root.join(template.name);
    let file = dir.join("SKILL.md");
    if !file.is_file() {
        return install_skill_template(template, &root).ok();
    }
    let content = fs::read_to_string(&file).ok()?;
    if content.contains("<!--contexa-control:v2-->") {
        return None;
    }
    if CONTEXA_CONTROL_V1_HASHES.contains(&crate::updater::sha256_hex(content.as_bytes()).as_str())
    {
        fs::write(&file, render_skill_template(template)).ok()?;
        return Some(dir);
    }
    None
}

/// Lowercases and slugifies a free-form skill name to `kebab-case`.
pub fn slugify_skill_name(raw: &str) -> Result<String, String> {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in raw.trim().to_lowercase().chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            slug.push(ch);
            last_dash = false;
        } else if !slug.is_empty() && !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.len() < 2 {
        return Err("nazwa skilla jest za krótka (min. 2 znaki)".to_string());
    }
    if !slug.chars().next().unwrap().is_ascii_alphabetic() {
        return Err("nazwa skilla musi zaczynać się od litery".to_string());
    }
    Ok(slug)
}

/// Creates a new skill directory `<root>/<slug>/SKILL.md` with a skeleton
/// the user can fill in (frontmatter + TODO sections). Refuses to overwrite
/// an existing installation. Returns the skill directory path.
pub fn create_skill_file(
    raw_name: &str,
    category: &str,
    description: &str,
    root: &Path,
) -> Result<PathBuf, String> {
    let slug = slugify_skill_name(raw_name)?;
    let dir = root.join(&slug);
    let file = dir.join("SKILL.md");
    if file.is_file() {
        return Err(format!(
            "skill '{}' już istnieje w {}",
            slug,
            dir.display()
        ));
    }
    fs::create_dir_all(&dir)
        .map_err(|err| format!("nie można utworzyć {}: {err}", dir.display()))?;
    let description = description.replace('\n', " ").trim().to_string();
    let description = if description.is_empty() {
        "TODO: describe when to use this skill.".to_string()
    } else {
        description
    };
    let content = format!(
        "---\nname: {slug}\ndescription: {description}\ncategory: {category}\n---\n\n# {}\n\n## When to use\n\nTODO: describe the situations where an agent should load this skill.\n\n## Steps\n\n1. TODO: first concrete step.\n2. TODO: second concrete step.\n3. Verify the result (tests, commands, visible behaviour) before finishing.\n",
        skill_title(&slug)
    );
    fs::write(&file, content)
        .map_err(|err| format!("nie można zapisać {}: {err}", file.display()))?;
    Ok(dir)
}

// --- Skill enable/disable state -------------------------------------------

pub type SkillState = BTreeMap<String, bool>;

#[derive(Debug, Default, Serialize, Deserialize)]
struct SkillStateFile {
    #[serde(default)]
    skills: SkillState,
}

pub fn skills_state_path() -> PathBuf {
    match dirs::config_dir() {
        Some(dir) => dir.join("contexa").join("skills.json"),
        None => home_dir().join(".contexa").join("skills.json"),
    }
}

pub fn load_skill_state() -> SkillState {
    let path = skills_state_path();
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<SkillStateFile>(&text)
            .map(|file| file.skills)
            .unwrap_or_default(),
        Err(_) => SkillState::new(),
    }
}

pub fn save_skill_state(state: &SkillState) {
    let path = skills_state_path();
    if let Some(parent) = path.parent() {
        if fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let file = SkillStateFile {
        skills: state.clone(),
    };
    if let Ok(text) = serde_json::to_string_pretty(&file) {
        let _ = fs::write(&path, text);
    }
}

pub fn apply_skill_state(skills: &mut [SkillEntry], state: &SkillState) {
    for skill in skills.iter_mut() {
        let key = skill.path.to_string_lossy().into_owned();
        if let Some(enabled) = state.get(&key) {
            skill.enabled = *enabled;
        }
    }
}

/// User-managed project registry: explicitly added projects plus scanned
/// projects the user removed (kept hidden across rescans). Persisted as
/// `<config_dir>/contexa/projects.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectsState {
    #[serde(default)]
    pub added: Vec<PathBuf>,
    #[serde(default)]
    pub removed: Vec<PathBuf>,
}

pub fn projects_state_path() -> PathBuf {
    match dirs::config_dir() {
        Some(dir) => dir.join("contexa").join("projects.json"),
        None => home_dir().join(".contexa").join("projects.json"),
    }
}

pub fn load_projects_state() -> ProjectsState {
    match fs::read_to_string(projects_state_path()) {
        Ok(text) => serde_json::from_str::<ProjectsState>(&text).unwrap_or_default(),
        Err(_) => ProjectsState::default(),
    }
}

pub fn save_projects_state(state: &ProjectsState) {
    let path = projects_state_path();
    if let Some(parent) = path.parent() {
        if fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    if let Ok(text) = serde_json::to_string_pretty(state) {
        let _ = fs::write(&path, text);
    }
}

fn canonical_key(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Applies the registry to a fresh scan: drops removed projects, merges in
/// user-added directories that the scan did not find, keeps path order.
pub fn apply_projects_state(scan: &mut ScanResult, state: &ProjectsState) {
    let removed: HashSet<PathBuf> = state.removed.iter().map(|p| canonical_key(p)).collect();
    scan.projects
        .retain(|project| !removed.contains(&canonical_key(&project.path)));
    for path in &state.added {
        let key = canonical_key(path);
        if removed.contains(&key) || !path.is_dir() {
            continue;
        }
        if scan
            .projects
            .iter()
            .any(|project| canonical_key(&project.path) == key)
        {
            continue;
        }
        scan.projects.push(make_project(path.clone()));
    }
    scan.projects.sort_by(|a, b| a.path.cmp(&b.path));
}

/// Expands a leading `~` (or `~/`, `~\`) to the home directory.
pub fn expand_home(raw: &str, home: &Path) -> PathBuf {
    if raw == "~" {
        home.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        home.join(rest)
    } else {
        PathBuf::from(raw)
    }
}

/// Directory holding per-config content snapshots used as diff baselines.
pub fn snapshots_dir() -> PathBuf {
    match dirs::config_dir() {
        Some(dir) => dir.join("contexa").join("snapshots"),
        None => home_dir().join(".contexa").join("snapshots"),
    }
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub fn snapshot_path_for(config_path: &Path, dir: &Path) -> PathBuf {
    dir.join(format!(
        "{}.txt",
        fnv1a_hex(config_path.to_string_lossy().as_bytes())
    ))
}

pub fn load_snapshot(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

pub fn save_snapshot(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
    }
    fs::write(path, content).map_err(|err| format!("cannot write {}: {err}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("contexa-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn scan_configs_only_existing_files() {
        let home = temp_home("configs");
        // Only one of the known files exists -> only its tool is reported.
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::write(home.join(".claude/settings.json"), "{}").unwrap();
        fs::write(home.join(".gemini-settings.json"), "{}").unwrap(); // wrong path, must not count

        let configs = scan_configs(&home);
        // scan_configs also probes the real config/data dirs, so other
        // tools may legitimately appear on a developer machine; the
        // invariant is: only existing files, and our fake-home entry is
        // found exactly once.
        assert!(configs.iter().all(|config| config.path.is_file()));
        let ours: Vec<_> = configs
            .iter()
            .filter(|config| config.path == home.join(".claude/settings.json"))
            .collect();
        assert_eq!(ours.len(), 1);
        assert_eq!(ours[0].tool, "Claude Code");
        assert!(!ours[0].local);

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn read_config_pretty_prints_json() {
        let home = temp_home("json");
        let path = home.join("settings.json");
        fs::write(&path, "{\"b\":1,\"a\":[1,2]}").unwrap();

        let out = read_config(&path);
        assert!(out.contains("\n  \"b\": 1"), "expected pretty JSON, got: {out}");

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn scan_projects_finds_marked_dirs() {
        let home = temp_home("projects");
        let proj = home.join("Projects/demo");
        fs::create_dir_all(&proj).unwrap();
        fs::write(proj.join("Cargo.toml"), "[package]\nname=\"demo\"\n").unwrap();
        fs::write(proj.join("rules.md"), "# rules\n").unwrap();
        fs::create_dir_all(home.join("Projects/not-a-project")).unwrap();

        let projects = scan_projects(&home);
        let found = projects.iter().find(|p| p.path == proj);
        assert!(found.is_some(), "demo project not found in {projects:?}");
        let found = found.unwrap();
        assert!(found.markers.contains(&"Cargo.toml".to_string()));
        assert!(found.rules.is_some());

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn scan_configs_finds_fallback_locations() {
        let home = temp_home("fallbacks");
        // Locations real installations use, notably on Windows.
        fs::write(home.join("opencode.json"), "{}").unwrap();
        fs::create_dir_all(home.join(".config/opencode")).unwrap();
        fs::write(home.join(".config/opencode/opencode.jsonc"), "{}").unwrap();
        fs::create_dir_all(home.join(".gemini/antigravity-cli")).unwrap();
        fs::write(
            home.join(".gemini/antigravity-cli/settings.json"),
            "{}",
        )
        .unwrap();
        fs::write(home.join(".aider.conf.yaml"), "model: x\n").unwrap();
        fs::create_dir_all(home.join(".cursor")).unwrap();
        fs::write(home.join(".cursor/mcp.json"), "{}").unwrap();
        fs::create_dir_all(home.join(".codeium/windsurf")).unwrap();
        fs::write(home.join(".codeium/windsurf/mcp_config.json"), "{}").unwrap();
        fs::create_dir_all(home.join(".continue")).unwrap();
        fs::write(home.join(".continue/config.yaml"), "name: x\n").unwrap();

        let configs = scan_configs(&home);
        assert!(
            configs
                .iter()
                .any(|c| c.tool == "OpenCode" && c.path.ends_with("opencode.json")),
            "missing ~/opencode.json in {configs:?}"
        );
        assert!(
            configs
                .iter()
                .any(|c| c.tool == "OpenCode" && c.path.ends_with("opencode.jsonc")),
            "missing opencode.jsonc in {configs:?}"
        );
        assert!(
            configs.iter().any(|c| c.tool == "Antigravity CLI"),
            "missing Antigravity CLI settings in {configs:?}"
        );
        assert!(
            configs
                .iter()
                .any(|c| c.tool == "Aider" && c.path.ends_with(".aider.conf.yaml")),
            "missing ~/.aider.conf.yaml in {configs:?}"
        );
        for tool in ["Cursor", "Windsurf", "Continue"] {
            assert!(
                configs.iter().any(|c| c.tool == tool),
                "missing {tool} config in {configs:?}"
            );
        }

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn project_tree_shows_nested_files_and_skips_artefacts() {
        let root = temp_home("tree").join("demo");
        fs::create_dir_all(root.join("src/sub")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(root.join("src/sub/lib.rs"), "").unwrap();
        fs::write(root.join("README.md"), "# demo\n").unwrap();
        fs::create_dir_all(root.join("target")).unwrap();
        fs::write(root.join("target/x.bin"), "").unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(root.join(".git/config"), "").unwrap();

        let tree = {
            let mut lines = vec!["demo/".to_string()];
            for entry in project_tree_entries(&root) {
                let suffix = if entry.is_dir { "/" } else { "" };
                lines.push(format!("{}{}{}", entry.prefix, entry.name, suffix));
            }
            lines.join("\n")
        };
        assert!(tree.starts_with("demo/"), "tree:\n{tree}");
        assert!(tree.contains("src/"), "tree:\n{tree}");
        assert!(tree.contains("main.rs"), "tree:\n{tree}");
        assert!(tree.contains("sub/"), "tree:\n{tree}");
        assert!(tree.contains("lib.rs"), "tree:\n{tree}");
        assert!(tree.contains("├──") || tree.contains("└──"), "tree:\n{tree}");
        assert!(!tree.contains("target"), "artefacts must be skipped:\n{tree}");
        assert!(!tree.contains(".git"), "vcs internals must be skipped:\n{tree}");
        // Directories sort before files.
        assert!(
            tree.find("src/").unwrap() < tree.find("README.md").unwrap(),
            "dirs first:\n{tree}"
        );

        let _ = fs::remove_dir_all(temp_home("tree"));
    }

    #[test]
    fn quick_summary_reads_stack_name_languages_entry_and_branch() {
        let root = temp_home("quick").join("demo");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[dependencies]\nserde = \"1\"\n",
        )
        .unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(root.join("src/lib.rs"), "").unwrap();
        fs::write(root.join("README.md"), "# demo\n").unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();

        let project = make_project(root.clone());
        let summary = quick_project_summary(&project);
        assert_eq!(summary.stack, vec!["Rust".to_string()]);
        assert_eq!(summary.package_name.as_deref(), Some("demo"));
        assert!(
            summary.languages.contains(&("Rust".to_string(), 2)),
            "languages: {:?}",
            summary.languages
        );
        assert_eq!(summary.entry_points, vec!["src/main.rs".to_string()]);
        assert_eq!(summary.git_branch.as_deref(), Some("main"));

        let _ = fs::remove_dir_all(temp_home("quick"));
    }

    #[test]
    fn civil_date_roundtrip_and_epoch() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        for (y, m, d) in [(2026, 12, 13), (2024, 2, 29), (2000, 1, 1), (1999, 12, 31)] {
            assert_eq!(
                civil_from_days(days_from_civil(y, m, d)),
                (y, m as u32, d as u32)
            );
        }
        assert_eq!(date_from_epoch_ms(0), "1970-01-01");
        let day_ms = days_from_civil(2026, 12, 13) * 86_400_000;
        assert_eq!(date_from_epoch_ms(day_ms), "2026-12-13");
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1234567), "1,234,567");
        assert_eq!(format_count_short(999), "999");
        assert_eq!(format_count_short(1000), "1K");
        assert_eq!(format_count_short(1234), "1.2K");
        assert_eq!(format_count_short(586_543_000), "586.5M");
        assert_eq!(format_count_short(2_000_000_000), "2B");
    }

    #[test]
    fn token_usage_claude_dedups_by_message_id() {
        let home = temp_home("tokens-claude");
        let dir = home.join(".claude/projects/proj");
        fs::create_dir_all(&dir).unwrap();
        let line = |output: u64| {
            format!(
                "{{\"timestamp\":\"2026-12-12T10:00:00.000Z\",\"message\":{{\"id\":\"msg_1\",\"model\":\"claude-sonnet-4\",\"usage\":{{\"input_tokens\":100,\"output_tokens\":{output},\"cache_read_input_tokens\":50,\"cache_creation_input_tokens\":5}}}}}}"
            )
        };
        // Same message id twice (stream snapshot): counted once, largest wins.
        fs::write(dir.join("s.jsonl"), format!("{}\n{}\n", line(10), line(99))).unwrap();

        let report = load_token_usage(&home, &[]);
        let day = report.days.get("2026-12-12").copied().unwrap_or_default();
        assert_eq!(day.input, 100);
        assert_eq!(day.output, 99);
        assert_eq!(day.cache_read, 50);
        assert_eq!(day.cache_write, 5);
        assert_eq!(report.tool_totals.get("Claude Code").map(|t| t.input), Some(100));
        let model_day = report
            .model_days
            .get("anthropic/claude-sonnet-4")
            .and_then(|days| days.get("2026-12-12"))
            .copied()
            .unwrap_or_default();
        assert_eq!(model_day.input, 100);
        assert_eq!(
            report
                .model_info
                .get("anthropic/claude-sonnet-4")
                .map(|info| info.company.as_str()),
            Some("Anthropic")
        );

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn token_usage_codex_uses_deltas_of_cumulative_totals() {
        let home = temp_home("tokens-codex");
        let dir = home.join(".codex/sessions/2026/12/12");
        fs::create_dir_all(&dir).unwrap();
        let event = |input: u64, cached: u64, output: u64| {
            serde_json::json!({
                "timestamp": "2026-12-12T09:00:00Z",
                "type": "event_msg",
                "payload": {
                    "type": "token_count",
                    "info": {
                        "total_token_usage": {
                            "input_tokens": input,
                            "cached_input_tokens": cached,
                            "output_tokens": output
                        }
                    }
                }
            })
            .to_string()
        };
        let turn_context = "{\"timestamp\":\"2026-12-12T08:59:00Z\",\"type\":\"turn_context\",\"payload\":{\"type\":\"turn_context\",\"model\":\"gpt-5-codex\"}}";
        fs::write(
            dir.join("rollout.jsonl"),
            format!("{turn_context}\n{}\n{}\n", event(100, 20, 10), event(250, 60, 30)),
        )
        .unwrap();

        // Archived sessions count too (last_token_usage, no turn_context).
        let archived_dir = home.join(".codex/archived_sessions");
        fs::create_dir_all(&archived_dir).unwrap();
        let archived_event = serde_json::json!({
            "timestamp": "2026-12-12T11:00:00Z",
            "type": "event_msg",
            "payload": {
                "type": "token_count",
                "info": {
                    "last_token_usage": {"input_tokens": 1000, "cached_input_tokens": 0, "output_tokens": 100},
                    "total_token_usage": {"input_tokens": 1000, "cached_input_tokens": 0, "output_tokens": 100}
                }
            }
        })
        .to_string();
        fs::write(
            archived_dir.join("rollout-old.jsonl"),
            format!("{archived_event}\n"),
        )
        .unwrap();

        let report = load_token_usage(&home, &[]);
        let day = report.days.get("2026-12-12").copied().unwrap_or_default();
        // First event has no predecessor (skipped), second contributes delta,
        // archived session contributes its last_token_usage.
        assert_eq!(day.input, 1150);
        assert_eq!(day.output, 120);
        assert_eq!(day.cache_read, 40);
        let model_day = report
            .model_days
            .get("openai/gpt-5-codex")
            .and_then(|days| days.get("2026-12-12"))
            .copied()
            .unwrap_or_default();
        assert_eq!(model_day.input, 150);
        assert_eq!(
            report
                .model_info
                .get("openai/gpt-5-codex")
                .map(|info| info.company.as_str()),
            Some("OpenAI")
        );

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn token_usage_reads_opencode_db_when_present() {
        // Integration check against the developer's real OpenCode database;
        // silently skipped on machines without one.
        let home = home_dir();
        let db = home.join(".local/share/opencode/opencode.db");
        if !db.is_file() {
            return;
        }
        let report = load_token_usage(&home, &[]);
        let opencode = report
            .tool_totals
            .get("OpenCode")
            .copied()
            .unwrap_or_default();
        assert!(opencode.input > 0, "expected OpenCode tokens, got {opencode:?}");
        assert!(!report.days.is_empty());
    }

    #[test]
    fn install_skill_template_writes_skill_md_with_category() {
        let home = temp_home("skill-install");
        let root = home.join("skills");
        let template = find_skill_template("UI-Review").unwrap();
        assert_eq!(template.category, "ui");

        let dir = install_skill_template(template, &root).unwrap();
        let text = fs::read_to_string(dir.join("SKILL.md")).unwrap();
        assert!(text.contains("name: ui-review"), "frontmatter:\n{text}");
        assert!(text.contains("category: ui"), "frontmatter:\n{text}");

        // Refuses to overwrite; category install skips it and takes the rest.
        assert!(install_skill_template(template, &root).is_err());
        let (installed, skipped) = install_category_templates("ui", &root).unwrap();
        assert_eq!(installed.len(), 1);
        assert_eq!(skipped.len(), 1);
        assert!(install_category_templates("nope", &root).is_err());

        // The installed skill is discovered with its category by the scanner.
        let mut found: Vec<SkillEntry> = Vec::new();
        let mut seen: HashSet<PathBuf> = HashSet::new();
        scan_skill_root(&root, &mut found, &mut seen);
        let installed = found.iter().find(|s| s.name == "ui-review").unwrap();
        assert_eq!(installed.category.as_deref(), Some("ui"));

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn apply_projects_state_adds_and_removes() {
        let base = temp_home("projects-state");
        let keep = base.join("keep");
        let added = base.join("added");
        let removed = base.join("removed");
        for dir in [&keep, &added, &removed] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("Cargo.toml"), "[package]\n").unwrap();
        }
        let mut scan = ScanResult {
            projects: vec![make_project(keep.clone()), make_project(removed.clone())],
            ..Default::default()
        };
        let state = ProjectsState {
            added: vec![added.clone()],
            removed: vec![removed.clone()],
        };
        apply_projects_state(&mut scan, &state);
        let paths: Vec<PathBuf> = scan.projects.iter().map(|p| p.path.clone()).collect();
        assert!(paths.contains(&keep));
        assert!(paths.contains(&added));
        assert!(!paths.contains(&removed));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn project_tree_entries_are_structured() {
        let root = temp_home("tree-entries").join("demo");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "").unwrap();
        fs::write(root.join("README.md"), "").unwrap();

        let entries = project_tree_entries(&root);
        let src = entries.iter().find(|e| e.name == "src").unwrap();
        assert!(src.is_dir);
        assert!(src.prefix.contains("├──") || src.prefix.contains("└──"));
        let main = entries.iter().find(|e| e.name == "main.rs").unwrap();
        assert!(!main.is_dir);
        assert!(main.prefix.contains("│") || main.prefix.contains("    "));

        let _ = fs::remove_dir_all(temp_home("tree-entries"));
    }

    #[test]
    fn recent_files_includes_only_recent_changes() {
        let base = temp_home("recent");
        let proj_dir = base.join("demo");
        fs::create_dir_all(&proj_dir).unwrap();
        fs::write(proj_dir.join("Cargo.toml"), "[package]\n").unwrap();
        let fresh = proj_dir.join("fresh.rs");
        fs::write(&fresh, "// fresh\n").unwrap();
        let old = proj_dir.join("old.rs");
        fs::write(&old, "// old\n").unwrap();
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(40 * 86_400);
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();

        let project = make_project(proj_dir.clone());
        let recent = recent_files(&[project], &[], 100);
        let paths: Vec<PathBuf> = recent.iter().map(|f| f.path.clone()).collect();
        assert!(paths.contains(&fresh), "fresh file missing: {paths:?}");
        assert!(!paths.contains(&old), "old file must be excluded: {paths:?}");
        assert_eq!(recent[0].project, "demo");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn snapshot_roundtrip_in_temp_dir() {
        let dir = temp_home("snapshots");
        let config = Path::new(r"C:\Users\test\.claude\settings.json");
        let snap = snapshot_path_for(config, &dir);
        assert!(load_snapshot(&snap).is_none());
        save_snapshot(&snap, "{\"a\":1}").unwrap();
        assert_eq!(load_snapshot(&snap).as_deref(), Some("{\"a\":1}"));
        // Different config paths map to different snapshot files.
        let other = snapshot_path_for(Path::new(r"C:\Users\test\.codex\config.toml"), &dir);
        assert_ne!(snap, other);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_skill_file_writes_skeleton_and_refuses_overwrite() {
        assert_eq!(slugify_skill_name("My Cool Skill!").unwrap(), "my-cool-skill");
        assert_eq!(slugify_skill_name("UI--Review").unwrap(), "ui-review");
        assert!(slugify_skill_name("x").is_err());
        assert!(slugify_skill_name("1abc").is_err());

        let home = temp_home("skill-create");
        let root = home.join("skills");
        let dir = create_skill_file("My Helper", "custom", "Helps with things.", &root).unwrap();
        assert_eq!(dir, root.join("my-helper"));
        let text = fs::read_to_string(dir.join("SKILL.md")).unwrap();
        assert!(text.contains("name: my-helper"), "frontmatter:\n{text}");
        assert!(text.contains("category: custom"), "frontmatter:\n{text}");
        assert!(text.contains("# My Helper"), "title:\n{text}");
        assert!(create_skill_file("my helper", "custom", "", &root).is_err());

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn provider_icons_resolve_by_company() {
        let anthropic =
            provider_icon_for("Anthropic", "anthropic", "claude-sonnet-4", "Claude Code");
        assert_eq!(anthropic.glyph, '\u{f06a9}');
        assert_eq!(anthropic.monogram, "An");
        let openai = provider_icon_for("OpenAI", "openai", "gpt-5", "Codex CLI");
        assert_eq!(openai.glyph, '\u{f0618}');
        assert_eq!(openai.monogram, "OA");
        let opencode = provider_icon_for("OpenCode", "opencode", "mystery-model", "OpenCode");
        assert_eq!(opencode.glyph, '\u{f120}');
        let unknown = provider_icon_for("Unknown", "", "zzz", "");
        assert_eq!(unknown.glyph, '\u{f06a9}');
        assert_eq!(unknown.monogram, "AI");
    }

    #[test]
    fn token_usage_gemini_accepts_usage_and_input_tokens_fields() {
        let home = temp_home("tokens-gemini");
        let dir = home.join(".gemini/tmp/proj/chats");
        fs::create_dir_all(&dir).unwrap();
        let line = serde_json::json!({
            "timestamp": "2026-12-12T10:01:00Z",
            "model": "gemini-2.5-pro",
            "usage": {"inputTokens": 100, "outputTokens": 40, "cachedInputTokens": 7},
        })
        .to_string();
        fs::write(
            dir.join("session.jsonl"),
            format!("{{\"timestamp\":\"2026-12-12T10:00:00Z\",\"message\":\"hi\"}}\n{line}\n"),
        )
        .unwrap();

        let report = load_token_usage(&home, &[]);
        let totals = report.tool_totals.get("Gemini CLI").copied().unwrap_or_default();
        assert_eq!(totals.input, 100);
        assert_eq!(totals.output, 40);
        assert_eq!(totals.cache_read, 7);
        assert_eq!(
            report
                .model_info
                .get("google/gemini-2.5-pro")
                .map(|info| info.company.as_str()),
            Some("Google")
        );

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn token_usage_reads_aider_history_files() {
        let home = temp_home("tokens-aider");
        let proj = home.join("proj");
        fs::create_dir_all(&proj).unwrap();
        fs::write(
            proj.join(".aider.chat.history.md"),
            "Some chat\n\nTokens: 1.2k sent, 300 received. Total cost: $0.01\nTokens: 200 sent, 1.5k received.\n",
        )
        .unwrap();

        let report = load_token_usage(&home, &[proj]);
        let totals = report.tool_totals.get("Aider").copied().unwrap_or_default();
        assert_eq!(totals.input, 1400);
        assert_eq!(totals.output, 1800);

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn token_usage_reads_antigravity_transcripts() {
        let home = temp_home("tokens-antigravity");
        // IDE conversation: transcript.jsonl is the only file that counts;
        // the chunks/ split and transcript_full.jsonl are copies.
        let ide_logs = home
            .join(".gemini/antigravity/brain/conv-1/.system_generated/logs");
        fs::create_dir_all(ide_logs.join("chunks/transcript")).unwrap();
        let line1 = "{\"step_index\":0,\"model\":\"gemini-4-neon-medium\",\"input_tokens\":100,\"output_tokens\":20,\"cache_read_tokens\":900,\"created_at\":\"2026-12-02T17:26:11Z\"}";
        let line2 = "{\"step_index\":1,\"model\":\"gemini-4-neon-medium\",\"input_tokens\":50,\"output_tokens\":10,\"cache_read_tokens\":950,\"created_at\":\"2026-12-02T17:27:00Z\"}";
        // Duplicate step_index (rewritten step) must be counted once.
        fs::write(
            ide_logs.join("transcript.jsonl"),
            format!("{line1}\n{line1}\n{line2}\n"),
        )
        .unwrap();
        fs::write(
            ide_logs.join("chunks/transcript/00000000.jsonl"),
            format!("{line1}\n{line2}\n"),
        )
        .unwrap();
        fs::write(
            ide_logs.join("transcript_full.jsonl"),
            format!("{line1}\n{line2}\n"),
        )
        .unwrap();

        // CLI conversation: a step without a model reuses the last one.
        let cli_logs = home
            .join(".gemini/antigravity-cli/brain/conv-2/.system_generated/logs");
        fs::create_dir_all(&cli_logs).unwrap();
        fs::write(
            cli_logs.join("transcript.jsonl"),
            "{\"step_index\":7,\"model\":\"gemini-4-neon-high\",\"input_tokens\":200,\"output_tokens\":30,\"cache_read_tokens\":0,\"created_at\":\"2026-12-13T03:10:42Z\"}\n\
             {\"step_index\":8,\"input_tokens\":300,\"output_tokens\":40,\"cache_read_tokens\":10,\"created_at\":\"2026-12-13T03:11:00Z\"}\n",
        )
        .unwrap();

        let report = load_token_usage(&home, &[]);
        let ide = report
            .tool_totals
            .get("Antigravity IDE")
            .copied()
            .unwrap_or_default();
        assert_eq!(ide.input, 150, "IDE input (dedup + no chunk copies)");
        assert_eq!(ide.output, 30);
        assert_eq!(ide.cache_read, 1850);
        let cli = report
            .tool_totals
            .get("Antigravity CLI")
            .copied()
            .unwrap_or_default();
        assert_eq!(cli.input, 500);
        assert_eq!(cli.output, 70);
        // Model attribution lands under Google with the last-seen model,
        // keyed per tool so IDE and CLI rows stay separate.
        let info = report
            .model_info
            .get("antigravity-cli/gemini-4-neon-high")
            .expect("antigravity model info");
        assert_eq!(info.company, "Google");
        assert_eq!(info.tool, "Antigravity CLI");
        assert!(report.model_info.contains_key("antigravity-ide/gemini-4-neon-medium"));
        assert_eq!(report.days.get("2026-12-02").map(|t| t.input), Some(150));
        assert_eq!(report.days.get("2026-12-13").map(|t| t.input), Some(500));

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn claude_desktop_package_configs_are_found() {
        let local_data = temp_home("claude-msix");
        let fam = local_data.join("Claude-Data/claude_abcdef");
        fs::create_dir_all(&fam).unwrap();
        fs::write(fam.join("claude_desktop_config.json"), "{}").unwrap();
        // A sibling package dir without the config is skipped.
        fs::create_dir_all(local_data.join("Claude-Data/other")).unwrap();
        let found = claude_desktop_package_configs(&local_data);
        assert_eq!(found, vec![fam.join("claude_desktop_config.json")]);
        let _ = fs::remove_dir_all(&local_data);
    }

    #[test]
    fn ensure_project_memory_creates_skeleton_and_stats() {
        let home = temp_home("memory-ensure");
        let proj = home.join("demo-app");
        fs::create_dir_all(&proj).unwrap();

        let (path, created) = ensure_project_memory(&proj).unwrap();
        assert!(created);
        assert_eq!(path, proj.join(".contexa/memory.md"));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("Design system"), "skeleton:\n{text}");
        assert!(text.contains("demo-app"), "skeleton title:\n{text}");

        let stats = project_memory_stats(&path).expect("stats");
        assert!(stats.lines >= 10, "lines: {stats:?}");
        assert!(stats.headings >= 6, "headings: {stats:?}");

        // Second call finds the existing file instead of recreating it.
        let (again, created) = ensure_project_memory(&proj).unwrap();
        assert!(!created);
        assert_eq!(again, path);

        // A root-level memory.md is respected as-is.
        let proj2 = home.join("legacy");
        fs::create_dir_all(&proj2).unwrap();
        fs::write(proj2.join("memory.md"), "# legacy\n").unwrap();
        let (path2, created2) = ensure_project_memory(&proj2).unwrap();
        assert!(!created2);
        assert_eq!(path2, proj2.join("memory.md"));

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn ensure_contexa_control_skill_upgrades_v1_and_keeps_edits() {
        // Exact v1 rendering (pre-author frontmatter) shipped before the
        // compact v2 text; its SHA-256 is in CONTEXA_CONTROL_V1_HASHES.
        const V1: &str = r#"---
name: contexa-control
description: Always load first: control Contexa via CLI/TUI — configs, projects, skills, tokens, settings, updates.
category: contexa
---

# Contexa Control

## When to use
Whenever a task involves Contexa itself: checking or editing tool configs, managing projects or skills, reading token usage, changing language/theme/texts, or updating the app. Load this skill first; it is pinned at the top of Contexa's skill list.

## How to talk to Contexa (CLI — preferred for agents)
Run `contexa <command> --json` from any terminal (add the folder with contexa.exe to PATH if needed):
- `status` — configs, projects, skills + token totals
- `configs` / `projects` / `skills` — full lists with paths and metadata
- `tokens --period day|week|month` — buckets plus per-model/company totals
- `recent` — files changed in the last 30 days (projects + configs)
- `texts` — your custom UI text overrides file and active overrides
- `edit-config <tool|file>` — print the config path (with --json), or open it in an editor (without)
Exit codes: 0 ok, 1 runtime error, 2 usage error. With --json, parse stdout; errors come as JSON on stderr.

## Mutating Contexa safely
- `project add <path>` / `project remove <name|path>` — persisted in the projects registry
- `skill toggle <name> --on|--off` — enable/disable a skill by (partial) name
- `skill install <category>/<name>` and `skill create <name> [--category X] [--description "..."] [--edit]`
- `update [--check]` — check for / install the latest release (SHA-256 verified)
Read before writing: run the matching --json command first, make the smallest change, then verify by running it again.

## Where things live
- Settings (language, theme, provider icons, auto-update): <config>/contexa/settings.json
- Custom UI texts: <config>/contexa/texts/<lang>.json (keys such as menu_dashboard, footer_quit)
- Config diff snapshots: <config>/contexa/snapshots/
- Skills: ~/.claude/skills or ~/.config/opencode/skills (this file's directory)

## Conventions
- After editing a tool config, tell the user to restart that tool so it picks up the change.
- Do not hand-edit settings.json while Contexa is running unless asked; prefer the Settings tab or CLI, then restart if needed.
- In the TUI: `e` edits the selected file, `d`/`b` manage the config diff baseline, `?` opens the help overlay.
"#;
        assert!(CONTEXA_CONTROL_V1_HASHES.contains(&crate::updater::sha256_hex(V1.as_bytes()).as_str()));

        let home = temp_home("control-skill-v1");
        let root = default_skill_root(&home);
        let dir = root.join("contexa-control");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("SKILL.md");
        fs::write(&file, V1).unwrap();

        // Untouched v1 -> upgraded to compact v2.
        let upgraded = ensure_contexa_control_skill(&home).expect("v1 upgraded");
        assert_eq!(upgraded, dir);
        let content = fs::read_to_string(&file).unwrap();
        assert!(content.contains("<!--contexa-control:v2-->"));
        assert!(content.len() < V1.len() * 3 / 5, "v2 must be much smaller: {} vs {}", content.len(), V1.len());
        // Already v2 -> no-op.
        assert!(ensure_contexa_control_skill(&home).is_none());

        // User edits after that are never overwritten.
        fs::write(&file, format!("{content}\nuser tweak\n")).unwrap();
        assert!(ensure_contexa_control_skill(&home).is_none());
        assert!(fs::read_to_string(&file).unwrap().contains("user tweak"));

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn contexa_control_skill_is_pinned_first_with_author() {
        let home = temp_home("control-skill");
        let dir = ensure_contexa_control_skill(&home).expect("control skill installed");
        assert!(dir.join("SKILL.md").is_file());
        // Second call is a no-op.
        assert!(ensure_contexa_control_skill(&home).is_none());

        let root = home.join(".claude/skills");
        let template = find_skill_template("token-saver").unwrap();
        install_skill_template(template, &root).unwrap();
        let skills = scan_skills(&home);
        assert_eq!(skills.first().map(|s| s.name.as_str()), Some("contexa-control"));
        assert_eq!(
            skills.first().and_then(|s| s.author.as_deref()),
            Some("Contexa")
        );

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn brands_are_distinct_per_tool() {
        let monograms: Vec<String> = [
            "Claude Code",
            "Claude Desktop",
            "Gemini CLI",
            "Antigravity CLI",
            "Codex CLI",
            "Aider",
            "OpenCode",
        ]
        .iter()
        .map(|tool| brand_for_tool(tool).monogram)
        .collect();
        assert_eq!(monograms, vec!["Cl", "Cl", "Ge", "An", "Cx", "Ai", "Op"]);
        // Anthropic coral for Claude, Google blue for Gemini/Antigravity.
        assert_eq!(brand_for_tool("Claude Code").bg, (217, 119, 87));
        assert_eq!(brand_for_tool("Gemini CLI").bg, (66, 133, 244));
        assert_eq!(brand_for_tool("Antigravity CLI").bg, (66, 133, 244));
    }
}
