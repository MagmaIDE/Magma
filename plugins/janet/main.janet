# Janet plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "janet" "treesitter")
(semantic/register-provider "janet" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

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
        (if-let [bin (toolchain/find-extended "janet")]
          (task/run (string "janet " path) bin @[path])
          (task/run (string "magma --janet " path) (editor/exe-path) @["--janet" path]))
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "janet-doctor"
  (fn [&]
    (def parts @[(string "jlsp:" (if (editor/exe-path) "ok" "missing"))])
    (each t ["janet" "jpm" "janet-format"]
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Janet doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "space c r" "janet-run-current-file" :janet-mode)
