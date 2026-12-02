//! Loading and saving `~/.kayet/config.toml`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::fs_ops;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub workspace: WorkspaceConfig,
    pub ui: UiConfig,
    pub editor: EditorConfig,
    pub window: WindowConfig,
    pub updates: UpdatesConfig,
    pub session: SessionConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceConfig {
    pub path: String,
    pub show_hidden_files: bool,
}

impl Default for WorkspaceConfig {
    fn default() -> Self {
        Self {
            path: "~/.kayet/workspace".into(),
            show_hidden_files: false,
        }
    }
}

/// Appearance mode: follow the system, or pin light / dark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
// Mirrors the `[ui]` table, where on/off settings are plain TOML booleans.
#[allow(clippy::struct_excessive_bools)]
pub struct UiConfig {
    /// Palette name: "kayet" (built-in) or a file in `~/.kayet/themes/`.
    /// "system" / "light" / "dark" are shorthand for the built-in palette with that mode.
    pub theme: String,
    pub mode: Mode,
    pub sidebar_visible: bool,
    /// Keep the title bar (and traffic lights) visible instead of revealing it on hover.
    pub titlebar_pinned: bool,
    /// Zen mode: cursor line kept vertically centered, extra top/bottom padding,
    /// all but the current paragraph dimmed.
    pub zen_mode: bool,
    /// Code editor mode: line numbers, no paddings or wrapping; zen mode and spell check are
    /// unavailable while it is on.
    pub code_mode: bool,
    pub sidebar_width: u32,
    pub preview_split: f64,
    /// Open files in a new tab instead of in place of the current document.
    pub open_in_new_tab: bool,
    /// Reveal presentation slides step by step instead of showing each one whole.
    pub presentation_steps: bool,
    /// Show file type icons in the file tree.
    pub file_icons: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            theme: "kayet".into(),
            mode: Mode::System,
            sidebar_visible: false,
            titlebar_pinned: false,
            zen_mode: false,
            code_mode: false,
            sidebar_width: 240,
            preview_split: 0.5,
            open_in_new_tab: false,
            presentation_steps: true,
            file_icons: true,
        }
    }
}

/// Text cursor: blinking, or steady (always visible, no animation).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cursor {
    #[default]
    Blink,
    Steady,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
// Mirrors the `[editor]` table, where on/off settings are plain TOML booleans.
#[allow(clippy::struct_excessive_bools)]
pub struct EditorConfig {
    /// "mono" (SF Mono), "system" (SF Pro), or any font family name / comma-separated list of
    /// them; the frontend appends the default monospace stack as the fallback.
    pub font_family: String,
    pub font_size: u32,
    pub line_height: f64,
    pub soft_wrap: bool,
    pub max_line_width: u32,
    pub autosave: bool,
    /// Syntax highlighting for source code and data/config files (Markdown is always highlighted).
    pub syntax_highlighting: bool,
    pub cursor: Cursor,
    /// Spell check for prose files (Markdown, plain text, untitled).
    pub spell_check: bool,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            font_family: "mono".into(),
            font_size: 15,
            line_height: 1.6,
            soft_wrap: true,
            max_line_width: 72,
            autosave: false,
            syntax_highlighting: true,
            cursor: Cursor::Blink,
            spell_check: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 1000,
            height: 700,
            x: 0,
            y: 0,
        }
    }
}

