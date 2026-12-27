//! Prompt construction for AI agents — the structure contract fastgen hands to
//! codex/opencode.
//!
//! The prompt is fastgen's real value in the AI flow: it encodes the project
//! conventions, the file tree to fill in, and the rest of the project's registry,
//! so the agent writes code *inside* the structure instead of beside it.
//!
//! There are two convention sets, one per project style: the official FastAPI
//! layout (routers / models / schemas, inline `SessionDep` CRUD) and the v1
//! modular layout (vertical slices with service / repository / Protocol).

use std::path::Path;

use anyhow::Context;
use minijinja::context;

use crate::generators::registry::read_registry;
use crate::layout::{read_style, Style};
use crate::naming::{to_kebab, to_pascal, to_plural, to_snake};
use crate::render::rendered_rel_paths;

/// Conventions for the official FastAPI layout. Kept terse — this ships to a model.
const CONVENTIONS_OFFICIAL: &str = "\
- Routers are `APIRouter` instances in `{source}/routers/<name>.py`, registered in `{source}/routers/__init__.py`.
- Database sessions come from `{source}.dependencies.SessionDep` (`Annotated[AsyncSession, Depends(get_session)]`).
- Models use SQLAlchemy 2.0 style (`Mapped[...]` / `mapped_column(...)`), inherit `Base` from `{source}.core.database`, and set `__tablename__` to the plural name. One model per file in `{source}/models/`.
- Schemas are `XBase` / `XCreate` / `XUpdate` / `XRead`; `XRead` sets `model_config = ConfigDict(from_attributes=True)`. One module per resource in `{source}/schemas/`.
- Routers use the database session directly (inline queries, no service or repository layer) and raise `HTTPException` for 404s.
- The router exposes `prefix=\"/{plural}\"`, tags `[\"{plural}\"]`, and full CRUD endpoints (create/list/get/update/delete).
- The database schema is managed by Alembic migrations — never call `create_all` at runtime.
- Keep everything async. Do not add dependencies unless the task explicitly requires it.";

/// Conventions for the modular (v1) layout. Kept terse — this ships to a model.
const CONVENTIONS_MODULAR: &str = "\
- Services are async and free of HTTP; routers map domain exceptions (e.g. XNotFound) to HTTPException.
- Sessions come from `{source}.core.database.get_session`; the router defines `SessionDep = Annotated[AsyncSession, Depends(get_session)]`.
- Models use SQLAlchemy 2.0 style (`Mapped[...]` / `mapped_column(...)`), inherit `Base` from `{source}.core.database`, and set `__tablename__` to the plural name.
- Schemas are `XBase` / `XCreate` / `XUpdate` / `XRead`; `XRead` sets `model_config = ConfigDict(from_attributes=True)`.
- The repository is a `Protocol` port in `domain/repository.py`, implemented as `SqlXRepository` in `infrastructure/`.
- The service defines an error hierarchy: `XError(Exception)` plus specific subclasses like `XNotFound`.
- The router exposes `prefix=\"/{plural}\"`, tags `[\"{plural}\"]`, and full CRUD endpoints (create/list/get/update/delete).
- The database schema is managed by Alembic migrations — never call `create_all` at runtime.
- Keep everything async. Do not add dependencies unless the task explicitly requires it.";

/// One-line purpose per official router template path.
const FILE_PURPOSES_OFFICIAL: &[(&str, &str)] = &[(
    "{{ snake }}.py",
    "FastAPI router: APIRouter(prefix=..., tags=...) with CRUD endpoints using SessionDep",
)];

