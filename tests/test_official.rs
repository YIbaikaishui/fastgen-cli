//! Tests for the official FastAPI layout (v2 default): `new`, `make router`,
//! `make schema`, `make resource`, `list`, `doctor`, dry-run and overwrite rules.

use std::path::Path;

use fastgen_cli::cli::run_with;
use fastgen_cli::generators::official::{
    generate_resource, generate_router, generate_schema,
};
use fastgen_cli::generators::registry::{list_registered, read_registry};
use fastgen_cli::layout::{read_style, Style};
use fastgen_cli::writers::Status;

fn path_str(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn scaffold(tmp: &tempfile::TempDir) -> std::path::PathBuf {
    run_with(["fastgen", "new", "demo", "--dir", path_str(tmp.path())]).unwrap();
    tmp.path().join("demo")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn new_official_tree_and_config() {
    let tmp = tempfile::tempdir().unwrap();
    let root = scaffold(&tmp);
    for rel in [
        "app/main.py",
        "app/dependencies.py",
        "app/core/config.py",
        "app/core/database.py",
        "app/models/__init__.py",
        "app/schemas/__init__.py",
        "app/routers/__init__.py",
        "tests/conftest.py",
        "tests/test_health.py",
        "migrations/env.py",
    ] {
        assert!(root.join(rel).exists(), "missing {rel}");
    }
    let config: serde_json::Value =
        serde_json::from_str(&read(&root.join(".fastgen.json"))).unwrap();
    assert_eq!(config["source_dir"], "app");
    assert_eq!(config["style"], "official");
    assert_eq!(read_style(&root), Style::Official);
    assert!(read(&root.join("app").join("routers").join("__init__.py"))
        .contains("routers: dict[str, str] = {"));
}

#[test]
fn make_router_creates_skeleton_registers_and_mounts() {
    let tmp = tempfile::tempdir().unwrap();
    let root = scaffold(&tmp);
    run_with([
        "fastgen",
        "make",
        "router",
        "healthz",
        "--dir",
        path_str(&root),
    ])
    .unwrap();

    let router = read(&root.join("app").join("routers").join("healthz.py"));
    assert!(router.contains("from fastapi import APIRouter"));
    assert!(router.contains("router = APIRouter(prefix=\"/healthzes\""));
    assert!(router.contains("SessionDep"));
    assert_eq!(
        read_registry(&root, None, Style::Official),
        vec![("healthz".to_string(), "app.routers.healthz".to_string())]
    );
    let listed = list_registered(&root, None, Style::Official);
    assert_eq!(listed[0].2, "Healthz router.");
    assert!(read(&root.join("app").join("main.py")).contains("for _import_path in routers.values():"));
}

#[test]
fn make_schema_creates_skeleton_and_lazy_init() {
    let tmp = tempfile::tempdir().unwrap();
    let root = scaffold(&tmp);
    // Remove the lazily-created init to verify `make schema` recreates it.
    std::fs::remove_file(root.join("app").join("schemas").join("__init__.py")).unwrap();
    run_with([
        "fastgen",
        "make",
        "schema",
        "widget",
        "--dir",
        path_str(&root),
    ])
    .unwrap();
    let schema = read(&root.join("app").join("schemas").join("widget.py"));
    assert!(schema.contains("class WidgetBase(BaseModel):"));
    assert!(schema.contains("class WidgetRead(WidgetBase):"));
    assert!(schema.contains("from_attributes=True"));
    assert!(root.join("app").join("schemas").join("__init__.py").exists());
}

#[test]
fn make_resource_generates_four_files_and_is_clean() {
    let tmp = tempfile::tempdir().unwrap();
    let root = scaffold(&tmp);
    run_with([
        "fastgen",
        "make",
        "resource",
        "item",
        "--fields",
        "name:str, price:decimal",
        "--dir",
        path_str(&root),
    ])
    .unwrap();

    for rel in [
        "app/models/item.py",
        "app/schemas/item.py",
        "app/routers/item.py",
        "tests/test_item.py",
    ] {
        assert!(root.join(rel).exists(), "missing {rel}");
    }
    let model = read(&root.join("app").join("models").join("item.py"));
    assert!(model.contains("class Item(Base):"));
    assert!(model.contains("__tablename__ = \"items\""));
    assert!(model.contains("name: Mapped[str] = mapped_column(String(255))"));
    assert!(model.contains("price: Mapped[Decimal] = mapped_column(Numeric(12, 2))"));
    assert!(model.contains("from decimal import Decimal"));

    let router = read(&root.join("app").join("routers").join("item.py"));
    assert!(router.contains("from app.dependencies import SessionDep"));
    assert!(router.contains("router = APIRouter(prefix=\"/items\", tags=[\"items\"])"));
    for verb in ["@router.post", "@router.get", "@router.patch", "@router.delete"] {
        assert!(router.contains(verb), "router missing {verb}");
    }
    assert!(router.contains("Query(ge=1, le=MAX_LIMIT)"));
    assert!(!router.contains("Service"));
    assert!(!router.contains("Repository"));

    let tests = read(&root.join("tests").join("test_item.py"));
    assert!(tests.contains("\"name\": \"widget\""));
    assert!(tests.contains("\"price\": \"12.34\""));
    assert!(tests.contains("from app.routers import routers"));
    assert!(tests.contains("test_create_read_update_delete"));

    // No service / repository / Protocol layers in the official layout.
    assert!(!root.join("app").join("services").exists());
    assert!(!root.join("app").join("repositories").exists());

    assert_eq!(
        read_registry(&root, None, Style::Official),
        vec![("item".to_string(), "app.routers.item".to_string())]
    );

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_fastgen"))
        .args(["doctor", "--dir", path_str(&root)])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("clean"));
}

#[test]
fn official_resource_lazily_creates_package_inits() {
    let tmp = tempfile::tempdir().unwrap();
    let root = scaffold(&tmp);
    std::fs::remove_file(root.join("app").join("models").join("__init__.py")).unwrap();
    std::fs::remove_file(root.join("app").join("schemas").join("__init__.py")).unwrap();
    generate_resource("item", &root, None, Some("name:str"), false, false).unwrap();
    assert!(root.join("app").join("models").join("__init__.py").exists());
    assert!(root.join("app").join("schemas").join("__init__.py").exists());
}

#[test]
fn make_module_on_official_is_router_alias() {
    let tmp = tempfile::tempdir().unwrap();
    let root = scaffold(&tmp);
    run_with([
        "fastgen",
        "make",
        "module",
        "widget",
        "--dir",
        path_str(&root),
    ])
    .unwrap();
    assert!(root.join("app").join("routers").join("widget.py").exists());
    assert!(!root.join("app").join("modules").exists());
    assert_eq!(
        read_registry(&root, None, Style::Official),
        vec![("widget".to_string(), "app.routers.widget".to_string())]
    );
}

#[test]
fn router_and_schema_are_rejected_in_modular_projects() {
    let tmp = tempfile::tempdir().unwrap();
    run_with([
        "fastgen",
        "new",
        "demo",
        "--style",
        "modular",
        "--dir",
        path_str(tmp.path()),
    ])
    .unwrap();
    let root = tmp.path().join("demo");

    for cmd in ["router", "schema"] {
        let err = run_with([
            "fastgen",
            "make",
            cmd,
            "widget",
            "--dir",
            path_str(&root),
        ])
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("modular layout") && err.contains("make module"),
            "unexpected error for {cmd}: {err}"
        );
    }
}

