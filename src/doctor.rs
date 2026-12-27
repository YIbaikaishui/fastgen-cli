//! `fastgen doctor`: structure-drift detection for fastgen-managed projects.
//!
//! The registry and the auto-mount block are fastgen's contract with the app:
//! when they drift from what's on disk, the failure modes are silent (a router
//! nobody mounted) or loud (a stale entry crashing `main.py` at import time).
//! `doctor` makes both visible — and `--fix` repairs what it can.
//!
//! The checks are style-aware: the official layout scans `<src>/routers/*.py`
//! and checks `router = APIRouter`; the modular layout scans
//! `<src>/modules/*/` and checks the package `__init__.py`.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::generators::main::sync_main;
use crate::generators::registry::{read_registry, registry_content};
use crate::layout::{discover_names, read_style, registry_path, source_dir_name, Style};
use crate::validate::compile_check;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// The app will crash or silently serve routes it shouldn't.
    Error,
    /// Drift that loses functionality without crashing.
    Warning,
}

impl Severity {
    fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Issue {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    /// Repairable by `doctor --fix`.
    pub fixable: bool,
}

impl Issue {
    fn error(code: &'static str, message: impl Into<String>, fixable: bool) -> Self {
        Self {
            severity: Severity::Error,
            code,
            message: message.into(),
            fixable,
        }
    }

    fn warning(code: &'static str, message: impl Into<String>, fixable: bool) -> Self {
        Self {
            severity: Severity::Warning,
            code,
            message: message.into(),
            fixable,
        }
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "severity": self.severity.as_str(),
            "code": self.code,
            "message": self.message,
            "fixable": self.fixable,
        })
    }
}

/// Registry file path relative to the project root, for messages.
fn registry_rel(source: &str, style: Style) -> String {
    match style {
        Style::Official => format!("{source}/routers/__init__.py"),
        Style::Modular => format!("{source}/modules/__init__.py"),
    }
}

/// On-disk path of a registered unit, for messages.
fn unit_rel(source: &str, name: &str, style: Style) -> String {
    match style {
        Style::Official => format!("{source}/routers/{name}.py"),
        Style::Modular => format!("{source}/modules/{name}/"),
    }
}

fn unit_exists(source_root: &Path, name: &str, style: Style) -> bool {
    match style {
        Style::Official => source_root
            .join("routers")
            .join(format!("{name}.py"))
            .is_file(),
        Style::Modular => source_root.join("modules").join(name).is_dir(),
    }
}

