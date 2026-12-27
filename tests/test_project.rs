//! Tests for the ``fastgen new`` project scaffold (official layout by default,
//! modular layout via ``--style modular``).

use std::path::Path;

use fastgen_cli::generators::{
    core::generate_core,
    module::generate_module,
    project::generate_project,
    registry::{list_registered, read_registry, register_module},
};
use fastgen_cli::layout::{read_config, read_style, source_dir_name, Style};

fn proj() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    generate_project(
        "my_app",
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

fn modular_proj() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    generate_project(
        "my_app",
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

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn test_new_creates_official_fastapi_layout() {
    let tmp = proj();
    let expected = [
        ".env",
        ".env.example",
        ".gitignore",
        ".python-version",
        ".fastgen.json",
        "pyproject.toml",
        "README.md",
        "app/__init__.py",
        "app/main.py",
        "app/dependencies.py",
        "app/core/__init__.py",
        "app/core/config.py",
        "app/core/database.py",
        "app/models/__init__.py",
        "app/schemas/__init__.py",
        "app/routers/__init__.py",
        "tests/__init__.py",
        "tests/conftest.py",
        "tests/test_health.py",
        "alembic.ini",
        "migrations/env.py",
        "migrations/script.py.mako",
        "migrations/versions/0001_initial.py",
    ];
    for rel in expected {
        assert!(tmp.path().join(rel).exists(), "missing {rel}");
    }
}

#[test]
fn test_new_official_layout_files() {
    let tmp = proj();
    assert!(read(&tmp.path().join(".gitignore")).contains(".env"));
    assert!(read(&tmp.path().join(".env")).starts_with("DATABASE_URL="));
    let main = read(&tmp.path().join("app").join("main.py"));
    assert!(main.contains("from app.core.database import engine"));
    assert!(main.contains("from app.routers import routers"));
    assert!(main.contains("for _import_path in routers.values():"));
    assert!(main.contains("app.include_router(_module.router)"));
    assert!(
        read(&tmp.path().join("app").join("dependencies.py")).contains("SessionDep = Annotated")
    );
    let conftest = read(&tmp.path().join("tests").join("conftest.py"));
    assert!(conftest.contains("from app.main import app"));
    assert!(conftest.contains("dependency_overrides[get_session]"));
    assert!(conftest.contains("StaticPool"));
    assert!(read(&tmp.path().join("pyproject.toml")).contains("name = \"my_app\""));
    assert!(read(&tmp.path().join("app").join("routers").join("__init__.py"))
        .contains("routers: dict[str, str] = {"));
}

#[test]
fn test_generated_async_generators_use_async_generator_annotation() {
    let tmp = proj();
    let main = read(&tmp.path().join("app").join("main.py"));
    assert!(!main.contains("AsyncIterator"));
    assert!(main.contains("async def lifespan(app: FastAPI) -> AsyncGenerator[None, None]"));
    let conftest = read(&tmp.path().join("tests").join("conftest.py"));
    assert!(!conftest.contains("AsyncIterator"));
    assert!(conftest.contains("AsyncGenerator[AsyncClient, None]"));
}

#[test]
fn test_new_writes_layout_config() {
    let tmp = proj();
    let config = read_config(tmp.path());
    assert_eq!(config.get("source_dir").unwrap(), "app");
    assert_eq!(config.get("style").unwrap(), "official");
    assert_eq!(source_dir_name(tmp.path()), "app");
    assert_eq!(read_style(tmp.path()), Style::Official);
}

#[test]
fn test_new_core_uses_app_imports() {
    let tmp = proj();
    assert!(
        read(&tmp.path().join("app").join("core").join("database.py"))
            .contains("from app.core.config import settings")
    );
}

#[test]
fn test_make_router_in_official_layout() {
    let tmp = proj();
    fastgen_cli::generators::official::generate_router("user", tmp.path(), None, false, false)
        .unwrap();
    register_module(tmp.path(), "user", None, Style::Official, false).unwrap();

    let router = tmp.path().join("app").join("routers").join("user.py");
    assert!(router.exists());
    let text = read(&router);
    assert!(text.contains("router = APIRouter(prefix=\"/users\""));
    assert!(text.contains("from fastapi import APIRouter"));

    assert_eq!(
        read_registry(tmp.path(), None, Style::Official),
        vec![("user".to_string(), "app.routers.user".to_string())]
    );
    let names: Vec<String> = list_registered(tmp.path(), None, Style::Official)
        .into_iter()
        .map(|(name, _, _)| name)
        .collect();
    assert_eq!(names, vec!["user".to_string()]);
}

#[test]
fn test_new_modular_layout_keeps_v1_structure() {
    let tmp = modular_proj();
    assert!(tmp.path().join("src").join("main.py").exists());
    assert!(tmp
        .path()
        .join("src")
        .join("modules")
        .join("__init__.py")
        .exists());
    assert!(tmp.path().join("src").join("core").join("config.py").exists());
    assert!(!tmp.path().join("app").exists());
    assert!(!tmp.path().join("src").join("dependencies.py").exists());
    let config = read_config(tmp.path());
    assert_eq!(config.get("source_dir").unwrap(), "src");
    assert_eq!(config.get("style").unwrap(), "modular");
    assert_eq!(read_style(tmp.path()), Style::Modular);
    let main = read(&tmp.path().join("src").join("main.py"));
    assert!(main.contains("from src.modules import modules"));
    assert!(main.contains("from src.core.database import engine"));
}

#[test]
fn test_make_module_in_modular_src_layout() {
    let tmp = modular_proj();
    generate_module("user", tmp.path(), None, false, false).unwrap();
    register_module(tmp.path(), "user", None, Style::Modular, false).unwrap();

    let module_dir = tmp.path().join("src").join("modules").join("user");
    assert!(module_dir.join("application").join("schemas.py").exists());
    assert!(module_dir
        .join("application")
        .join("user_service.py")
        .exists());
    assert!(module_dir.join("api").join("router.py").exists());
    assert!(module_dir.join("domain").join("model.py").exists());
    assert!(module_dir.join("domain").join("repository.py").exists());
    assert!(module_dir
        .join("infrastructure")
        .join("user_repository.py")
        .exists());
    assert!(read(&module_dir.join("api").join("router.py"))
        .contains("from src.core.database import get_session"));

    assert_eq!(
        read_registry(tmp.path(), None, Style::Modular),
        vec![("user".to_string(), "src.modules.user".to_string())]
    );
    let names: Vec<String> = list_registered(tmp.path(), None, Style::Modular)
        .into_iter()
        .map(|(name, _, _)| name)
        .collect();
    assert_eq!(names, vec!["user".to_string()]);
}

#[test]
fn test_make_module_in_app_layout_backwards_compatible() {
    let tmp = tempfile::tempdir().unwrap();
    generate_module("user", tmp.path(), None, false, false).unwrap();
    register_module(tmp.path(), "user", None, Style::Modular, false).unwrap();

    assert!(tmp
        .path()
        .join("app")
        .join("modules")
        .join("user")
        .join("api")
        .join("router.py")
        .exists());
    assert_eq!(
        read_registry(tmp.path(), None, Style::Modular),
        vec![("user".to_string(), "app.modules.user".to_string())]
    );
    assert_eq!(source_dir_name(tmp.path()), "app");
    // No config: `app/modules` on disk marks the project as modular.
    assert_eq!(read_style(tmp.path()), Style::Modular);
}

#[test]
fn test_generate_core_skips_existing_code() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("src").join("core")).unwrap();
    std::fs::write(
        tmp.path().join("src").join("core").join("config.py"),
        "# custom config\n",
    )
    .unwrap();
    let files = generate_core(tmp.path(), Some("src"), Style::Modular, false).unwrap();
    assert_eq!(
        read(&tmp.path().join("src").join("core").join("config.py")),
        "# custom config\n"
    );
    assert!(!files.iter().any(|f| {
        f.path.file_name() == Some(std::ffi::OsStr::new("config.py"))
            && f.status == fastgen_cli::writers::Status::Created
    }));
    assert!(tmp
        .path()
        .join("src")
        .join("core")
        .join("database.py")
        .exists());
    assert!(!tmp.path().join("src").join("dependencies.py").exists());
}

#[test]
fn test_generate_core_official_adds_dependencies_never_overwrites() {
    let tmp = tempfile::tempdir().unwrap();
    let files = generate_core(tmp.path(), Some("app"), Style::Official, false).unwrap();
    assert!(files
        .iter()
        .any(|f| f.path.ends_with("dependencies.py")));
    let deps = tmp.path().join("app").join("dependencies.py");
    assert!(read(&deps).contains("from app.core.database import get_session"));

    std::fs::write(&deps, "# custom deps\n").unwrap();
    generate_core(tmp.path(), Some("app"), Style::Official, false).unwrap();
    assert_eq!(read(&deps), "# custom deps\n");
}