#[test]
fn make_resource_in_modular_project_uses_modular_layout() {
    let tmp = tempfile::tempdir().unwrap();
    run_with([
        "fastgen",
        "new",
        "demo",
        "--style",
        "modular",
        "--dir",
        path_str(tmp.path()),
    ])
    .unwrap();
    let root = tmp.path().join("demo");
    run_with([
        "fastgen",
        "make",
        "resource",
        "item",
        "--fields",
        "name:str",
        "--dir",
        path_str(&root),
    ])
    .unwrap();
    assert!(root
        .join("src")
        .join("modules")
        .join("item")
        .join("domain")
        .join("model.py")
        .exists());
    assert_eq!(
        read_registry(&root, None, Style::Modular),
        vec![("item".to_string(), "src.modules.item".to_string())]
    );
    assert!(!root.join("app").exists());
}

#[test]
fn dry_run_writes_nothing_for_router_schema_and_resource() {
    let tmp = tempfile::tempdir().unwrap();
    let root = scaffold(&tmp);
    for args in [
        vec!["fastgen", "make", "router", "ghost", "--dry-run", "--dir", path_str(&root)],
        vec!["fastgen", "make", "schema", "ghost", "--dry-run", "--dir", path_str(&root)],
        vec![
            "fastgen",
            "make",
            "resource",
            "ghost",
            "--fields",
            "name:str",
            "--dry-run",
            "--dir",
            path_str(&root),
        ],
    ] {
        run_with(args).unwrap();
    }
    assert!(!root.join("app").join("routers").join("ghost.py").exists());
    assert!(!root.join("app").join("schemas").join("ghost.py").exists());
    assert!(!root.join("app").join("models").join("ghost.py").exists());
    assert!(!root.join("tests").join("test_ghost.py").exists());
    assert!(read_registry(&root, None, Style::Official).is_empty());

    // `fastgen new --dry-run` also leaves nothing behind.
    let out_dir = tempfile::tempdir().unwrap();
    run_with([
        "fastgen",
        "new",
        "dry-demo",
        "--dry-run",
        "--dir",
        path_str(out_dir.path()),
    ])
    .unwrap();
    assert!(!out_dir.path().join("dry-demo").exists());
}

