//! Cross-platform configuration model and file-extension matching for `winc-peek`.

use std::path::{Path, PathBuf};

/// Persistent configuration for `winc-peek`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Whether Spacebar quick preview is currently active.
    pub enabled: bool,
    /// Enable Spacebar preview in File Explorer windows.
    pub explorer: bool,
    /// Enable Spacebar preview on the Windows Desktop.
    pub desktop: bool,
    /// Show the system tray icon while running in the background.
    pub show_tray_icon: bool,
    /// Preview all files regardless of extension filter.
    pub all_files: bool,
    /// Preview Markdown files (`.md`, `.markdown`, `.mdx`).
    pub preview_markdown: bool,
    /// Preview source code and config files.
    pub preview_code: bool,
    /// Preview plain text, logs, and tabular data.
    pub preview_text: bool,
    /// Preview images and SVG files.
    pub preview_images: bool,
    /// Preview PDF documents.
    pub preview_pdf: bool,
    /// Preview Office documents, EPUB, and ZIP archives.
    pub preview_office: bool,
    /// Extra comma- or space-separated extensions (e.g. `"vue, svelte, zig"`).
    pub custom_extensions: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            explorer: true,
            desktop: true,
            show_tray_icon: true,
            all_files: false,
            preview_markdown: true,
            preview_code: true,
            preview_text: true,
            preview_images: true,
            preview_pdf: true,
            preview_office: true,
            custom_extensions: String::new(),
        }
    }
}

const MARKDOWN_EXTS: &[&str] = &["md", "markdown", "mdx"];
const CODE_EXTS: &[&str] = &[
    "rs", "py", "js", "mjs", "cjs", "ts", "mts", "cts", "tsx", "jsx", "json", "jsonc", "toml",
    "yaml", "yml", "xml", "html", "htm", "css", "scss", "sass", "less", "c", "h", "cpp", "cc",
    "cxx", "hpp", "hh", "cs", "go", "java", "kt", "kts", "swift", "sh", "bash", "zsh", "fish",
    "ps1", "psm1", "bat", "cmd", "sql", "lua", "rb", "php", "ini", "cfg", "conf", "env",
    "properties", "gradle", "cmake", "dockerfile", "gitignore", "editorconfig",
];
const TEXT_EXTS: &[&str] = &["txt", "log", "csv", "tsv", "tex", "bib", "org", "rst", "rtf"];
const IMAGE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "svg", "tif", "tiff",
];
const PDF_EXTS: &[&str] = &["pdf"];
const OFFICE_EXTS: &[&str] = &["docx", "xlsx", "pptx", "epub", "zip"];

impl Config {
    /// Returns `true` if `path` matches the configured preview file-extension rules.
    pub fn should_preview(&self, path: &Path) -> bool {
        if !self.enabled {
            return false;
        }
        if self.all_files {
            return true;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();

        if ext.is_empty() {
            // Allow common extensionless text/config files when text or code is enabled.
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                let lower = name.to_ascii_lowercase();
                if self.preview_code
                    && matches!(
                        lower.as_str(),
                        "dockerfile" | "makefile" | "cargo.lock" | "license" | "readme"
                    )
                {
                    return true;
                }
            }
            return false;
        }

        let ext = ext.as_str();
        if (self.preview_markdown && MARKDOWN_EXTS.contains(&ext))
            || (self.preview_code && CODE_EXTS.contains(&ext))
            || (self.preview_text && TEXT_EXTS.contains(&ext))
            || (self.preview_images && IMAGE_EXTS.contains(&ext))
            || (self.preview_pdf && PDF_EXTS.contains(&ext))
            || (self.preview_office && OFFICE_EXTS.contains(&ext))
        {
            return true;
        }

        self.custom_extensions
            .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
            .map(|token| token.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|token| !token.is_empty())
            .any(|token| token == ext)
    }