impl WindowConfig {
    /// `x = 0, y = 0` means "never positioned" — the window gets centered instead.
    pub fn has_position(&self) -> bool {
        self.x != 0 || self.y != 0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatesConfig {
    /// Look for a new kayet release at launch and once a day.
    pub check_automatically: bool,
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        Self {
            check_automatically: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionConfig {
    /// The file in the active tab, restored on launch if it still exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_file: Option<String>,
    /// Files open in tabs, in tab order, restored on launch if they still exist.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub open_files: Vec<String>,
    /// Recently opened files, most recent first (File → Open Recent).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent_files: Vec<String>,
    /// A release the user chose to skip; automatic update checks don't offer it again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_version: Option<String>,
    /// The version the changelog was last shown for; seeded silently on first run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen_version: Option<String>,
}

/// How many files File → Open Recent remembers.
pub const MAX_RECENT: usize = 10;

impl SessionConfig {
    /// Files restored on launch: those open in tabs, and the last active one.
    pub fn restored_files(&self) -> impl Iterator<Item = &String> {
        self.open_files.iter().chain(&self.last_file)
    }

    /// Moves `path` to the front of the recent files, keeping at most [`MAX_RECENT`].
    pub fn push_recent(&mut self, path: String) {
        self.recent_files.retain(|p| *p != path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(MAX_RECENT);
    }
}

/// `~/.kayet`
pub fn kayet_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".kayet")
}

/// `~/.kayet/config.toml`
pub fn config_path() -> PathBuf {
    kayet_dir().join("config.toml")
}

/// Expands a leading `~` to the home directory.
pub fn expand_tilde(path: &str) -> PathBuf {
    let home = dirs::home_dir();
    match (path, home) {
        ("~", Some(home)) => home,
        (p, Some(home)) if p.starts_with("~/") => home.join(&p[2..]),
        (p, _) => PathBuf::from(p),
    }
}

/// Replaces the home directory prefix with `~` (inverse of [`expand_tilde`]).
pub fn contract_tilde(path: &Path) -> String {
    if let Some(home) = dirs::home_dir()
        && let Ok(rest) = path.strip_prefix(&home)
    {
        return if rest.as_os_str().is_empty() {
            "~".into()
        } else {
            format!("~/{}", rest.display())
        };
    }
    path.display().to_string()
}

/// Parses config text; missing keys fall back to defaults.
pub fn parse(text: &str) -> Result<Config, toml::de::Error> {
    toml::from_str(text)
}

/// Parses config text the user edited while kayet is running. Window geometry and the session
/// are owned by the running app, so those of `current` are kept.
pub fn parse_edited(text: &str, current: &Config) -> Result<Config, toml::de::Error> {
    let mut cfg = parse(text)?;
    cfg.window = current.window.clone();
    cfg.session = current.session.clone();
    Ok(cfg)
}

/// Loads the config from `path`. Missing files or keys fall back to defaults, which are
/// written back. A file that fails to parse is left untouched and defaults are used.
pub fn load_from(path: &Path) -> Config {
    match fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Ok(cfg) => {
                let on_disk = toml::from_str::<toml::Table>(&text).ok();
                let complete = toml::Table::try_from(&cfg).ok();
                if on_disk != complete
                    && let Err(e) = save_to(path, &cfg)
                {
                    eprintln!("kayet: failed to write config: {e}");
                }
                cfg
            }
            Err(e) => {
                eprintln!("kayet: invalid config at {}: {e}", path.display());
                Config::default()
            }
        },
        Err(e) => {
            if e.kind() != io::ErrorKind::NotFound {
                eprintln!("kayet: cannot read config: {e}");
            }
            let cfg = Config::default();
            if let Err(e) = save_to(path, &cfg) {
                eprintln!("kayet: failed to write config: {e}");
            }
            cfg
        }
    }
}

pub fn save_to(path: &Path, cfg: &Config) -> io::Result<()> {
    let text = toml::to_string_pretty(cfg).map_err(io::Error::other)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs_ops::write_atomic(path, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_writes_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = load_from(&path);
        assert_eq!(cfg, Config::default());
        let written = fs::read_to_string(&path).unwrap();
        assert!(written.contains("[workspace]"));
        assert!(written.contains("theme = \"kayet\""));
        assert!(written.contains("mode = \"system\""));
        assert_eq!(toml::from_str::<Config>(&written).unwrap(), cfg);
    }

    #[test]
    fn missing_keys_are_filled_in() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "[ui]\ntheme = \"dark\"\n").unwrap();
        let cfg = load_from(&path);
        assert_eq!(cfg.ui.theme, "dark");
        assert_eq!(cfg.ui.mode, Mode::System);
        assert_eq!(cfg.ui.sidebar_width, 240);
        assert_eq!(cfg.editor.font_size, 15);
        let written = fs::read_to_string(&path).unwrap();
        assert!(written.contains("sidebar_width = 240"));
        assert!(written.contains("theme = \"dark\""));
        assert!(written.contains("mode = \"system\""));
    }

    #[test]
    fn complete_file_is_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut text = String::from("# my notes\n");
        text.push_str(&toml::to_string_pretty(&Config::default()).unwrap());
        fs::write(&path, &text).unwrap();
        load_from(&path);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }

    #[test]
    fn invalid_file_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "[ui]\ntheme = 123\n").unwrap();
        assert_eq!(load_from(&path), Config::default());
        assert_eq!(fs::read_to_string(&path).unwrap(), "[ui]\ntheme = 123\n");
    }

    #[test]
    fn edited_config_keeps_window_and_session_but_takes_workspace() {
        let mut current = Config::default();
        current.window.width = 1234;
        current.session.last_file = Some("/a.md".into());
        let text = "[workspace]\npath = \"~/notes\"\n[window]\nwidth = 1\n";
        let cfg = parse_edited(text, &current).unwrap();
        assert_eq!(cfg.workspace.path, "~/notes");
        assert_eq!(cfg.window, current.window);
        assert_eq!(cfg.session, current.session);
        assert!(parse_edited("[workspace\n", &current).is_err());
    }

    #[test]
    fn theme_and_mode_roundtrip() {
        let cfg = parse("[ui]\ntheme = \"gruvbox\"\nmode = \"dark\"\n").unwrap();
        assert_eq!(cfg.ui.theme, "gruvbox");
        assert_eq!(cfg.ui.mode, Mode::Dark);
        let written = toml::to_string_pretty(&cfg).unwrap();
        assert!(written.contains("theme = \"gruvbox\""));
        assert!(written.contains("mode = \"dark\""));
        assert_eq!(parse(&written).unwrap(), cfg);
    }

    #[test]
    fn presentation_steps_are_on_unless_turned_off() {
        assert!(
            parse("[ui]\nzen_mode = true\n")
                .unwrap()
                .ui
                .presentation_steps
        );
        let cfg = parse("[ui]\npresentation_steps = false\n").unwrap();
        assert!(!cfg.ui.presentation_steps);
    }

    #[test]
    fn file_icons_are_on_unless_turned_off() {
        assert!(parse("[ui]\nzen_mode = true\n").unwrap().ui.file_icons);
        assert!(!parse("[ui]\nfile_icons = false\n").unwrap().ui.file_icons);
    }

    #[test]
    fn font_family_accepts_custom_names() {
        assert_eq!(Config::default().editor.font_family, "mono");
        let cfg = parse("[editor]\nfont_family = \"Iosevka, Sarasa Mono J\"\n").unwrap();
        assert_eq!(cfg.editor.font_family, "Iosevka, Sarasa Mono J");
        assert_eq!(parse(&toml::to_string_pretty(&cfg).unwrap()).unwrap(), cfg);
    }

    #[test]
    fn recent_files_are_deduplicated_and_capped() {
        let mut session = SessionConfig::default();
        for i in 0..12 {
            session.push_recent(format!("/f{i}"));
        }
        session.push_recent("/f5".into());
        assert_eq!(session.recent_files.len(), MAX_RECENT);
        assert_eq!(session.recent_files[..3], ["/f5", "/f11", "/f10"]);
        assert_eq!(
            session.recent_files.iter().filter(|p| *p == "/f5").count(),
            1
        );
    }

    #[test]
    fn recent_files_roundtrip() {
        let mut cfg = Config::default();
        assert!(
            !toml::to_string_pretty(&cfg)
                .unwrap()
                .contains("recent_files")
        );
        cfg.session.push_recent("/a.md".into());
        let text = toml::to_string_pretty(&cfg).unwrap();
        assert_eq!(parse(&text).unwrap(), cfg);
    }

    #[test]
    fn last_seen_version_roundtrips_and_defaults_to_none() {
        let mut cfg = Config::default();
        assert_eq!(cfg.session.last_seen_version, None);
        assert!(
            !toml::to_string_pretty(&cfg)
                .unwrap()
                .contains("last_seen_version")
        );
        cfg.session.last_seen_version = Some("0.7.1".into());
        let text = toml::to_string_pretty(&cfg).unwrap();
        assert!(text.contains("last_seen_version = \"0.7.1\""));
        assert_eq!(parse(&text).unwrap(), cfg);
        // An older config without the key loads unchanged.
        let old = parse("[session]\nskipped_version = \"0.6.0\"\n").unwrap();
        assert_eq!(old.session.last_seen_version, None);
        assert_eq!(old.session.skipped_version.as_deref(), Some("0.6.0"));
    }

    #[test]
    fn tilde_roundtrip() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand_tilde("~"), home);
        assert_eq!(expand_tilde("~/a/b"), home.join("a/b"));
        assert_eq!(expand_tilde("/abs"), PathBuf::from("/abs"));
        assert_eq!(contract_tilde(&home.join("x/y")), "~/x/y");
        assert_eq!(contract_tilde(Path::new("/abs")), "/abs");
    }
}
