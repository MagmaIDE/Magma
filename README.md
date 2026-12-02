# Magma

**A programmable native IDE — Rust kernel, Janet userland, live at runtime.**

Magma separates state and performance-critical primitives in a **Rust kernel** (`crates/kernel`, `crates/text`, `crates/semantic`) from user-facing behavior, keybindings, language integrations, and workflows in a **Janet userland** (`builtins/`, `plugins/`), rendered through a native **Slint** shell (`crates/slint-shell`).

## Features

- **Fast Rust editing core** — rope-backed documents, normalized parallel-edit transactions, anchor-tracked marks/breakpoints/diagnostics, inverse-transaction undo, and multi-cursor editing.
- **Native Slint IDE shell** — project explorer with VCS status and filtering, split editor panes, fuzzy pickers (files, symbols, buffers, commands), document outline, interactive PTY terminal, build/test/run configurations, database explorer, Markdown/CSV/SVG live preview, and an integrated coding agent dock.
- **Language intelligence** — multi-LSP per buffer, 50+ dynamically loaded tree-sitter grammars with language injections, completion, hover, signature help, inlay hints, code actions, references, formatting, and multi-file rename preview.
- **Live programmability** — modify commands, keymaps, themes, and plugins at runtime in Janet with capability-gated extensions (`:filesystem`, `:network`, `:process-execution`, `:editor-access`).
- **Debugging & VCS** — native DAP debugger client/panel and Git/Hg/SVN/JJ version control with hunk staging, blame, diff bar, and commit history.

## Quick Start

See [Building Magma](docs/guide/building.md) for OS prerequisites, then:

```bash
cargo xtask grammars --all
cargo build --release
./target/release/magma
```

## Testing

```bash
cargo test --workspace --features janet
```

## Documentation

Browse the full [Documentation Index](docs/README.md), or jump straight to:

- **Guides:** [Getting Started](docs/guide/getting-started.md) · [Building](docs/guide/building.md) · [Configuration](docs/guide/configuration.md) · [Options](docs/guide/options.md) · [Plugin Development](docs/guide/plugin-development.md) · [Tree-sitter Grammars](docs/guide/grammars.md)
- **API & Contracts:** [Janet API Reference](docs/api/janet-api.md) · [Events](docs/api/events.md) · [Plugin Manifest & Templates](docs/api/plugins-templates.md) · [API Versioning](docs/api/versioning.md)
- **Architecture:** [Overview](docs/architecture/overview.md) · [Workspace Crates](docs/architecture/workspace-crates.md) · [GUI Architecture](docs/architecture/gui-architecture.md) · [Rust Core](docs/architecture/rust-core.md)
- **Contributing:** [Agent & Contributor Gates](AGENTS.md)

## License

[GPL-3.0](LICENSE) — GPLv3 is the license under which Slint is available for
open source projects; distributing Magma under it covers Slint's GPL option
without requiring the Royalty-free attribution badge or its field-of-use
restrictions.