/// Check a project for registry/mount/router drift.
///
/// # Errors
///
/// Returns an [`io::Error`](std::io::Error) when files cannot be read.
pub fn check_project(project_root: &Path, source: Option<&str>) -> std::io::Result<Vec<Issue>> {
    let source = source.map_or_else(|| source_dir_name(project_root), String::from);
    let style = read_style(project_root);
    let source_root = project_root.join(&source);
    let mut issues = Vec::new();

    if !source_root.join("main.py").exists() {
        issues.push(Issue::error(
            "no-entrypoint",
            format!("{source}/main.py not found — is this a fastgen project?"),
            false,
        ));
        return Ok(issues);
    }

    // Shared core must exist: every scaffolded unit imports it.
    let mut core_files = vec!["core/config.py", "core/database.py"];
    if style == Style::Official {
        core_files.push("dependencies.py");
    }
    for file in core_files {
        if !source_root.join(file).exists() {
            issues.push(Issue::error(
                "missing-core",
                format!("{source}/{file} is missing — generated code imports it"),
                false,
            ));
        }
    }

    let registry_file = registry_path(project_root, Some(&source), style);
    let registry_rel = registry_rel(&source, style);
    let registry = read_registry(project_root, Some(&source), style);
    let registered: Vec<&String> = registry.iter().map(|(name, _)| name).collect();
    let on_disk = discover_names(project_root, &source, style);
    let unit_noun = match style {
        Style::Official => "router(s)",
        Style::Modular => "module dir(s)",
    };

    if !registry_file.exists() && !on_disk.is_empty() {
        issues.push(Issue::error(
            "no-registry",
            format!(
                "{registry_rel} is missing but {} {unit_noun} exist — \
                 routers cannot auto-mount",
                on_disk.len()
            ),
            true,
        ));
    }

    // Stale entries: registered but gone from disk — crashes main.py on boot.
    for (name, path) in &registry {
        if !unit_exists(&source_root, name, style) {
            issues.push(Issue::error(
                "stale-registry-entry",
                format!(
                    "registry entry '{name}' → '{path}' has no {} — \
                     main.py will crash at import time",
                    unit_rel(&source, name, style)
                ),
                true,
            ));
        }
    }

    // Unregistered units: exist but nobody mounts them.
    for name in &on_disk {
        if !registered.contains(&name) {
            issues.push(Issue::warning(
                "unregistered-module",
                format!(
                    "{} exists but is not in the registry — its router is never mounted",
                    unit_rel(&source, name, style)
                ),
                true,
            ));
        }
    }

    // Auto-mount block must exist and cover the registry.
    let main_py = fs::read_to_string(source_root.join("main.py"))?;
    if !main_py.contains("fastgen: auto-mount") {
        issues.push(Issue::error(
            "no-auto-mount",
            format!("{source}/main.py has no fastgen auto-mount block — routers are not served"),
            true,
        ));
    } else if registry.is_empty() && !on_disk.is_empty() {
        issues.push(Issue::error(
            "empty-registry",
            format!(
                "the registry is empty but {} {unit_noun} exist on disk ({}) — no routes are served",
                on_disk.len(),
                on_disk.join(", ")
            ),
            true,
        ));
    }

    // Every registered unit must expose `router` (the mount does `module.router`).
    for (name, _) in &registry {
        if !unit_exists(&source_root, name, style) {
            continue; // already reported as a stale entry
        }
        match style {
            Style::Official => {
                let router_file = source_root
                    .join("routers")
                    .join(format!("{name}.py"));
                let exposes_router = fs::read_to_string(&router_file)
                    .is_ok_and(|text| text.contains("router = APIRouter"));
                if !exposes_router {
                    issues.push(Issue::error(
                        "module-without-router",
                        format!(
                            "router '{name}' does not define `router = APIRouter(...)` in {source}/routers/{name}.py — the auto-mount will fail"
                        ),
                        false,
                    ));
                }
            }
            Style::Modular => {
                let init = source_root
                    .join("modules")
                    .join(name)
                    .join("__init__.py");
                let exposes_router =
                    fs::read_to_string(&init).is_ok_and(|text| text.contains("router"));
                if !exposes_router {
                    issues.push(Issue::error(
                        "module-without-router",
                        format!("module '{name}' does not expose `router` from its __init__.py — the auto-mount will fail"),
                        false,
                    ));
                }
            }
        }
    }

    // Syntax: broken Python anywhere is a broken app.
    for (path, err) in compile_check(&source_root) {
        let shown = path.strip_prefix(project_root).unwrap_or(&path);
        issues.push(Issue::error(
            "syntax-error",
            format!("{} does not compile: {}", shown.display(), first_line(&err)),
            false,
        ));
    }

    Ok(issues)
}

