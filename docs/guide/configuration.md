# Configuration Guide

All Magma configuration is Janet code. The primary entry point is `~/.config/magma/init.janet` (override the directory with `MAGMA_CONFIG_DIR`). Settings changed in the Settings dialog (`ctrl-alt-s`) are persisted in `settings.json` and loaded before `init.janet`, so your script can override defaults while interactive UI changes remain preserved.

## Directory Layout

| Path | Purpose |
|------|---------|
| `~/.config/magma/init.janet` | User configuration script (Janet) |
| `~/.config/magma/settings.json` | Persisted UI settings |
| `~/.config/magma/secrets.json` | Owner-only secrets (agent API keys, OAuth tokens, DB passwords) |
| `~/.config/magma/plugins/` | User plugins (each in its own directory with `manifest.janet`) |
| Platform data dir + `magma/` | Runtime state: command history, marks, recent projects, logs (`MAGMA_DIR` overrides) |

See [Building Magma — Environment](building.md#environment) for all environment variable overrides.

## Options

Options are stored as strings and set globally, buffer-locally, or per project:

```janet
# Global options
(option/set "gui-theme" "magma-dark")
(option/set "scrolloff" "5")
(option/set "number" "true")
(option/set "auto-save" "true")        # opt-in; default is false

# Buffer-local option
(option/set-local "tab-width" "2")

# Project-scoped option
(project/option-set "rust-format-on-save" "true")
```

See [Options Reference](options.md) for the full catalog of typed options.

## Keybindings

Bindings live in named layers (`:global`, `:editor`, major-mode layers like `:rust-mode`, or buffer-local):

```janet
# Global / editor layer bindings
(keymap/set "ctrl-s" "save-buffer" :editor)
(keymap/set "ctrl-e" "buffer-next" :editor)

# Multi-key sequences
(keymap/set "ctrl-x ctrl-s" "save-buffer" :editor)

# Remove a binding
(keymap/unset "ctrl-e" :editor)
```

For an example of building a full modal editing layer on top of Magma's keymap and mode primitives, see [`examples/vim.janet`](../examples/vim.janet).

## Events & Hooks

Subscribe to any core event with `event/on` (event names are strings; payload keys are strings). See the [Event Contract Reference](../api/events.md) for every emitted event and its payload keys.

```janet
(event/on "buffer-after-save"
  (fn [data]
    (editor/echo (string "Saved " (get data "path" "")))))

(event/on "buffer-created"
  (fn [data]
    (editor/log-message (string "Opened buffer " (get data "name" "")))))
```

> **Note:** From inside an event handler, invoke Rust built-in commands rather than Janet-defined commands (Janet does not support nested `janet_continue` fibers from C callbacks).

## Custom Commands

Register commands with `command/define`; they become callable from keybindings and the editor command system:

```janet
(command/define "hello"
  (fn [& args]
    (editor/echo "Hello from Magma!"))
  {:doc "Display a greeting in the status bar"})
```

## Faces & Themes

Magma ships bundled theme plugins under `plugins/<family>/` (select one via `gui-theme` or the Settings dialog). You can override individual syntax or UI faces in `init.janet` with `face/define`:

```janet
(face/define "comment" {:fg "#6a737d" :italic true})
(face/define "keyword" {:fg "#c678dd" :bold true})
```

To package a full reusable color theme, create a `:core` theme plugin calling `theme/define` — see [Plugin Development](plugin-development.md) and [Plugin Manifest & Templates](../api/plugins-templates.md).

## Complete Starter Example

```janet
# ~/.config/magma/init.janet

# Options
(option/set "gui-theme" "magma-dark")
(option/set "scrolloff" "5")
(option/set "breadcrumb-enabled" "true")

# Keybindings
(keymap/set "ctrl-e" "buffer-next" :editor)
(keymap/set "ctrl-w" "close-buffer" :editor)

# Event hook
(event/on "buffer-after-save"
  (fn [data]
    (editor/echo (string "Saved: " (get data "path" "")))))

# Custom command
(command/define "echo-buffer-name"
  (fn [&]
    (when-let [buf (buffer/current)]
      (editor/echo (buffer/name buf))))
  {:doc "Show the current buffer name"})
```

## Tips

1. Use `def-` for private helpers in `init.janet` to keep the global namespace clean.
2. Keep `init.janet` concise and move larger customizations into a plugin under `~/.config/magma/plugins/`.
3. Use `(editor/echo ...)` for quick feedback in the status bar and `(editor/log-message ...)` to write to the `*Messages*` log.
4. Browse the complete [Janet API Reference](../api/janet-api.md) for all available functions.
