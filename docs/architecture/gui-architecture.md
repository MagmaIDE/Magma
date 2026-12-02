# GUI Architecture — Slint Shell vs Editor Pane

The native GUI frontend lives in `crates/slint-shell` (crate `ui`, integrated into the `magma` binary). It pairs declarative **Slint** chrome with a kernel-driven character-cell **editor pane** (`Surface`).

## The Pane / Chrome Split

The split is deliberate:

- **The editor pane** — buffer text, gutter, line numbers, cursors, selections, folds, syntax highlights, inline hints, and diagnostics — renders through the kernel's character-cell `Surface` (`render_frame_with(&Editor, &mut Surface, CursorPaint)`), painted via `wgpu` (`pane/wgpu_renderer.rs`, `pane/surface.wgsl`) with a CPU fallback (`pane/blit.rs`).
- **Everything else** — welcome window, native menu bar, toolbar, tabs, breadcrumbs, project tree, VCS commit panel, bottom docks (Terminal, Find, Output, Problems, Debug, Database, Containers), Agent dock, Settings modal, pickers, and New Project wizard — is declarative Slint UI (`crates/slint-shell/ui/`). It never touches the `Surface`.

Both the GUI and the headless server (`magma --server`) boot through `kernel::boot::bootstrap`, so editor initialization, plugins, and Janet userland behave identically.

## Data Flow: Actions → Kernel → Projection → Sync

`crates/slint-shell` follows a unidirectional loop owned on the UI thread:

1. **Input & Actions (`actions/`, `input.rs`):** Slint callbacks and keyboard/mouse events translate into kernel commands (`editor.commands`), keymap lookups, or state mutations.
2. **Background Events (`lib.rs`):** A periodic tick drains `BackgroundEvent`s from the kernel's background pool (LSP responses, file watcher updates, PTY output, agent streams, DB results) and applies them to `Editor`.
3. **Projection (`projection/`):** Pure projection modules convert `Editor` state into lightweight Slint view models (project tree rows, settings rows, outline items, DB grids, debug frames, agent messages, menus, recents).
4. **Sync (`sync/`):** Sync modules push changed properties and models into the live Slint window (`AppWindow`), and repaint the editor pane `Surface` when damaged.

## Module Map (`crates/slint-shell/src/`)

| Module | Responsibility |
|--------|----------------|
| `lib.rs` | Backend selection (`wgpu_30` with fallback), window startup, main event loop |
| `app_state.rs` | Shell-local UI state (`AppState`), system dark-mode detection, focus/keyboard routing |
| `lifecycle.rs` | Welcome window ↔ main editor window transitions, quit guard, project switching |
| `input.rs` | Slint key/mouse events → Magma key strings and editor pointer actions |
| `pane/` | Central editor pane: `Surface` render, `wgpu` pipeline (`surface.wgsl`), CPU blit, markers |
| `actions/` | Command & UI action handlers (editor, navigation, picker, find bar, tree, dock, debug, db, agent, containers, settings, split drag-and-drop) |
| `projection/` | Pure `Editor` → Slint model builders (tree, settings, menus, outline, debug, db, agent, task output, recents) |
| `sync/` | Incremental state synchronization into Slint properties (render, geometry, scrollbar, overlays, hover, tool windows, terminal, preview, agent, db, containers) |
| `new_project/` | New Project wizard lifecycle, template validation, and projection |
| `offers.rs` | Install/download offer prompts for pinned language servers and toolchains |
| `theme.rs`, `palettes.rs` | Slint `Theme` global synchronization from the active Janet theme plugin |
| `icons.rs`, `dock_icon.rs` | Theme-aware SVG icon resolution and OS dock/window icon |

## Quit Safety

Closing the main window or invoking `quit` (`ctrl-q`) checks for modified writable buffers. If any exist, the shell presents the Unsaved Changes dialog (save all / discard / cancel) instead of dropping edits; read-only special buffers (terminal, grep, messages) never block quit. `force-quit` bypasses the guard.
