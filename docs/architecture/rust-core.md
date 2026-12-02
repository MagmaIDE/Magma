# Rust Core (Kernel Layer)

Magma's Rust kernel is organized as a multi-crate workspace coordinated by `crates/kernel`. Lower-level, self-contained primitives live in focused workspace crates (`crates/text`, `crates/event`, `crates/keymap`, `crates/surface`, `crates/vcs`, `crates/semantic`, etc.), while `crates/kernel` owns `Editor`, ties subsystems together, and exposes the stable API consumed by both `crates/slint-shell` and `crates/scripting`.

See [Workspace Crates](workspace-crates.md) for the full dependency graph and extraction boundaries across all workspace members.

## Kernel Subsystem Map (`crates/kernel/src/`)

```text
crates/kernel/src/
├── lib.rs            # Public subsystem exports & crate re-exports
├── boot.rs           # Shared bootstrap for GUI and headless server
├── state/            # Editor struct, options, themes, chrome, buffers, views,
│                     # search, completion, hover, overlays, notifications,
│                     # persistence, secrets, offers, previews
├── command/          # CommandRegistry, typed argument specs, built-in commands
├── input/            # Unified keyboard & mouse input handling
├── render/           # Frame pipeline, Surface population, gutter, damage,
│                     # row layout, highlights, popups
├── semantic/         # Tree-sitter scheduling, fallback scanner, analysis service
├── index/            # Unified symbol index & query engine
├── project/          # Project tree, file watcher, ripgrep search, file ops
├── storage/          # Disk I/O, external reload, crash recovery snapshots
├── runtime/          # BackgroundHandle, tokio pool, BackgroundEvent handlers
├── server/           # Headless TCP server (`magma --server`)
├── plugin_host.rs    # Plugin discovery, capability enforcement, IPC
├── script_runtime.rs # ScriptRuntime trait implemented by crates/scripting
├── debug/            # DAP client, launch configs, inline values
├── terminal/         # PTY session management (backed by crates/pty + crates/vt)
├── task/             # Build/test/run tasks & diagnostic output parsing
├── vc/               # VCS integration (Git, Hg, SVN, JJ via crates/vcs)
├── db/               # Database explorer state, catalog loading, query tabs
├── containers/       # Docker, Compose, and Kubernetes integration
├── agent/            # Built-in coding agent loop, tools, MCP host, checkpoints
├── templates/        # Project template generation & variable substitution
├── toolchains.rs     # Language toolchain registry
└── workspace/        # Workspace runtime & persistence
```

## Shared Bootstrap (`boot.rs`)

Both the native Slint frontend (`crates/slint-shell`) and the headless server (`magma --server`) initialize the editor through `kernel::boot::bootstrap`:

1. Create `Editor` backed by `DiskFileSystem` and register built-in commands.
2. Restore persisted command history, marks, recent projects, and `settings.json`.
3. Start the `tokio` background runtime, wire `BackgroundHandle`, and arm crash recovery (`storage/crash_recovery.rs`).
4. Initialize the `ScriptRuntime` (`crates/scripting`), loading bundled `builtins/*.janet`, enabled plugins, and `~/.config/magma/init.janet`.
5. Apply user keybind overrides and emit `editor-ready`.

## Core Invariants

- **Single source of truth:** `Editor` holds all mutable editor state on the UI thread.
- **Typed IDs:** Buffers, windows, marks, subscriptions, and tasks use strongly typed IDs (`crates/id`) rather than raw indices.
- **No userland policy in Rust:** Language rules, default keybindings, themes, and workflow verbs live in Janet (`builtins/`, `plugins/`), calling into the kernel through `crates/scripting`.
- **Background isolation:** Background tasks never touch `Editor` directly; they communicate exclusively by sending `BackgroundEvent`s over an unbounded channel drained on the UI thread.