    /// Serializes the configuration into a simple line-based INI format.
    pub fn to_ini(&self) -> String {
        let mut out = String::new();
        out.push_str("# Winc Peek configuration\n");
        let b = |v: bool| if v { "true" } else { "false" };
        out.push_str(&format!("enabled={}\n", b(self.enabled)));
        out.push_str(&format!("explorer={}\n", b(self.explorer)));
        out.push_str(&format!("desktop={}\n", b(self.desktop)));
        out.push_str(&format!("show_tray_icon={}\n", b(self.show_tray_icon)));
        out.push_str(&format!("all_files={}\n", b(self.all_files)));
        out.push_str(&format!("preview_markdown={}\n", b(self.preview_markdown)));
        out.push_str(&format!("preview_code={}\n", b(self.preview_code)));
        out.push_str(&format!("preview_text={}\n", b(self.preview_text)));
        out.push_str(&format!("preview_images={}\n", b(self.preview_images)));
        out.push_str(&format!("preview_pdf={}\n", b(self.preview_pdf)));
        out.push_str(&format!("preview_office={}\n", b(self.preview_office)));
        out.push_str(&format!(
            "custom_extensions={}\n",
            self.custom_extensions.trim()
        ));
        out
    }

    /// Parses configuration from INI text, falling back to defaults for missing/invalid keys.
    pub fn from_ini(text: &str) -> Self {
        let mut cfg = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            let parse_bool = |v: &str| match v.to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => Some(true),
                "0" | "false" | "no" | "off" => Some(false),
                _ => None,
            };
            match key {
                "enabled" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.enabled = v;
                    }
                }
                "explorer" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.explorer = v;
                    }
                }
                "desktop" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.desktop = v;
                    }
                }
                "show_tray_icon" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.show_tray_icon = v;
                    }
                }
                "all_files" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.all_files = v;
                    }
                }
                "preview_markdown" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.preview_markdown = v;
                    }
                }
                "preview_code" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.preview_code = v;
                    }
                }
                "preview_text" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.preview_text = v;
                    }
                }
                "preview_images" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.preview_images = v;
                    }
                }
                "preview_pdf" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.preview_pdf = v;
                    }
                }
                "preview_office" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.preview_office = v;
                    }
                }
                "custom_extensions" => {
                    cfg.custom_extensions = value.to_owned();
                }
                _ => {}
            }
        }
        cfg
    }

    /// Returns the directory containing the configuration file.
    pub fn config_dir() -> PathBuf {
        #[cfg(windows)]
        {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                return PathBuf::from(appdata).join("WincPeek");
            }
        }
        if let Some(home) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(home).join("winc-peek");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".config").join("winc-peek");
        }
        std::env::temp_dir().join("winc-peek")
    }

    /// Returns the full path to `config.ini`.
    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.ini")
    }

    /// Loads configuration from disk, returning [`Config::default`] if unavailable.
    pub fn load() -> Self {
        std::fs::read_to_string(Self::config_path())
            .map(|text| Self::from_ini(&text))
            .unwrap_or_default()
    }

    /// Saves configuration to disk, creating parent directories if needed.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the directory cannot be created or the file cannot be written.
    pub fn save(&self) -> std::io::Result<()> {
        let dir = Self::config_dir();
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("config.ini"), self.to_ini())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_round_trip() {
        let cfg = Config {
            enabled: false,
            explorer: true,
            desktop: false,
            show_tray_icon: true,
            all_files: false,
            preview_markdown: true,
            preview_code: false,
            preview_text: true,
            preview_images: false,
            preview_pdf: true,
            preview_office: false,
            custom_extensions: ".vue, svelte; zig".to_owned(),
        };
        let parsed = Config::from_ini(&cfg.to_ini());
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn extension_matching_respects_categories_and_custom() {
        let mut cfg = Config {
            preview_code: false,
            preview_images: false,
            custom_extensions: ".vue, svelte".to_owned(),
            ..Config::default()
        };
        assert!(cfg.should_preview(Path::new("README.md")));
        assert!(cfg.should_preview(Path::new("notes.TXT")));
        assert!(cfg.should_preview(Path::new("App.vue")));
        assert!(cfg.should_preview(Path::new("Card.svelte")));
        assert!(!cfg.should_preview(Path::new("main.rs")));
        assert!(!cfg.should_preview(Path::new("photo.png")));
        assert!(!cfg.should_preview(Path::new("app.exe")));

        cfg.all_files = true;
        assert!(cfg.should_preview(Path::new("app.exe")));

        cfg.enabled = false;
        assert!(!cfg.should_preview(Path::new("README.md")));
    }
}
