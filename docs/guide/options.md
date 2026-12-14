# Options Reference

Options live in the string map on the editor; set them from Janet with `(option/set "name" "value")` or from the Settings dialog (`ctrl-alt-s` or `ctrl-comma`). The registry in `crates/kernel/src/state/options.rs` is the source of truth for types, defaults, and descriptions — the Settings dialog renders it directly. Options not listed here are treated as custom strings.

Any option can be set globally (`option/set`), buffer-locally (`option/set-local`), or per project (`project/option-set`).

## Appearance

| Option | Type | Default | Description |
|--------|------|---------|-------------|
| `gui-theme` | enum (plugin themes) | `magma-dark` | Color theme provided by the bundled theme plugins (`plugins/<family>/`). The Settings picker lists every registered variant; the built-in `magma-dark` / `magma-light` pair is always available and unknown names fall back to `magma-dark`. |
| `breadcrumb-enabled` | bool | `true` | Show the path breadcrumb under the tab bar |
| `minimap-enabled` | bool | `false` | Show the code minimap instead of the scrollbar |

## Editing

| Option | Type | Default | Description |
|--------|------|---------|-------------|
| `number` | bool | `true` | Show line numbers in the gutter |
| `scrolloff` | int | `3` | Lines of context kept around the cursor while scrolling |
| `mouse-support` | bool | `true` | Click, drag, and wheel support in the editor pane |

## Behavior

| Option | Type | Default | Description |
|--------|------|---------|-------------|
| `auto-save` | bool | `false` | Write modified buffers to disk every 30 seconds (**opt-in** — Magma never rewrites files uninvited) |
| `agent.sound` | bool | `true` | Play a sound when the agent finishes or asks for approval |
| `agent.provider` | string | `""` | Connected AI provider used for new agent sessions (managed in the Agent panel) |
| `plugins-enabled` | bool | `true` | Load plugins from disk at startup (bundled and user directories) |
| `plugins-root` | string | `""` | Directory plugins are installed to and loaded from (empty uses `~/.config/magma/plugins`) |
| `plugins-registry-url` | string | `https://raw.githubusercontent.com/MagmaIDE/plugin-registry/main/registry.json` | JSON plugin catalog URL used by the Plugins marketplace |
| `plugins-disabled` | string | `""` | Comma-separated plugin names that stay disabled until the next startup (managed via Settings) |
| `servers-offer-install` | bool | `true` | Ask before downloading a project's pinned language server or toolchain (`false`: never prompt, never download) |

## Quit Safety (Not an Option)

Quitting (`ctrl-q` or closing the window) refuses while modified writable buffers exist; the Unsaved Changes dialog offers save-all or discard, and `force-quit` overrides. Read-only buffers (shell, grep output) never block. See [GUI Architecture](../architecture/gui-architecture.md).