/// The actual error line: Python tracebacks end with `SyntaxError: ...`.
fn first_line(text: &str) -> String {
    text.lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Repair what `check_project` flagged as fixable: register missing units,
/// drop stale entries, (re)create the auto-mount block.
///
/// # Panics
///
/// Must not panic: the registry path's parent is always created first.
///
/// # Errors
///
/// Returns an [`io::Error`](std::io::Error) when the registry or `main.py`
/// cannot be written.
pub fn fix_project(project_root: &Path, source: Option<&str>) -> std::io::Result<Vec<String>> {
    let source = source.map_or_else(|| source_dir_name(project_root), String::from);
    let style = read_style(project_root);
    let source_root = project_root.join(&source);
    let mut actions = Vec::new();
    if !source_root.join("main.py").exists() {
        return Ok(actions);
    }

    let registry_file = registry_path(project_root, Some(&source), style);
    let on_disk = discover_names(project_root, &source, style);

    // Rebuild the registry from disk: drop stale entries, add missing units.
    let current = read_registry(project_root, Some(&source), style);
    let mut desired: Vec<(String, String)> = Vec::new();
    for name in &on_disk {
        let import_path = current
            .iter()
            .find(|(existing, _)| existing == name)
            .map_or_else(
                || match style {
                    Style::Official => format!("{source}.routers.{name}"),
                    Style::Modular => format!("{source}.modules.{name}"),
                },
                |(_, path)| path.clone(),
            );
        desired.push((name.clone(), import_path));
    }
    let content = registry_content(&desired, style);
    let existing = fs::read_to_string(&registry_file).unwrap_or_default();
    if existing.trim_end_matches('\n') != content.trim_end_matches('\n') {
        if let Some(parent) = registry_file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&registry_file, &content)?;
        let removed: Vec<String> = current
            .iter()
            .filter(|(name, _)| !on_disk.contains(name))
            .map(|(name, _)| name.clone())
            .collect();
        let added: Vec<String> = on_disk
            .iter()
            .filter(|name| !current.iter().any(|(existing, _)| existing == *name))
            .cloned()
            .collect();
        if !removed.is_empty() {
            actions.push(format!(
                "registry: removed stale entries ({})",
                removed.join(", ")
            ));
        }
        if !added.is_empty() {
            actions.push(format!("registry: registered ({})", added.join(", ")));
        }
    }

    // (Re)create the auto-mount block if missing.
    let main_py = fs::read_to_string(source_root.join("main.py"))?;
    if !main_py.contains("fastgen: auto-mount") {
        sync_main(project_root, Some(&source), style, false)?;
        actions.push("main.py: injected the auto-mount block".to_string());
    }

    Ok(actions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generators::project::generate_project;

    fn project() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        generate_project(
            "demo",
            tmp.path(),
            None,
            "",
            "0.1.0",
            Style::Official,
            false,
            false,
        )
        .unwrap();
        tmp
    }

    fn modular_project() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        generate_project(
            "demo",
            tmp.path(),
            None,
            "",
            "0.1.0",
            Style::Modular,
            false,
            false,
        )
        .unwrap();
        tmp
    }

    #[test]
    fn clean_project_has_no_issues() {
        let tmp = project();
        let issues = check_project(tmp.path(), None).unwrap();
        assert!(issues.is_empty(), "unexpected issues: {issues:?}");
    }

    #[test]
    fn detects_stale_registry_entry() {
        let tmp = project();
        // Register a router, then delete its file.
        crate::generators::official::generate_router(
            "ghost",
            tmp.path(),
            Some("app"),
            false,
            false,
        )
        .unwrap();
        crate::generators::registry::register_module(
            tmp.path(),
            "ghost",
            Some("app"),
            Style::Official,
            false,
        )
        .unwrap();
        fs::remove_file(tmp.path().join("app").join("routers").join("ghost.py")).unwrap();

        let issues = check_project(tmp.path(), None).unwrap();
        let stale = issues.iter().find(|i| i.code == "stale-registry-entry");
        assert!(stale.is_some(), "stale entry not detected: {issues:?}");
        assert_eq!(stale.unwrap().severity, Severity::Error);
        assert!(stale.unwrap().fixable);
    }

    #[test]
    fn detects_unregistered_router() {
        let tmp = project();
        fs::create_dir_all(tmp.path().join("app").join("routers")).unwrap();
        fs::write(
            tmp.path().join("app").join("routers").join("orphan.py"),
            "router = APIRouter()\n",
        )
        .unwrap();

        let issues = check_project(tmp.path(), None).unwrap();
        let orphan = issues.iter().find(|i| i.code == "unregistered-module");
        assert!(orphan.is_some(), "orphan not detected: {issues:?}");
        assert!(orphan.unwrap().fixable);
    }

    #[test]
    fn detects_router_without_apirouter() {
        let tmp = project();
        fs::write(
            tmp.path().join("app").join("routers").join("bare.py"),
            "x = 1\n",
        )
        .unwrap();
        crate::generators::registry::register_module(
            tmp.path(),
            "bare",
            Some("app"),
            Style::Official,
            false,
        )
        .unwrap();
        let issues = check_project(tmp.path(), None).unwrap();
        assert!(issues.iter().any(|i| i.code == "module-without-router"));
    }

    #[test]
    fn detects_missing_dependencies_in_official_layout() {
        let tmp = project();
        fs::remove_file(tmp.path().join("app").join("dependencies.py")).unwrap();
        let issues = check_project(tmp.path(), None).unwrap();
        assert!(issues.iter().any(|i| i.code == "missing-core"
            && i.message.contains("dependencies.py")));
    }

    #[test]
    fn detects_missing_auto_mount() {
        let tmp = project();
        let main_py = tmp.path().join("app").join("main.py");
        let text = fs::read_to_string(&main_py).unwrap();
        let stripped: String = text
            .lines()
            .filter(|l| {
                !l.contains("fastgen: auto-mount")
                    && !l.contains("_module")
                    && !l.contains("for _import_path")
            })
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(&main_py, stripped).unwrap();

        let issues = check_project(tmp.path(), None).unwrap();
        assert!(issues.iter().any(|i| i.code == "no-auto-mount"));
    }

    #[test]
    fn detects_syntax_error() {
        let tmp = project();
        fs::write(
            tmp.path().join("app").join("routers").join("broken.py"),
            "def (:\n",
        )
        .unwrap();
        let issues = check_project(tmp.path(), None).unwrap();
        assert!(issues.iter().any(|i| i.code == "syntax-error"));
    }

    #[test]
    fn fix_registers_orphans_and_removes_stale_entries() {
        let tmp = project();
        // stale entry
        crate::generators::official::generate_router(
            "ghost",
            tmp.path(),
            Some("app"),
            false,
            false,
        )
        .unwrap();
        crate::generators::registry::register_module(
            tmp.path(),
            "ghost",
            Some("app"),
            Style::Official,
            false,
        )
        .unwrap();
        fs::remove_file(tmp.path().join("app").join("routers").join("ghost.py")).unwrap();
        // orphan
        fs::write(
            tmp.path().join("app").join("routers").join("orphan.py"),
            "router = APIRouter()\n",
        )
        .unwrap();

        let actions = fix_project(tmp.path(), None).unwrap();
        assert!(!actions.is_empty());
        let issues = check_project(tmp.path(), None).unwrap();
        assert!(
            !issues
                .iter()
                .any(|i| i.code == "stale-registry-entry" || i.code == "unregistered-module"),
            "issues remain after fix: {issues:?}"
        );
        let registry = read_registry(tmp.path(), None, Style::Official);
        assert!(registry.iter().any(|(name, _)| name == "orphan"));
        assert!(!registry.iter().any(|(name, _)| name == "ghost"));
    }

    #[test]
    fn fix_reinjects_auto_mount() {
        let tmp = project();
        let main_py = tmp.path().join("app").join("main.py");
        let text = fs::read_to_string(&main_py).unwrap();
        let stripped: String = text
            .lines()
            .filter(|l| {
                !l.contains("fastgen: auto-mount")
                    && !l.contains("_module")
                    && !l.contains("for _import_path")
            })
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(&main_py, stripped).unwrap();

        fix_project(tmp.path(), None).unwrap();
        assert!(fs::read_to_string(&main_py)
            .unwrap()
            .contains("fastgen: auto-mount"));
    }

    #[test]
    fn modular_project_checks_module_dirs() {
        let tmp = modular_project();
        let issues = check_project(tmp.path(), None).unwrap();
        assert!(issues.is_empty(), "unexpected issues: {issues:?}");

        crate::generators::module::generate_module("ghost", tmp.path(), Some("src"), false, false)
            .unwrap();
        let issues = check_project(tmp.path(), None).unwrap();
        assert!(issues.iter().any(|i| i.code == "unregistered-module"));
        fix_project(tmp.path(), None).unwrap();
        let registry = read_registry(tmp.path(), None, Style::Modular);
        assert_eq!(registry[0].1, "src.modules.ghost");
    }

    #[test]
    fn issues_serialize_to_json() {
        let issue = Issue::warning("unregistered-module", "msg", true);
        let json = issue.to_json();
        assert_eq!(json["severity"], "warning");
        assert_eq!(json["code"], "unregistered-module");
        assert_eq!(json["fixable"], true);
    }
}
