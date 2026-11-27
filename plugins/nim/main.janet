# Nim plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "nim" "treesitter")
(semantic/register-provider "nim" "lsp")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "nim-mode"
  {:parent "prog"
   :layers [:nim-mode]
   :setup (fn []
            (def width (option/get "nim-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "nim" {:command "nimpretty" :args @["--out:/dev/stdout"]})

# ── Test detection (unittest `test "...":`) & run-gutter ─────────────────────

(defn- nim-extract-test [trimmed]
  (when (string/has-prefix? "test \"" trimmed)
    (when-let [q2 (string/find "\"" trimmed 6)]
      (def name (string/slice trimmed 6 q2))
      (when (> (length name) 0) name))))

(defn- nim-run-single-test [path name]
  (if path
    (task/run (string "nim test " name) "nim" @["c" "-r" path])
    (task/run (string "nimble test " name) "nimble" @["test"])))

(run-gutter/register-handler "nim"
  (fn [trimmed _lines _idx] (nim-extract-test trimmed))
  (fn [buf _line name]
    (nim-run-single-test (try (buffer/path buf) ([_] nil)) name)))

# ── Nim IDE commands ─────────────────────────────────────────────────────────

(command/define "nim-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (nim-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (nim-run-single-test (buffer/path buf) target)
        (editor/echo "No Nim test \"...\": block found at or above cursor" "error")))))

(command/define "nim-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "nim c -r " path) "nim" @["c" "-r" path])
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "nim-doctor"
  (fn [&]
    (def tools ["nim" "nimble" "nimlangserver" "nimpretty" "codelldb"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Nim doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :nim-mode)
(keymap/set "space c t" "nim-run-test-at-cursor" :nim-mode)
(keymap/set "space c r" "nim-run-current-file" :nim-mode)
