# Magma Architecture Overview

Magma is a programmable native IDE designed as a live runtime environment. It follows a strict kernel / userland separation: **Rust is the kernel**, **Janet is the userland**, and **Slint is the native GUI shell**.

## Core Philosophy

- **Rust Kernel (`crates/kernel`, `crates/text`, `crates/semantic`, …):** Owns canonical state (`Editor`), rope-backed documents, transactions, event dispatch, command registry, keymap resolution, background pools, and rendering surfaces. Never hardcodes language-specific or user-facing workflows.
- **Janet Userland (`builtins/`, `plugins/`, `~/.config/magma/init.janet`):** Owns user-facing behavior — keybindings, major modes, language definitions, themes, formatters, toolchains, project templates, and configuration. Modifiable live at runtime.
- **Slint Shell (`crates/slint-shell`):** Declarative native chrome (welcome screen, project tree, tabs, docks, menus, dialogs, Settings, Agent panel) paired with a high-speed `Surface` editor pane rendered via `wgpu` (with CPU fallback).

## System Layers

```text
┌──────────────────────────────────────────────────────────────────────┐
│                   NATIVE SHELL (crates/slint-shell)                  │
│  Slint UI Chrome (Tree, Tabs, Docks, Dialogs, Menus, Agent, DB)      │
│  Editor Pane: wgpu / CPU Surface renderer                            │
├──────────────────────────────────────────────────────────────────────┤
│                     RUST KERNEL (crates/kernel)                      │
│  Editor State │ Text/Rope │ EventBus │ Commands │ Keymaps │ Surface  │
│  LSP/Semantic │ DAP Debug │ VCS │ PTY │ DB │ Containers │ Agent      │
│  Background Pool & Scheduler (tokio; UI thread owns Editor by value) │
├──────────────────────────────────────────────────────────────────────┤
│                   JANET FFI BRIDGE (crates/scripting)                │
│  Embedded Janet VM (evil-janet) · Capability-gated C-API bindings    │
├──────────────────────────────────────────────────────────────────────┤
│                  JANET USERLAND (builtins/, plugins/)                │
│  Built-in modes, keymaps, pickers, themes, 50+ language plugins,     │
│  user ~/.config/magma/init.janet                                     │
└──────────────────────────────────────────────────────────────────────┘
```

## Ownership & Threading Invariant

- `Editor` is owned **by value on the UI thread** (no `Arc<Mutex<Editor>>`).
- All background work (file I/O, LSP, DAP, tree-sitter parsing, ripgrep search, PTY, DB queries, agent HTTP/tool calls) runs on the background runtime (`tokio` / `crates/bgpool`) and sends typed `BackgroundEvent` messages back to the UI loop.
- Every document edit flows through a canonical transaction path so anchors, folds, diagnostics, undo history, and semantic state stay consistent.

## Further Reading

- [Workspace Crates](workspace-crates.md) — crate boundaries and dependency graph
- [Rust Core (Kernel)](rust-core.md) — `Editor` state and kernel subsystem layout
- [GUI Architecture](gui-architecture.md) — Slint shell, projection/sync/actions, and editor pane
- [Janet Runtime](janet-runtime.md) — embedded VM, FFI bridge, and builtin loading
- [Concurrency](concurrency.md) — background pool and UI-thread event loop
