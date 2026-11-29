# Zig plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "zig" "treesitter")
(semantic/register-provider "zig" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "zig-mode"
  {:parent "prog"
   :layers [:zig-mode]
   :setup (fn []
            (def width (option/get "zig-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "zig" {:command "zig" :args @["fmt" "--stdin"]})

# ── Test detection (`test "name"`) & run-gutter ──────────────────────────────

(defn- zig-extract-test [trimmed]
  (when (string/has-prefix? "test \"" trimmed)
    (when-let [q2 (string/find "\"" trimmed 6)]
      (def name (string/slice trimmed 6 q2))
      (when (> (length name) 0) name))))

(defn- zig-run-single-test [path name]
  (if path
    (task/run (string "zig test " name) "zig"
              @["test" path "--test-filter" name])
    (task/run (string "zig build test " name) "zig"
              @["build" "test" "--" "--test-filter" name])))

(run-gutter/register-handler "zig"
  (fn [trimmed _lines _idx] (zig-extract-test trimmed))
  (fn [buf _line name]
    (zig-run-single-test (try (buffer/path buf) ([_] nil)) name)))

# ── Zig IDE commands ─────────────────────────────────────────────────────────

(command/define "zig-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (zig-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (zig-run-single-test (buffer/path buf) target)
        (editor/echo "No test \"...\" block found at or above cursor" "error")))))

(command/define "zig-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "zig run " path) "zig" @["run" path])
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "zig-doctor"
  (fn [&]
    (def tools ["zig" "zls" "codelldb"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Zig doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :zig-mode)
(keymap/set "g i" "lsp-implementation" :zig-mode)
(keymap/set "space c t" "zig-run-test-at-cursor" :zig-mode)
(keymap/set "space c r" "zig-run-current-file" :zig-mode)