/// One-line purpose per scaffolded modular template path (relative, with `{{ snake }}` intact).
const FILE_PURPOSES_MODULAR: &[(&str, &str)] = &[
    ("__init__.py", "re-exports the router"),
    ("domain/__init__.py", "domain package marker"),
    ("domain/model.py", "SQLAlchemy entity: fields + table"),
    (
        "domain/repository.py",
        "repository Protocol port (add/get/list/delete)",
    ),
    ("application/__init__.py", "application package marker"),
    (
        "application/schemas.py",
        "Pydantic XBase/XCreate/XUpdate/XRead",
    ),
    (
        "application/{{ snake }}_service.py",
        "async service: use cases + XError/XNotFound hierarchy",
    ),
    (
        "infrastructure/__init__.py",
        "infrastructure package marker",
    ),
    (
        "infrastructure/{{ snake }}_repository.py",
        "SQLAlchemy implementation of the repository port",
    ),
    ("api/__init__.py", "api package marker"),
    (
        "api/router.py",
        "FastAPI router: CRUD endpoints, SessionDep, exception mapping",
    ),
    (
        "tests/conftest.py",
        "in-memory SQLite fixtures + dependency override",
    ),
    ("tests/test_{{ snake }}.py", "module smoke tests"),
];

fn purpose(rel: &str, snake: &str, style: Style) -> &'static str {
    let table = match style {
        Style::Official => FILE_PURPOSES_OFFICIAL,
        Style::Modular => FILE_PURPOSES_MODULAR,
    };
    table
        .iter()
        .find(|(path, _)| path.replace("{{ snake }}", snake) == rel)
        .map_or("module file", |(_, purpose)| *purpose)
}

fn conventions(source: &str, plural: &str, style: Style) -> String {
    let template = match style {
        Style::Official => CONVENTIONS_OFFICIAL,
        Style::Modular => CONVENTIONS_MODULAR,
    };
    template
        .replace("{source}", source)
        .replace("{plural}", plural)
}

