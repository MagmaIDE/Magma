# CLAUDE.md

This file provides guidance to AI coding agents when working in this repository.

See [AGENTS.md](AGENTS.md) for sprint completion gates (tests, docs, file-size limits) that apply to every contribution.

---

## Build & Test

```bash
# Build tree-sitter grammar libraries (required once per checkout)
cargo xtask grammars --all

# Build with default features (includes janet)
cargo build --features janet

# Run the full workspace test suite
cargo test --workspace --features janet

# Run a single test by name substring
cargo test --features janet buffer_major_mode

# Run Janet API tests in crates/scripting
cargo test -p scripting --features janet

# Enable runtime logging (error, warn, info, debug, trace)
MAGMA_LOG=debug cargo run --features janet
```

---

## Architecture

Magma is split into a **Rust kernel**, a **Janet userland**, and a **Slint GUI shell**.

```
Slint shell:    crates/slint-shell (UI chrome, panels, pickers, overlays, pane blit)
Rust kernel:    crates/kernel + leaf crates (Editor state, text/rope, events, commands,
                keymaps, LSP/DAP/VCS/DB/agent/project/index, bgpool)
Janet bridge:   crates/scripting (evil-janet FFI, capability enforcement, panic boundaries)
Janet userland: builtins/ + plugins/ (keybindings, major modes, language packs, themes)
```

### Key Workspace Crates

| Path | Responsibility |
|------|----------------|
| `crates/kernel` | Core `Editor` state, command registry, background runtime & handlers, rendering, boot |
| `crates/slint-shell` | Native Slint GUI shell (`ui/`, `actions/`, `projection/`, `sync/`, `pane/`) |
| `crates/scripting` | Janet VM lifecycle, FFI C-function modules (`*_api.rs`), capability & panic boundaries |
| `crates/text` | Rope, `Document`, `Buffer`, `BufferView`, transactions, anchors, undo, anchored diagnostics |
| `crates/semantic` | LSP wire protocol & client, tree-sitter registry, semantic tokens, document symbols |
| `crates/bgpool` | Priority-lane tokio background pool (`Foreground`, `Indexing`, `Maintenance`) with coalescing |
| `crates/view_tree` | Split/tab pane layout tree and geometry redistribution |
| `crates/surface` / `crates/gpu` | 2-D char-cell `Surface` and dynamic `ab_glyph` glyph atlas |
| `crates/event` / `crates/keymap` / `crates/extension` | Event bus, layered keymaps, capability registry (`Filesystem`, `Network`, `ProcessExecution`, `EditorAccess`) |
| `crates/project` / `crates/index` / `crates/run_config` | Project detection, `.gitignore` walk, persistent JSONL symbol index, run configurations |
| `crates/vcs` / `crates/debug_model` / `crates/db` / `crates/agent` | VCS backends, DAP model, SQLite/Postgres/MySQL/MSSQL client, coding agent runtime |

### Janet Userland

- `builtins/editor_keybindings.janet` — default non-modal editor keybindings
- `builtins/init.janet` — commands, major modes, plugin loader, LSP/tree-sitter/preview/devtools hooks
- `plugins/<name>/` — bundled language and theme plugins (`manifest.janet`, `main.janet`, `syntax.scm`, `folds.scm`, `snippets.janet`)

### Janet FFI Rules

- Acquire `scripting::JANET_VM_LOCK.lock().unwrap_or_else(|e| e.into_inner())` in every Janet test.
- Never invoke a Janet-defined command from inside a Janet event handler fiber (`janet_continue` does not nest across direct fiber C-callbacks); invoke Rust commands instead.
- All mutating editor/buffer/option/command APIs enforce `Capability::EditorAccess`, filesystem APIs enforce `Filesystem`, network APIs enforce `Network`, and process/task/scheduler APIs enforce `ProcessExecution`.
- Every new Janet C function must be documented in `docs/api/janet-api.md`.

### Test Layout

- Pure Rust integration tests: `src/tests/<feature>_tests.rs` (registered in `src/tests/mod.rs`)
- Janet API tests: `crates/scripting/tests/<feature>_janet_tests.rs` (under `#[cfg(feature = "janet")]`)
- Unit tests live alongside their crate modules (`crates/<name>/src/`)
