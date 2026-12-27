//! Post-agent reconciliation: make the registry and auto-mount block agree with
//! what is actually on disk after an agent ran.
//!
//! Agents sometimes create or rename routers/modules; `reconcile_registry`
//! re-scans the style's directory (`<src>/routers/*.py` for official,
//! `<src>/modules/*/` for modular) and registers anything missing, so the
//! registry stays the single source of truth.

use std::path::Path;

use crate::generators::main::sync_main;
use crate::generators::registry::{read_registry, register_module};
use crate::layout::{discover_names, read_style, source_dir_name};
use crate::writers::GeneratedFile;

/// Register any router/module on disk that is missing from the registry, then
/// re-sync the `main.py` auto-mount block (idempotent).
///
/// # Errors
///
/// Returns an [`io::Error`](std::io::Error) when the registry or `main.py`
/// cannot be written.
pub fn reconcile_registry(
    project_root: &Path,
    source: Option<&str>,
) -> std::io::Result<Vec<GeneratedFile>> {
    let source = source.map_or_else(|| source_dir_name(project_root), ToString::to_string);
    let style = read_style(project_root);
    let names = discover_names(project_root, &source, style);

    let mut files = Vec::new();
    for name in names {
        let registered = read_registry(project_root, Some(&source), style)
            .iter()
            .any(|(existing, _)| existing == &name);
        if !registered {
            files.push(register_module(
                project_root,
                &name,
                Some(&source),
                style,
                false,
            )?);
        }
    }
    files.push(sync_main(project_root, Some(&source), style, false)?);
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generators::project::generate_project;
    use crate::layout::Style;

    fn official_project() -> tempfile::TempDir {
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
    fn reconcile_registers_agent_created_routers() {
        let tmp = official_project();
        // Simulate an agent that created a router file but did not register it.
        let router = tmp.path().join("app").join("routers").join("invoice.py");
        std::fs::write(&router, "\"\"\"Invoice router.\"\"\"\nrouter = APIRouter()\n").unwrap();

        reconcile_registry(tmp.path(), None).unwrap();

        let registry = read_registry(tmp.path(), None, Style::Official);
        assert!(
            registry
                .iter()
                .any(|(name, path)| name == "invoice" && path == "app.routers.invoice"),
            "agent-created router should be registered: {registry:?}"
        );
    }

    #[test]
    fn reconcile_is_idempotent() {
        let tmp = official_project();
        let router = tmp.path().join("app").join("routers").join("invoice.py");
        std::fs::write(&router, "router = APIRouter()\n").unwrap();

        reconcile_registry(tmp.path(), None).unwrap();
        let registry_file = tmp.path().join("app").join("routers").join("__init__.py");
        let before = std::fs::read_to_string(&registry_file).unwrap();
        reconcile_registry(tmp.path(), None).unwrap();
        let after = std::fs::read_to_string(&registry_file).unwrap();
        assert_eq!(before, after);
    }

    #[test]
    fn reconcile_keeps_existing_registry() {
        let tmp = official_project();
        crate::generators::official::generate_router(
            "user",
            tmp.path(),
            Some("app"),
            false,
            false,
        )
        .unwrap();
        crate::generators::registry::register_module(
            tmp.path(),
            "user",
            Some("app"),
            Style::Official,
            false,
        )
        .unwrap();
        reconcile_registry(tmp.path(), None).unwrap();
        let registry = read_registry(tmp.path(), None, Style::Official);
        assert_eq!(registry.len(), 1);
        assert_eq!(registry[0].0, "user");
    }

    #[test]
    fn reconcile_registers_modular_module_dirs() {
        let tmp = modular_project();
        let module_dir = tmp.path().join("src").join("modules").join("invoice");
        std::fs::create_dir_all(module_dir.join("api")).unwrap();
        std::fs::write(module_dir.join("api").join("router.py"), "router = None\n").unwrap();

        reconcile_registry(tmp.path(), None).unwrap();

        let registry = read_registry(tmp.path(), None, Style::Modular);
        assert!(
            registry
                .iter()
                .any(|(name, path)| name == "invoice" && path == "src.modules.invoice"),
            "agent-created module should be registered: {registry:?}"
        );
    }
}