fn module_map(project_root: &Path, source: &str, style: Style) -> String {
    let entries = read_registry(project_root, Some(source), style);
    if entries.is_empty() {
        return "- (none yet — this will be the first one)".to_string();
    }
    entries
        .iter()
        .map(|(name, path)| format!("- {name} → {path}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn default_official_task(pascal: &str, snake: &str, source: &str) -> String {
    format!(
        "Implement a complete, idiomatic CRUD for the {pascal} resource: a SQLAlchemy model in {source}/models/{snake}.py, Pydantic schemas in {source}/schemas/{snake}.py, and working router endpoints in {source}/routers/{snake}.py using SessionDep. Add a short docstring to every public class and function. Do not write business logic that needs external services."
    )
}

fn default_modular_task(pascal: &str, snake: &str) -> String {
    format!(
        "Implement a complete, idiomatic CRUD for the {pascal} module: sensible model fields for a {snake}, schemas, service logic (including the XNotFound paths), repository queries, and working router endpoints. Add a short docstring to every public class and function. Do not write business logic that needs external services."
    )
}

fn official_context(feature: &str, source: &str) -> minijinja::Value {
    let snake = to_snake(feature);
    context! {
        pascal => to_pascal(feature),
        snake => snake,
        kebab => to_kebab(feature),
        plural => to_plural(&to_snake(feature)),
        source => source,
    }
}

/// Build the prompt for `fastgen make module <feature>` / `make router <feature>`
/// (or `new --ai`), choosing the convention set from the project style.
///
/// # Errors
///
/// Returns an error when the template paths cannot be rendered.
pub fn build_module_prompt(
    feature: &str,
    source: &str,
    project_root: &Path,
    task: Option<&str>,
) -> anyhow::Result<String> {
    match read_style(project_root) {
        Style::Official => build_official_module_prompt(feature, source, project_root, task),
        Style::Modular => build_modular_module_prompt(feature, source, project_root, task),
    }
}

fn build_official_module_prompt(
    feature: &str,
    source: &str,
    project_root: &Path,
    task: Option<&str>,
) -> anyhow::Result<String> {
    let ctx = official_context(feature, source);
    let snake = to_snake(feature);
    let plural = to_plural(&snake);
    let pascal = to_pascal(feature);
    let module_dir = format!("{source}/routers");

    let files = rendered_rel_paths("official_router", &ctx)
        .with_context(|| "failed to build the router file list")?
        .iter()
        .map(|rel| format!("- {module_dir}/{rel} — {}", purpose(rel, &snake, Style::Official)))
        .collect::<Vec<_>>()
        .join("\n");

    let task = task.map_or_else(
        || default_official_task(&pascal, &snake, source),
        String::from,
    );

    Ok(format!(
        "You are completing a FastAPI feature router scaffolded by fastgen (structure-first development).\n\
         The scaffold is deterministic: fill it in with real code. Do NOT move, rename, or delete the existing files.\n\
\n\
         ## Feature\n\
         - Feature: {feature} ({pascal})\n\
         - Router file: {module_dir}/{snake}.py (relative to the project root)\n\
         - Import path: {source}.routers.{snake}\n\
         - Router prefix: /{plural}\n\
\n\
         ## Files (already created)\n\
         {files}\n\
\n\
         ## Other routers registered in this project\n\
         {map}\n\
\n\
         ## Conventions (fastgen's structure contract)\n\
         {conventions}\n\
\n\
         ## Task\n\
         {task}\n\
\n\
         Rules:\n\
         - Only create/edit files inside {source}/routers/, {source}/models/ and {source}/schemas/.\n\
         - Register new routers in {source}/routers/__init__.py (the `routers` dict).\n\
         - Do not run servers, tests, git, or migrations.\n\
         - After editing, verify each touched .py file compiles with `python -m py_compile <file>`.\n\
         - Prefer editing existing skeletons over adding new files.",
        map = module_map(project_root, source, Style::Official),
        conventions = conventions(source, &plural, Style::Official),
    ))
}

fn build_modular_module_prompt(
    feature: &str,
    source: &str,
    project_root: &Path,
    task: Option<&str>,
) -> anyhow::Result<String> {
    let ctx = crate::generators::module::module_context(feature, source);
    let snake = to_snake(feature);
    let plural = to_plural(&snake);
    let pascal = to_pascal(feature);
    let module_dir = format!("{source}/modules/{snake}");

    let files = rendered_rel_paths("module", &ctx)
        .with_context(|| "failed to build the module file list")?
        .iter()
        .map(|rel| format!("- {module_dir}/{rel} — {}", purpose(rel, &snake, Style::Modular)))
        .collect::<Vec<_>>()
        .join("\n");

    let task = task.map_or_else(
        || default_modular_task(&pascal, &snake),
        String::from,
    );

    Ok(format!(
        "You are completing a FastAPI feature module scaffolded by fastgen (structure-first development).\n\
         The scaffold is deterministic: fill it in with real code. Do NOT move, rename, or delete the existing files.\n\
\n\
         ## Module\n\
         - Feature: {feature} ({pascal})\n\
         - Directory: {module_dir}/ (relative to the project root)\n\
         - Import path: {source}.modules.{snake}\n\
         - Router prefix: /{plural}\n\
\n\
         ## Files to fill in (already created)\n\
         {files}\n\
\n\
         ## Other modules registered in this project\n\
         {map}\n\
\n\
         ## Conventions (fastgen's structure contract)\n\
         {conventions}\n\
\n\
         ## Task\n\
         {task}\n\
\n\
         Rules:\n\
         - Only create/edit files inside {module_dir}/.\n\
         - Do not run servers, tests, git, or migrations.\n\
         - After editing, verify each touched .py file compiles with `python -m py_compile <file>`.\n\
         - Prefer editing existing skeletons over adding new files.",
        map = module_map(project_root, source, Style::Modular),
        conventions = conventions(source, &plural, Style::Modular),
    ))
}

/// Build the prompt for `fastgen new <name>`: complete the project and, if a spec
/// is given, create the resources it describes (registering each in the registry).
///
/// # Errors
///
/// Returns an error when the registry cannot be read.
pub fn build_project_prompt(
    name: &str,
    source: &str,
    project_root: &Path,
    task: Option<&str>,
) -> anyhow::Result<String> {
    match read_style(project_root) {
        Style::Official => build_official_project_prompt(name, source, project_root, task),
        Style::Modular => build_modular_project_prompt(name, source, project_root, task),
    }
}

fn build_official_project_prompt(
    name: &str,
    source: &str,
    project_root: &Path,
    task: Option<&str>,
) -> anyhow::Result<String> {
    let task = task.map_or_else(
        || {
            format!(
                "Verify the scaffolded `{name}` project is complete and consistent — config, database, dependencies, entrypoint, tests and the router registry should all be wired. Fix anything obviously broken; do not add features."
            )
        },
        String::from,
    );
    let registry_hint = format!("{source}/routers/__init__.py");
    let map = module_map(project_root, source, Style::Official);
    Ok(format!(
        "You are setting up a FastAPI project scaffolded by fastgen (structure-first development).\n\
\n\
         ## Project layout\n\
         - Source root: `{source}/` (FastAPI's recommended layout)\n\
         - Entrypoint: `{source}/main.py` — routers auto-mount from the registry via a `# --- fastgen: auto-mount ---` block (do not edit that block by hand)\n\
         - Shared dependencies: `{source}/dependencies.py` (`SessionDep`)\n\
         - Shared core: `{source}/core/` (config.py + database.py — never overwrite existing content)\n\
         - Models: `{source}/models/` (one SQLAlchemy model per file)\n\
         - Schemas: `{source}/schemas/` (one Pydantic schema module per resource)\n\
         - Router registry: `{registry_hint}` — a plain `routers: dict[str, str]` mapping router name → import path\n\
         - Migrations: `migrations/` (Alembic; schema is never created at runtime)\n\
         - Tests: `tests/` (in-memory SQLite fixtures live in `tests/conftest.py`)\n\
\n\
         ## Routers currently registered\n\
         {map}\n\
\n\
         ## Structure rules (follow exactly when adding a resource)\n\
         Create `{source}/models/<name>.py` (SQLAlchemy model), `{source}/schemas/<name>.py` (Pydantic schemas), and `{source}/routers/<name>.py` (`router = APIRouter(...)` with inline `SessionDep` CRUD). Do not add service, repository, or Protocol layers.\n\
         When you create a router, ALSO add it to the registry dict (`\"<name>\": \"{source}.routers.<name>\"`) — routers then mount automatically.\n\
\n\
         ## Conventions (fastgen's structure contract)\n\
         {conventions}\n\
\n\
         ## Task\n\
         {task}\n\
\n\
         Rules:\n\
         - Stay inside the project directory.\n\
         - Do not run servers, tests, git, or migrations.\n\
         - After editing, verify each touched .py file compiles with `python -m py_compile <file>`.",
        conventions = conventions(source, "items", Style::Official),
    ))
}

fn build_modular_project_prompt(
    name: &str,
    source: &str,
    project_root: &Path,
    task: Option<&str>,
) -> anyhow::Result<String> {
    let task = task.map_or_else(
        || {
            format!(
                "Verify the scaffolded `{name}` project is complete and consistent — config, database, entrypoint, tests and the module registry should all be wired. Fix anything obviously broken; do not add features."
            )
        },
        String::from,
    );
    let registry_hint = format!("{source}/modules/__init__.py");
    let map = module_map(project_root, source, Style::Modular);
    Ok(format!(
        "You are setting up a FastAPI project scaffolded by fastgen (structure-first development).\n\
\n\
         ## Project layout\n\
         - Source root: `{source}/` (src layout)\n\
         - Shared core: `{source}/core/` (config.py + database.py — never overwrite existing content)\n\
         - Module registry: `{registry_hint}` — a plain `modules: dict[str, str]` mapping module name → import path\n\
         - Entrypoint: `{source}/main.py` — routers auto-mount from the registry via a `# --- fastgen: auto-mount ---` block (do not edit that block by hand)\n\
         - Migrations: `migrations/` (Alembic; schema is never created at runtime)\n\
\n\
         ## Modules currently registered\n\
         {map}\n\
\n\
         ## Module structure (follow exactly when adding modules)\n\
         Each `{source}/modules/<feature>/` is a vertical slice: `domain/` (model.py + repository.py Protocol), `application/` (schemas.py + <feature>_service.py), `infrastructure/` (<feature>_repository.py), `api/` (router.py), `tests/`.\n\
         When you create a module, ALSO add it to the registry dict (`\"<feature>\": \"{source}.modules.<feature>\"`) — routers then mount automatically.\n\
\n\
         ## Conventions (fastgen's structure contract)\n\
         {conventions}\n\
\n\
         ## Task\n\
         {task}\n\
\n\
         Rules:\n\
         - Stay inside the project directory.\n\
         - Do not run servers, tests, git, or migrations.\n\
         - After editing, verify each touched .py file compiles with `python -m py_compile <file>`.",
        conventions = conventions(source, "items", Style::Modular),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generators::project::generate_project;

    fn project(style: Style) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        generate_project("demo", tmp.path(), None, "", "0.1.0", style, false, false).unwrap();
        tmp
    }

    #[test]
    fn official_module_prompt_uses_official_conventions() {
        let tmp = project(Style::Official);
        let prompt =
            build_module_prompt("order", "app", tmp.path(), Some("add soft delete")).unwrap();
        assert!(prompt.contains("app/routers/order.py"));
        assert!(prompt.contains("app.routers.order"));
        assert!(prompt.contains("Router prefix: /orders"));
        assert!(prompt.contains("add soft delete"));
        assert!(prompt.contains("SessionDep"));
        assert!(prompt.contains("from_attributes=True"));
        assert!(!prompt.contains("Protocol"));
        assert!(!prompt.contains("domain/repository.py"));
        assert!(!prompt.contains("infrastructure"));
    }

    #[test]
    fn modular_module_prompt_contains_structure_and_task() {
        let tmp = project(Style::Modular);
        let prompt =
            build_module_prompt("order", "src", tmp.path(), Some("add soft delete")).unwrap();
        assert!(prompt.contains("src/modules/order/"));
        assert!(prompt.contains("api/router.py"));
        assert!(prompt.contains("Router prefix: /orders"));
        assert!(prompt.contains("add soft delete"));
        assert!(prompt.contains("XNotFound"));
        assert!(prompt.contains("from_attributes=True"));
        assert!(prompt.contains("SessionDep"));
        assert!(prompt.contains("src.modules.order"));
    }

    #[test]
    fn module_prompt_default_task_mentions_feature() {
        let tmp = project(Style::Modular);
        let prompt = build_module_prompt("invoice", "src", tmp.path(), None).unwrap();
        assert!(prompt.contains("Invoice"));
        assert!(prompt.contains("CRUD"));
    }

    #[test]
    fn module_prompt_lists_other_registered_modules() {
        let tmp = project(Style::Modular);
        crate::generators::module::generate_module("user", tmp.path(), Some("src"), false, false)
            .unwrap();
        crate::generators::registry::register_module(
            tmp.path(),
            "user",
            Some("src"),
            Style::Modular,
            false,
        )
        .unwrap();
        let prompt = build_module_prompt("order", "src", tmp.path(), None).unwrap();
        assert!(prompt.contains("user → src.modules.user"));
    }

    #[test]
    fn official_project_prompt_contains_layout_and_registry_rule() {
        let tmp = project(Style::Official);
        let prompt = build_project_prompt("demo", "app", tmp.path(), None).unwrap();
        assert!(prompt.contains("app/main.py"));
        assert!(prompt.contains("app/dependencies.py"));
        assert!(prompt.contains("app/routers/__init__.py"));
        assert!(prompt.contains("auto-mount"));
        assert!(prompt.contains("registry dict"));
        assert!(prompt.contains("Do not add service, repository, or Protocol layers"));
        assert!(prompt.contains("create_all"));
    }

    #[test]
    fn modular_project_prompt_contains_layout_and_registry_rule() {
        let tmp = project(Style::Modular);
        let prompt = build_project_prompt("demo", "src", tmp.path(), None).unwrap();
        assert!(prompt.contains("src/main.py"));
        assert!(prompt.contains("auto-mount"));
        assert!(prompt.contains("registry dict"));
        assert!(prompt.contains("Protocol"));
        assert!(prompt.contains("create_all"));
    }

    #[test]
    fn project_prompt_uses_custom_task() {
        let tmp = project(Style::Official);
        let prompt = build_project_prompt(
            "demo",
            "app",
            tmp.path(),
            Some("task manager with projects"),
        )
        .unwrap();
        assert!(prompt.contains("task manager with projects"));
    }
}
