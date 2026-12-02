# Sql plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "sql" "treesitter")
(semantic/register-provider "sql" "lsp")

# ── Major mode ───────────────────────────────────────────────────────────────
# Auto-activated for .sql buffers by the core extension map on
# buffer-created.

(major-mode/define "sql-mode"
  {:parent "prog"
   :layers [:sql-mode]
   :setup (fn []
            (def width (option/get "sql-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── SQL console commands ─────────────────────────────────────────────────────
# The console buffers are Rust-created (`*sql: <source>*`); Cmd+Enter runs the
# statement under the cursor inside a SQL console and falls back to code actions
# everywhere else.

(command/define "sql-run"
  (fn [&]
    (def b (buffer/current))
    (if (and b (string/has-prefix? "*sql" (buffer/name b)))
      (editor/run-command "db-execute-current")
      (editor/run-command "lsp-code-actions"))))

(command/define "sql-run-script"
  (fn [&]
    (def b (buffer/current))
    (when (and b (string/has-prefix? "*sql" (buffer/name b)))
      (editor/run-command "db-execute-buffer"))))

(command/define "sql-run-selection"
  (fn [&]
    (def b (buffer/current))
    (when (and b (string/has-prefix? "*sql" (buffer/name b)))
      (editor/run-command "db-execute-selection"))))

(keymap/set "meta-return"       "sql-run"        :editor)
(keymap/set "ctrl-return"       "sql-run"        :editor)
(keymap/set "meta-shift-return" "sql-run-script" :editor)
(keymap/set "ctrl-shift-return" "sql-run-script" :editor)
