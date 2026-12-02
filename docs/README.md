# Magma Documentation

**A programmable native IDE — Rust kernel, Janet userland, live at runtime.**

Magma splits state and performance-critical primitives in a **Rust kernel** (`crates/kernel`, `crates/text`, `crates/semantic`) from user-facing behavior, keybindings, language integrations, and workflows in a **Janet userland** (`builtins/`, `plugins/`), rendered through a native **Slint** shell (`crates/slint-shell`).

---

## Guides

Start here to build, run, configure, or extend Magma:

| Document | Purpose |
|----------|---------|
| [Getting Started](guide/getting-started.md) | First launch, editing basics, keybindings, CLI flags, and daily dev loop |
| [Building Magma](guide/building.md) | Prerequisites by OS (macOS, Linux, Windows), grammars, and environment variables |
| [Configuration](guide/configuration.md) | Writing `~/.config/magma/init.janet`, keymaps, hooks, faces, and themes |
| [Options Reference](guide/options.md) | Every registered user option, its type, default value, and description |
| [Plugin Development](guide/plugin-development.md) | Creating language, theme, and workflow plugins with manifests, LSP, and formatters |
| [Tree-sitter Grammars](guide/grammars.md) | Building, verifying, and shipping grammar shared libraries via `cargo xtask grammars` |

## API & Contracts

Authoritative references for Janet scripting and extension authors:

| Document | Purpose |
|----------|---------|
| [Janet API Reference](api/janet-api.md) | Complete reference for every Janet C function and runtime module |
| [Event Contract Reference](api/events.md) | Named events emitted by the Rust core, payload keys, and emitters |
| [Plugin Manifest & Templates](api/plugins-templates.md) | Full `plugin/define` schema, capabilities, toolchains, and New Project templates |
| [API Versioning](api/versioning.md) | `magma-api-version`, compatibility checks, and migration policy |

## Architecture

How Magma's kernel, shell, and runtime fit together:

| Document | Purpose |
|----------|---------|
| [Architecture Overview](architecture/overview.md) | High-level kernel / userland / shell layers and design philosophy |
| [Workspace Crates](architecture/workspace-crates.md) | Multi-crate workspace boundaries, re-exports, and dependency graph |
| [Rust Core (Kernel)](architecture/rust-core.md) | `Editor` state, subsystems, and kernel crate layout |
| [GUI Architecture (Slint Shell)](architecture/gui-architecture.md) | Slint chrome, projection/sync/actions loop, and editor pane `Surface` |
| [Janet Runtime](architecture/janet-runtime.md) | Embedded Janet VM, FFI bridge, and builtin loading |
| [Buffers](architecture/buffers.md) | Rope documents, transactions, undo, and anchor tracking |
| [Event System](architecture/events.md) | Event bus design, queue-then-drain dispatch, and hook chains |
| [Command System](architecture/commands.md) | Command registry, argument specs, and dispatch |
| [Keymaps](architecture/keymaps.md) | Layered keymap resolution (`global` → `mode` → `buffer-local`) |
| [Concurrency](architecture/concurrency.md) | Single-threaded UI ownership and background worker pools |
| [Memory Budgets](architecture/memory.md) | Memory limits and bounded caches |
| [Plugin Host](architecture/plugins.md) | Discovery, capability enforcement, and lifecycle |
| [REPL](architecture/repl.md) | `*repl*` buffer design and live evaluation |
| [Icon System](architecture/icons.md) | Icon design language, technology marks, and theme-aware tinting |
| [ODBC Packaging](architecture/odbc-packaging.md) | Database ODBC driver resolution and packaging notes |

## Examples

- [`examples/init.janet`](examples/init.janet) — starter user configuration
- [`examples/vim.janet`](examples/vim.janet) — example modal editing layer built on Magma's mode/keymap API

## Contributing & History

- [Agent & Contributor Working Instructions](../AGENTS.md) — architecture rules and sprint completion gates
- [Archive](archive/README.md) — historical engineering audits, architecture/UX reviews, and past redesign plans