#[test]
fn official_generators_are_idempotent_and_respect_force() {
    let tmp = tempfile::tempdir().unwrap();
    let root = scaffold(&tmp);

    let first = generate_router("widget", &root, None, false, false).unwrap();
    assert!(first.iter().all(|f| f.status == Status::Created));
    let router = root.join("app").join("routers").join("widget.py");
    std::fs::write(&router, "# custom router\n").unwrap();
    let second = generate_router("widget", &root, None, false, false).unwrap();
    assert!(second.iter().all(|f| f.status == Status::Skipped));
    assert_eq!(read(&router), "# custom router\n");
    generate_router("widget", &root, None, true, false).unwrap();
    assert!(read(&router).contains("router = APIRouter"));

    let first = generate_schema("widget", &root, None, false, false).unwrap();
    assert!(first.iter().any(|f| f.status == Status::Created));
    let schema = root.join("app").join("schemas").join("widget.py");
    std::fs::write(&schema, "# custom schema\n").unwrap();
    let second = generate_schema("widget", &root, None, false, false).unwrap();
    assert!(second.iter().all(|f| f.status == Status::Skipped));
    assert_eq!(read(&schema), "# custom schema\n");

    let first = generate_resource("gadget", &root, None, Some("name:str"), false, false).unwrap();
    assert!(first.iter().any(|f| f.status == Status::Created));
    let model = root.join("app").join("models").join("gadget.py");
    std::fs::write(&model, "# custom model\n").unwrap();
    let second = generate_resource("gadget", &root, None, Some("name:str"), false, false).unwrap();
    assert!(second.iter().all(|f| f.status == Status::Skipped));
    assert_eq!(read(&model), "# custom model\n");
}

#[test]
fn list_shows_official_routers_with_docstrings() {
    let tmp = tempfile::tempdir().unwrap();
    let root = scaffold(&tmp);
    run_with([
        "fastgen",
        "make",
        "resource",
        "item",
        "--fields",
        "name:str",
        "--dir",
        path_str(&root),
    ])
    .unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_fastgen"))
        .args(["list", "--dir", path_str(&root)])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("item"));
    assert!(stdout.contains("app.routers.item"));
    assert!(stdout.contains("Item router"));
}

#[test]
fn doctor_flags_router_without_apirouter() {
    let tmp = tempfile::tempdir().unwrap();
    let root = scaffold(&tmp);
    std::fs::write(
        root.join("app").join("routers").join("bare.py"),
        "x = 1\n",
    )
    .unwrap();
    run_with([
        "fastgen",
        "make",
        "router",
        "bare",
        "--dir",
        path_str(&root),
    ])
    .unwrap();
    // `make router` skips the existing file; doctor must flag it.
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_fastgen"))
        .args(["doctor", "--dir", path_str(&root)])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("module-without-router"));
}
