# Janet plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "janet" "treesitter")
(semantic/register-provider "janet" "lsp")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "janet-mode"
  {:parent "prog"
   :layers [:janet-mode]
   :setup (fn []
            (def width (option/get "janet-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "janet" {:command "janet-format" :args @[]})

# ── Janet IDE commands ───────────────────────────────────────────────────────

(command/define "janet-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "janet " path) "janet" @[path])
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "janet-doctor"
  (fn [&]
    (def tools ["janet" "jpm" "janet-lsp" "janet-format"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Janet doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "space c r" "janet-run-current-file" :janet-mode)
