# Python plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "python" "treesitter")
(semantic/register-provider "python" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "python-mode"
  {:parent "prog"
   :layers [:python-mode]
   :setup (fn []
            (def width (option/get "python-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "python" {:command "black" :args @["-q" "-"]})

# ── Test detection (pytest / unittest) & run-gutter ──────────────────────────

(defn- python-extract-test [trimmed]
  (var s trimmed)
  (when (string/has-prefix? "async " s)
    (set s (string/slice s 6)))
  (when (string/has-prefix? "def test_" s)
    (when-let [paren (string/find "(" s)]
      (def name (string/trim (string/slice s 4 paren)))
      (when (> (length name) 0) name))))

(defn- python-run-single-test [path name]
  (def py (or (option/get "python-interpreter") "python3"))
  (if path
    (task/run (string "pytest " name) py @["-m" "pytest" "-v" (string path "::" name)])
    (task/run (string "pytest " name) py @["-m" "pytest" "-v" "-k" name])))

(run-gutter/register-handler "python"
  (fn [trimmed _lines _idx] (python-extract-test trimmed))
  (fn [buf _line name]
    (python-run-single-test (try (buffer/path buf) ([_] nil)) name)))

# ── Python IDE commands ──────────────────────────────────────────────────────

(defn- python-counterpart-path [path]
  (when (string/has-suffix? ".py" path)
    (def sep (or (last (string/find-all "/" path)) -1))
    (def dir (if (>= sep 0) (string/slice path 0 (+ sep 1)) ""))
    (def base (string/slice path (+ sep 1)))
    (if (string/has-prefix? "test_" base)
      (string dir (string/slice base 5))
      (string dir "test_" base))))

(command/define "python-toggle-test-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (when-let [path (buffer/path buf)]
        (if-let [target (python-counterpart-path path)]
          (command/run "open-file" :path target)
          (editor/echo "Current buffer is not a .py file" "error"))))))

(command/define "python-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (python-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (python-run-single-test (buffer/path buf) target)
        (editor/echo "No test_* function found at or above cursor" "error")))))

(command/define "python-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (let [py (or (option/get "python-interpreter") "python3")]
          (task/run (string "python " path) py @[path]))
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "python-doctor"
  (fn [&]
    (def tools ["python3" "pytest" "pylsp" "pyright-langserver" "ruff" "black" "mypy" "uv" "debugpy"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Python doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :python-mode)
(keymap/set "g i" "lsp-implementation" :python-mode)
(keymap/set "space c a" "python-toggle-test-file" :python-mode)
(keymap/set "space c t" "python-run-test-at-cursor" :python-mode)
(keymap/set "space c r" "python-run-current-file" :python-mode)
