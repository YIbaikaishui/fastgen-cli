<div align="center">

<img src="./assets/logo.svg" width="56" alt="fastgen logo">

# fastgen-cli

**FastAPI 项目与 CRUD 脚手架生成器，用 Rust 编写。**

按 FastAPI 官方推荐目录结构生成项目，一键产出可直接运行的 CRUD 资源，
并持续校验路由注册表与自动挂载。

[![PyPI version](https://img.shields.io/pypi/v/fastgen-cli.svg)](https://pypi.org/project/fastgen-cli/)
[![PyPI downloads](https://img.shields.io/pypi/dm/fastgen-cli)](https://pypi.org/project/fastgen-cli/)
[![Rust](https://img.shields.io/badge/written%20in-Rust-dea584.svg)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English](README.md) | [简体中文](README.zh-CN.md)

</div>

---

## 为什么用 fastgen-cli？

FastAPI 官方推荐了一套项目结构 —— `routers/`、`models/`、`schemas/`、
`dependencies.py` —— 但并没有帮你把这些目录和依赖接好。每个新项目都会长出
略有不同的目录、重复的 session 依赖和手写的路由 import。

**fastgen-cli** 帮你生成这套结构，并在项目增长时保持它的一致性：

- **默认 FastAPI 官方目录结构** —— `fastgen new my-app` 生成 `app/`：
  `main.py`、`dependencies.py`（`SessionDep`）、`core/`、`models/`、
  `schemas/`、`routers/` 以及自动维护的路由注册表，外加带内存数据库 fixture
  的 `tests/` 与 Alembic 迁移。
- **一条命令产出可用 CRUD** —— `fastgen make resource item --fields
  "name:str, price:decimal"` 直接写出 model、schemas、内联 `SessionDep` 路由
  和测试，没有 service / repository 样板层。
- **路由与 Schema 骨架** —— `make router`、`make schema` 生成骨架并自动注册，
  路由自动挂载。
- **结构体检** —— `fastgen doctor` 检测注册表过期条目、未挂载路由、损坏的
  auto-mount 块，`--fix` 自动修复可修项。
- **Rust 单文件二进制** —— 启动即用，运行工具本身不需要 Python 运行时。
- **AI 代理可选** —— 传入 `--ai "<需求>"` 才会把骨架交给 `codex`/`opencode`；
  不传时所有命令都是纯确定性的脚手架生成。
- **不覆盖你的代码** —— 已存在的文件默认跳过，除非显式 `--force`。

## 安装

用 `uvx` 即用即走：

```bash
uvx fastgen-cli new my-app
```

或者常驻安装：

```bash
uv tool install fastgen-cli     # 或：pip install fastgen-cli / uv add fastgen-cli
```

`fastgen` 是打包在 wheel 里的单个 Rust 二进制，安装后直接进入 `PATH`。
已发布 Linux（x86_64 / aarch64）、macOS（Intel / Apple Silicon）与 Windows 的 wheel。

## 快速开始

```bash
fastgen new my-app
cd my-app
uv sync
uv run alembic upgrade head
uv run uvicorn app.main:app --reload
# 接口文档：http://localhost:8000/docs
```

继续加功能：

```bash
fastgen make router healthz
fastgen make schema billing
fastgen make resource item --fields "name:str, price:decimal, active:bool?"
fastgen list
fastgen doctor
```

## 生成的项目（official 官方结构）

```
my-app/
├── app/
│   ├── main.py              # FastAPI 入口；路由从注册表自动挂载
│   ├── dependencies.py      # SessionDep = Annotated[AsyncSession, Depends(get_session)]
│   ├── core/
│   │   ├── config.py        # pydantic-settings，读取 .env
│   │   └── database.py      # 异步 SQLAlchemy Base / engine / get_session
│   ├── models/              # SQLAlchemy 2.0 模型（一个实体一个文件）
│   ├── schemas/             # Pydantic XBase/XCreate/XUpdate/XRead
│   └── routers/
│       ├── __init__.py      # 路由注册表：routers: dict[str, str] = {...}
│       └── item.py          # APIRouter(prefix="/items", tags=["items"])
├── tests/
│   ├── conftest.py          # 内存 SQLite engine + get_session 覆盖
│   ├── test_health.py
│   └── test_item.py         # 由 `make resource` 生成
├── migrations/              # Alembic（env.py 会导入 app/models 下所有模型）
├── alembic.ini
├── pyproject.toml
├── .env / .env.example
└── .fastgen.json            # {"source_dir": "app", "style": "official"}
```

`fastgen make resource` 在该结构下生成四个文件：

| 文件 | 内容 |
| --- | --- |
| `app/models/<name>.py` | 按 `--fields` 生成的 SQLAlchemy 模型 |
| `app/schemas/<name>.py` | `XBase` / `XCreate` / `XUpdate` / `XRead` / `XPage` |
| `app/routers/<name>.py` | 使用 `SessionDep` 的内联 CRUD 路由（无 service/repository 层） |
| `tests/test_<name>.py` | 针对内存数据库的端到端 CRUD 测试 |

## 命令一览

| 命令 | 作用 |
| --- | --- |
| `fastgen new <name>` | 生成 FastAPI 官方推荐项目结构（默认） |
| `fastgen new <name> --style modular` | 生成 v1 的 `<src>/modules/<feature>/` 结构 |
| `fastgen new <name> --layout <名称\|URL>` | 克隆 layout 仓库（远程 layout 目前均为 modular） |
| `fastgen make router <name>` | 在 `<src>/routers/` 生成路由骨架并注册、挂载 |
| `fastgen make schema <name>` | 在 `<src>/schemas/` 生成 schema 骨架 |
| `fastgen make resource <name> --fields ...` | 按项目 style 生成完整 CRUD |
| `fastgen make module <name>` | modular 骨架；official 项目中等价于 `make router` |
| `fastgen list` | 列出已注册的路由/模块、导入路径与 docstring |
| `fastgen doctor [--fix] [--json]` | 检测（并修复）注册表 / auto-mount / 语法漂移 |
| `fastgen init alembic` | 为已有项目补齐 Alembic |

`--fields` 支持的类型：`str`、`text`、`int`、`float`、`decimal`、`bool`、
`datetime`、`date`、`uuid`；类型后加 `?` 表示可选（如 `active:bool?`）。

## v2.0.0：默认切换为 FastAPI 官方结构

2.0.0 把默认项目结构切换为 FastAPI 官方推荐布局：

- `fastgen new` 默认生成 `app/`（`routers/`、`models/`、`schemas/`、
  `dependencies.py`），`.fastgen.json` 写入 `style: "official"`，并提示
  `uvicorn app.main:app`。
- official 项目里的 `fastgen make resource` 生成四文件内联 CRUD（model +
  schemas + router + tests），不包含 service、repository、`Protocol` 层。
- v1 结构继续完整支持，只需加 `--style modular`：

  ```bash
  fastgen new legacy-app --style modular   # src/main.py + src/modules/<feature>/
  ```

  已有 v1 项目（`.fastgen.json` 中 `source_dir: "src"`，或磁盘上存在
  `<src>/modules/`）会被自动识别为 modular，无需迁移，`make module` /
  `make resource` 照常工作。
- 远程 layout 仓库（`advanced`、`auth`、`basic`）本阶段保持 modular。
- `make router` / `make schema` 仅用于 official 项目，在 modular 项目中会明确
  报错并提示改用 `make module`；official 项目中的 `make module` 等价于
  `make router`，并打印弃用提示。

## 两种项目 style

`fastgen` 识别两种 style，记录在 `.fastgen.json` 中，缺失时按磁盘结构推断：

| Style | 源码目录 | 结构 | 注册表 |
| --- | --- | --- | --- |
| `official`（默认） | `app/` | `routers/`、`models/`、`schemas/`、`dependencies.py` | `app/routers/__init__.py`（`routers: dict[str, str]`） |
| `modular`（v1） | `src/`（或旧版 `app/`） | `modules/<feature>/{domain,application,infrastructure,api,tests}` | `<src>/modules/__init__.py`（`modules: dict[str, str]`） |

两种 style 共用同一套注册表约定和 `main.py` auto-mount 块，`list`、`doctor`
与 AI prompt 都会按项目 style 自动适配。

## AI 代理流程（可选）

```bash
fastgen make resource item --fields "name:str, price:decimal"
fastgen new my-app --ai "一个带项目和任务的任务管理器"
fastgen make module billing --ai "发票与明细行"
```

传入 `--ai` 时，fastgen 会把确定性骨架和结构约定交给 `codex`（优先）或
`opencode`，随后自动核对注册表并对改动做语法检查。不传 `--ai` 时只做文件生成，
不会调用任何代理。可用 `--agent codex|opencode` 或 `FASTGEN_AGENT_CMD` 覆盖检测。

## 开发

```bash
cargo test
cargo clippy --all-targets
cargo build --release
```

## License

MIT
