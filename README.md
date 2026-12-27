<div align="center">

<img src="./assets/logo.svg" width="56" alt="fastgen logo">

# fastgen-cli

**A FastAPI project and CRUD scaffold generator, written in Rust.**

Scaffold the FastAPI-recommended project structure, generate working CRUD
resources, and keep the router registry honest — in one command.

[![PyPI version](https://img.shields.io/pypi/v/fastgen-cli.svg)](https://pypi.org/project/fastgen-cli/)
[![PyPI downloads](https://img.shields.io/pypi/dm/fastgen-cli)](https://pypi.org/project/fastgen-cli/)
[![Rust](https://img.shields.io/badge/written%20in-Rust-dea584.svg)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English](README.md) | [简体中文](README.zh-CN.md)

</div>

---

## Why fastgen-cli?

FastAPI ships with a recommended project layout — `routers/`, `models/`,
`schemas/`, `dependencies.py` — but leaves wiring it up to you. Every new
project ends up with slightly different folders, duplicated session helpers and
hand-maintained router imports.

**fastgen-cli** generates that structure for you, and keeps it consistent as
the project grows:

- **Official FastAPI layout by default** — `fastgen new my-app` creates `app/`
  with `main.py`, `dependencies.py` (`SessionDep`), `core/`, `models/`,
  `schemas/`, `routers/` and an auto-maintained router registry, plus `tests/`
  with in-memory DB fixtures and Alembic migrations.
- **Working CRUD in one command** — `fastgen make resource item --fields
  "name:str, price:decimal"` writes the model, schemas, inline `SessionDep`
  router and tests. No service / repository ceremony.
- **Router and schema skeletons** — `make router` and `make schema` scaffold
  the pieces and register the router so it mounts automatically.
- **Structure checks** — `fastgen doctor` detects stale registry entries,
  unmounted routers and broken auto-mount blocks; `--fix` repairs what it can.
- **Rust binary** — one self-contained executable, instant startup, no Python
  runtime needed to run the tool.
- **Opt-in AI agent** — pass `--ai "<spec>"` to hand the scaffold to
  `codex`/`opencode`; without it every command is a pure deterministic scaffold.
- **Never overwrites your code** — existing files are skipped unless `--force`.

## Installation

Run on demand with `uvx`:

```bash
uvx fastgen-cli new my-app
```

Or install permanently:

```bash
uv tool install fastgen-cli     # or: pip install fastgen-cli / uv add fastgen-cli
```

`fastgen` is a single self-contained Rust binary shipped inside the wheel and
installed onto `PATH` as `fastgen`. Wheels are published for Linux (x86_64 /
aarch64), macOS (Intel / Apple Silicon) and Windows.

## Quick start

```bash
fastgen new my-app
cd my-app
uv sync
uv run alembic upgrade head
uv run uvicorn app.main:app --reload
# docs at http://localhost:8000/docs
```

Add features:

```bash
fastgen make router healthz
fastgen make schema billing
fastgen make resource item --fields "name:str, price:decimal, active:bool?"
fastgen list
fastgen doctor
```

## Generated project (official layout)

```
my-app/
├── app/
│   ├── main.py              # FastAPI app; routers auto-mount from the registry
│   ├── dependencies.py      # SessionDep = Annotated[AsyncSession, Depends(get_session)]
│   ├── core/
│   │   ├── config.py        # pydantic-settings, reads .env
│   │   └── database.py      # async SQLAlchemy Base / engine / get_session
│   ├── models/              # SQLAlchemy 2.0 models (one file per entity)
│   ├── schemas/             # Pydantic XBase/XCreate/XUpdate/XRead schemas
│   └── routers/
│       ├── __init__.py      # router registry: routers: dict[str, str] = {...}
│       └── item.py          # APIRouter(prefix="/items", tags=["items"])
├── tests/
│   ├── conftest.py          # in-memory SQLite engine + get_session override
│   ├── test_health.py
│   └── test_item.py         # generated with `make resource`
├── migrations/              # Alembic (env.py imports every model in app/models)
├── alembic.ini
├── pyproject.toml
├── .env / .env.example
└── .fastgen.json            # {"source_dir": "app", "style": "official"}
```

`fastgen make resource` generates four files in this layout:

| File | Contents |
| --- | --- |
| `app/models/<name>.py` | SQLAlchemy model with columns from `--fields` |
| `app/schemas/<name>.py` | `XBase` / `XCreate` / `XUpdate` / `XRead` / `XPage` |
| `app/routers/<name>.py` | Inline CRUD router using `SessionDep` (no service/repository layers) |
| `tests/test_<name>.py` | End-to-end CRUD tests against the in-memory DB |

## Commands

| Command | What it does |
| --- | --- |
| `fastgen new <name>` | Scaffold the official FastAPI project layout (default) |
| `fastgen new <name> --style modular` | Scaffold the v1 `<src>/modules/<feature>/` layout |
| `fastgen new <name> --layout <name\|url>` | Clone a layout repository (remote layouts are modular) |
| `fastgen make router <name>` | Router skeleton in `<src>/routers/`, registered + auto-mounted |
| `fastgen make schema <name>` | Schema skeleton in `<src>/schemas/` |
| `fastgen make resource <name> --fields ...` | Complete CRUD slice for the project's style |
| `fastgen make module <name>` | Modular skeleton; alias for `make router` in official projects |
| `fastgen list` | List registered routers/modules with import paths and docstrings |
| `fastgen doctor [--fix] [--json]` | Detect (and repair) registry / auto-mount / syntax drift |
| `fastgen init alembic` | Add Alembic to an existing project |

Field types for `--fields`: `str`, `text`, `int`, `float`, `decimal`, `bool`,
`datetime`, `date`, `uuid`; append `?` to make a field optional
(e.g. `active:bool?`).

## v2.0.0 — official layout by default

Version 2.0.0 switches the default project structure to FastAPI's recommended
layout:

- `fastgen new` now creates `app/` (`routers/`, `models/`, `schemas/`,
  `dependencies.py`) with `style: "official"` in `.fastgen.json`, and prints
  `uvicorn app.main:app`.
- `fastgen make resource` in an official project writes the four-file inline
  CRUD slice (model + schemas + router + tests); there is no service,
  repository or `Protocol` layer.
- The v1 structure is still fully supported under `--style modular`:

  ```bash
  fastgen new legacy-app --style modular   # src/main.py + src/modules/<feature>/
  ```

  Existing v1 projects (`.fastgen.json` with `source_dir: "src"`, or a
  `<src>/modules/` directory on disk) are detected automatically as modular —
  no migration is required, and `make module` / `make resource` keep working
  on them.
- Remote layout repositories (`advanced`, `auth`, `basic`) remain modular for
  now.
- `make router` / `make schema` are official-only and fail with a hint to use
  `make module` in a modular project; `make module` in an official project is
  an alias for `make router` with a deprecation notice.

## Project styles

`fastgen` recognises two styles, recorded in `.fastgen.json` and otherwise
inferred from disk:

| Style | Source dir | Layout | Registry |
| --- | --- | --- | --- |
| `official` (default) | `app/` | `routers/`, `models/`, `schemas/`, `dependencies.py` | `app/routers/__init__.py` (`routers: dict[str, str]`) |
| `modular` (v1) | `src/` (or legacy `app/`) | `modules/<feature>/{domain,application,infrastructure,api,tests}` | `<src>/modules/__init__.py` (`modules: dict[str, str]`) |

Both styles share the same registry contract and auto-mount block in
`main.py`, so `list`, `doctor` and the AI prompts adapt to whichever style the
project uses.

## AI agent flow (opt-in)

```bash
fastgen make resource item --fields "name:str, price:decimal"
fastgen new my-app --ai "a task manager with projects and tasks"
fastgen make module billing --ai "invoices with line items"
```

With `--ai`, fastgen hands the deterministic scaffold and a structure contract
to `codex` (preferred) or `opencode`, then reconciles the registry and
syntax-checks what changed. Without `--ai`, nothing is executed beyond file
generation. Use `--agent codex|opencode` or `FASTGEN_AGENT_CMD` to override
detection.

## Development

```bash
cargo test
cargo clippy --all-targets
cargo build --release
```

## License

MIT
