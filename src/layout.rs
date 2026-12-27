//! Project layout resolution: locate the source directory and style for a target project.
//!
//! fastgen supports two project styles:
//!   - ``official`` (default, created by ``fastgen new``): the FastAPI-recommended
//!     layout — routers live in ``app/routers/``, models in ``app/models/``,
//!     schemas in ``app/schemas/``, shared dependencies in ``app/dependencies.py``,
//!     entrypoint ``app/main.py``.
//!   - ``modular`` (v1, ``fastgen new --style modular``): vertical-slice modules
//!     in ``src/modules/<feature>/`` (or ``app/modules/<feature>/``), entrypoint
//!     ``src/main.py`` / ``app/main.py``.
//!
//! The source directory is resolved from ``.fastgen.json`` (written by ``fastgen new``)
//! and falls back to auto-detection, then to ``app``. The style is resolved from the
//! config, then from what exists on disk, and defaults to ``official``.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::writers::{write_file, GeneratedFile};

pub const CONFIG_FILE: &str = ".fastgen.json";
pub const DEFAULT_SOURCE: &str = "app";

/// Project structure style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// FastAPI's recommended layout: `routers/` + `models/` + `schemas/`.
    #[default]
    Official,
    /// v1 vertical-slice modules under `<src>/modules/<feature>/`.
    Modular,
}

impl Style {
    /// Canonical lowercase name, as written to `.fastgen.json` and accepted by `--style`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Style::Official => "official",
            Style::Modular => "modular",
        }
    }

    /// Parse `official` / `modular` (case-insensitive).
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "official" => Some(Style::Official),
            "modular" => Some(Style::Modular),
            _ => None,
        }
    }
}

/// Read the fastgen config for a project, or an empty map when absent/invalid.
#[must_use]
pub fn read_config(project_root: &Path) -> Map<String, Value> {
    let path = project_root.join(CONFIG_FILE);
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| match v {
                Value::Object(map) => Some(map),
                _ => None,
            })
            .unwrap_or_default(),
        Err(_) => Map::new(),
    }
}

/// Return the source directory name (`src` or `app`) for a project.
#[must_use]
pub fn source_dir_name(project_root: &Path) -> String {
    let config = read_config(project_root);
    if let Some(Value::String(s)) = config.get("source_dir") {
        if !s.is_empty() {
            return s.clone();
        }
    }
    if project_root.join("src").join("main.py").exists() {
        return "src".to_string();
    }
    if project_root.join("app").join("main.py").exists() {
        return "app".to_string();
    }
    DEFAULT_SOURCE.to_string()
}

/// Resolve the project style: config `style`, then on-disk markers
/// (`<src>/modules` → Modular, `<src>/routers` → Official), else Official.
#[must_use]
pub fn read_style(project_root: &Path) -> Style {
    let config = read_config(project_root);
    if let Some(Value::String(s)) = config.get("style") {
        if let Some(style) = Style::parse(s) {
            return style;
        }
    }
    let source_root = project_root.join(source_dir_name(project_root));
    if source_root.join("modules").is_dir() {
        return Style::Modular;
    }
    if source_root.join("routers").is_dir() {
        return Style::Official;
    }
    Style::Official
}

/// Persist the project config to `.fastgen.json`.
///
/// # Errors
///
/// Returns an [`io::Error`] when the file cannot be written.
pub fn write_config(
    project_root: &Path,
    config: &Value,
    dry_run: bool,
) -> io::Result<GeneratedFile> {
    let content = format!("{}\n", serde_json::to_string_pretty(config)?);
    write_file(&project_root.join(CONFIG_FILE), &content, true, dry_run)
}

/// Registry location: `<src>/routers/__init__.py` (official) or
/// `<src>/modules/__init__.py` (modular).
#[must_use]
pub fn registry_path(project_root: &Path, source: Option<&str>, style: Style) -> PathBuf {
    let source = source.map_or_else(|| source_dir_name(project_root), ToString::to_string);
    let dir = match style {
        Style::Official => "routers",
        Style::Modular => "modules",
    };
    project_root.join(source).join(dir).join("__init__.py")
}

/// `<src>/routers/` — official-layout router modules.
#[must_use]
pub fn routers_dir(project_root: &Path, source: &str) -> PathBuf {
    project_root.join(source).join("routers")
}

/// `<src>/models/` — official-layout SQLAlchemy models.
#[must_use]
pub fn models_dir(project_root: &Path, source: &str) -> PathBuf {
    project_root.join(source).join("models")
}

/// `<src>/schemas/` — official-layout Pydantic schemas.
#[must_use]
pub fn schemas_dir(project_root: &Path, source: &str) -> PathBuf {
    project_root.join(source).join("schemas")
}

/// Names of the scaffolded units on disk for `style`: router module stems
/// (`<src>/routers/*.py`, excluding `__init__.py`) or module directories
/// (`<src>/modules/*/`, excluding `__*`). Sorted for deterministic output.
#[must_use]
pub fn discover_names(project_root: &Path, source: &str, style: Style) -> Vec<String> {
    let root = project_root.join(source);
    let dir = match style {
        Style::Official => root.join("routers"),
        Style::Modular => root.join("modules"),
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = match style {
        Style::Official => entries
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| {
                let name = e.file_name().to_str()?.to_string();
                let stem = name.strip_suffix(".py")?.to_string();
                Some(stem)
            })
            .filter(|name| !name.starts_with("__"))
            .collect(),
        Style::Modular => entries
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().to_str().map(String::from))
            .filter(|name| !name.starts_with("__"))
            .collect(),
    };
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_round_trips_through_config() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(read_style(tmp.path()), Style::Official);
        write_config(
            tmp.path(),
            &serde_json::json!({ "source_dir": "src", "style": "modular" }),
            false,
        )
        .unwrap();
        assert_eq!(read_style(tmp.path()), Style::Modular);
        assert_eq!(source_dir_name(tmp.path()), "src");
    }

    #[test]
    fn style_detected_from_disk_without_config() {
        let modular = tempfile::tempdir().unwrap();
        fs::create_dir_all(modular.path().join("src").join("modules")).unwrap();
        fs::write(modular.path().join("src").join("main.py"), "# app\n").unwrap();
        assert_eq!(read_style(modular.path()), Style::Modular);

        let official = tempfile::tempdir().unwrap();
        fs::create_dir_all(official.path().join("app").join("routers")).unwrap();
        fs::write(official.path().join("app").join("main.py"), "# app\n").unwrap();
        assert_eq!(read_style(official.path()), Style::Official);
    }
}
