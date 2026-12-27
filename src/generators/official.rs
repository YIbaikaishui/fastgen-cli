//! Generators for the official FastAPI layout: `routers/`, `models/` and
//! `schemas/` under `<src>/` (default `app/`).
//!
//! Unlike the modular layout, there is no service / repository / Protocol layer:
//! routers talk to the database session (`SessionDep`) directly.

use std::path::Path;

use minijinja::{context, Value};

use crate::fields::Fields;
use crate::layout::{models_dir, routers_dir, schemas_dir, source_dir_name};
use crate::naming::{to_kebab, to_pascal, to_plural, to_snake};
use crate::render::render_tree;
use crate::writers::{write_file, GeneratedFile};

const ROUTER_TEMPLATE: &str = "official_router";
const SCHEMA_TEMPLATE: &str = "official_schema";
const RESOURCE_TEMPLATE: &str = "official_resource";

/// Join import groups into a flat list of lines, blank line between groups.
fn import_block(groups: Vec<Vec<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for group in groups.into_iter().filter(|g| !g.is_empty()) {
        if !out.is_empty() {
            out.push(String::new());
        }
        out.extend(group);
    }
    out
}

/// Lazily create a package `__init__.py` in `dir` (skipped when it exists).
fn ensure_package_init(dir: &Path, dry_run: bool) -> std::io::Result<Option<GeneratedFile>> {
    let init = dir.join("__init__.py");
    if init.exists() {
        return Ok(None);
    }
    write_file(&init, "", false, dry_run).map(Some)
}

fn feature_context(name: &str, source: &str) -> Value {
    let snake = to_snake(name);
    context! {
        pascal => to_pascal(name),
        kebab => to_kebab(name),
        plural => to_plural(&snake),
        snake => snake,
        source => source,
    }
}

/// The template context for an official-layout resource with the given fields.
fn resource_context(name: &str, source: &str, fields: &Fields) -> Value {
    let snake = to_snake(name);
    let pascal = to_pascal(name);
    let model_imports = import_block(vec![
        fields.imports(),
        vec![
            format!(
                "from sqlalchemy import {}",
                fields.column_types().join(", ")
            ),
            "from sqlalchemy.orm import Mapped, mapped_column".to_string(),
        ],
        vec![format!("from {source}.core.database import Base")],
    ]);
    let schema_imports = import_block(vec![
        fields.schema_imports(),
        vec!["from pydantic import BaseModel, ConfigDict".to_string()],
    ]);
    let schema_items: Vec<Value> = fields
        .items
        .iter()
        .map(|f| {
            context! {
                name => f.name,
                annotation => f.annotation(),
                update_annotation => f.update_annotation(),
                default => if f.optional { " = None" } else { "" },
                column => f.column_expr(),
                sample => f.ty.sample(),
                optional => f.optional,
            }
        })
        .collect();
    context! {
        pascal => pascal,
        snake => snake,
        kebab => to_kebab(name),
        plural => to_plural(&snake),
        source => source,
        import_lines => model_imports,
        schema_import_lines => schema_imports,
        has_required => fields.first_required().is_some(),
        fields => schema_items,
    }
}

/// Generate a router skeleton at `<src>/routers/<name>.py`.
///
/// # Errors
///
/// Returns an error when a template fails to render or a file cannot be written.
pub fn generate_router(
    name: &str,
    project_root: &Path,
    source: Option<&str>,
    force: bool,
    dry_run: bool,
) -> anyhow::Result<Vec<GeneratedFile>> {
    let source = source.map_or_else(|| source_dir_name(project_root), ToString::to_string);
    let ctx = feature_context(name, &source);
    let dir = routers_dir(project_root, &source);
    render_tree(ROUTER_TEMPLATE, &ctx, &dir, force, dry_run)
}

/// Generate a schema skeleton at `<src>/schemas/<name>.py`, lazily creating
/// `<src>/schemas/__init__.py`.
///
/// # Errors
///
/// Returns an error when a template fails to render or a file cannot be written.
pub fn generate_schema(
    name: &str,
    project_root: &Path,
    source: Option<&str>,
    force: bool,
    dry_run: bool,
) -> anyhow::Result<Vec<GeneratedFile>> {
    let source = source.map_or_else(|| source_dir_name(project_root), ToString::to_string);
    let ctx = feature_context(name, &source);
    let dir = schemas_dir(project_root, &source);
    let mut files = Vec::new();
    if let Some(init) = ensure_package_init(&dir, dry_run)? {
        files.push(init);
    }
    files.extend(render_tree(SCHEMA_TEMPLATE, &ctx, &dir, force, dry_run)?);
    Ok(files)
}

/// Generate a complete CRUD resource in the official layout: a model, schemas,
/// an inline router and a test module.
///
/// Writes `<src>/models/<name>.py`, `<src>/schemas/<name>.py`,
/// `<src>/routers/<name>.py` and `tests/test_<name>.py`, lazily creating
/// `<src>/models/__init__.py` and `<src>/schemas/__init__.py`.
///
/// # Errors
///
/// Returns an error when the spec is invalid, a template fails to render, or a
/// file cannot be written.
pub fn generate_resource(
    name: &str,
    project_root: &Path,
    source: Option<&str>,
    fields_spec: Option<&str>,
    force: bool,
    dry_run: bool,
) -> anyhow::Result<Vec<GeneratedFile>> {
    let source = source.map_or_else(|| source_dir_name(project_root), ToString::to_string);
    let fields = match fields_spec {
        Some(spec) => crate::fields::parse_fields(spec)?,
        None => Fields::fallback(),
    };
    let ctx = resource_context(name, &source, &fields);
    let mut files = Vec::new();
    for dir in [models_dir(project_root, &source), schemas_dir(project_root, &source)] {
        if let Some(init) = ensure_package_init(&dir, dry_run)? {
            files.push(init);
        }
    }
    files.extend(render_tree(RESOURCE_TEMPLATE, &ctx, project_root, force, dry_run)?);
    Ok(files)
}
