//! Project generator: a best-practice `FastAPI` project scaffold.
//!
//! ``fastgen new <name>`` defaults to the official FastAPI layout: `app/`
//! (`main.py`, `dependencies.py`, `core/`, `models/`, `schemas/`, `routers/`
//! registry), `tests/` with in-memory DB fixtures, Alembic migrations, and the
//! usual tooling (`pyproject.toml`, `.gitignore`, `.python-version`).
//! ``--style modular`` keeps the v1 `src/modules/<feature>/` layout.

use std::path::Path;

use minijinja::{context, Value};
use serde_json::json;

use crate::generators::{alembic, core, registry};
use crate::layout::{registry_path, write_config, Style};
use crate::naming::{to_snake, to_title};
use crate::render::render_tree;
use crate::writers::{write_file, GeneratedFile};

const PROJECT_TEMPLATE: &str = "project";
const OFFICIAL_PROJECT_TEMPLATE: &str = "official_project";

/// # Errors
///
/// Returns an error when a template fails to render or a file cannot be written.
#[allow(clippy::too_many_arguments)]
pub fn generate_project(
    name: &str,
    project_root: &Path,
    title: Option<&str>,
    description: &str,
    version: &str,
    style: Style,
    force: bool,
    dry_run: bool,
) -> anyhow::Result<Vec<GeneratedFile>> {
    let project_name = to_snake(name);
    let source = match style {
        Style::Official => "app",
        Style::Modular => "src",
    };
    let ctx: Value = context! {
        source => source,
        project_name => project_name,
        title => title.map_or_else(|| to_title(name), ToString::to_string),
        description => description,
        version => version,
    };

    let template = match style {
        Style::Official => OFFICIAL_PROJECT_TEMPLATE,
        Style::Modular => PROJECT_TEMPLATE,
    };
    let mut files = render_tree(template, &ctx, project_root, force, dry_run)?;
    files.extend(core::generate_core(project_root, Some(source), style, dry_run)?);
    files.extend(alembic::generate_alembic(
        project_root,
        Some(source),
        style,
        dry_run,
    )?);

    let registry_file = registry_path(project_root, Some(source), style);
    if !registry_file.exists() || force {
        files.push(write_file(
            &registry_file,
            &registry::registry_content(&[], style),
            true,
            dry_run,
        )?);
    }

    if style == Style::Official {
        for dir in ["models", "schemas"] {
            let init = project_root.join(source).join(dir).join("__init__.py");
            if !init.exists() || force {
                files.push(write_file(&init, "", true, dry_run)?);
            }
        }
    }

    let config = match style {
        Style::Official => json!({ "source_dir": "app", "style": "official" }),
        Style::Modular => json!({ "source_dir": "src", "style": "modular" }),
    };
    files.push(write_config(project_root, &config, dry_run)?);
    Ok(files)
}
