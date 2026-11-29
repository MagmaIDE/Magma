# Elixir plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "elixir" "treesitter")
(semantic/register-provider "elixir" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "elixir-mode"
  {:parent "prog"
   :layers [:elixir-mode]
   :setup (fn []
            (def width (option/get "elixir-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "elixir" {:command "mix" :args @["format" "-"]})

# ── Test detection (ExUnit `test "..." do`) & run-gutter ─────────────────────

(defn- elixir-extract-test [trimmed]
  (when (string/has-prefix? "test \"" trimmed)
    (when-let [q2 (string/find "\"" trimmed 6)]
      (def name (string/slice trimmed 6 q2))
      (when (> (length name) 0) name))))

(defn- elixir-run-single-test [path line name]
  (if path
    (task/run (string "mix test " name) "mix" @["test" (string path ":" (+ line 1))])
    (task/run "mix test" "mix" @["test"])))

(run-gutter/register-handler "elixir"
  (fn [trimmed _lines _idx] (elixir-extract-test trimmed))
  (fn [buf line name]
    (elixir-run-single-test (try (buffer/path buf) ([_] nil)) line name)))

# ── Elixir IDE commands ──────────────────────────────────────────────────────

(defn- elixir-counterpart-path [path]
  (cond
    (string/has-suffix? "_test.exs" path)
    (string (string/slice path 0 (- (length path) 9)) ".ex")
    (string/has-suffix? ".ex" path)
    (string (string/slice path 0 (- (length path) 3)) "_test.exs")
    nil))

(command/define "elixir-toggle-test-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (when-let [path (buffer/path buf)]
        (if-let [target (elixir-counterpart-path path)]
          (command/run "open-file" :path target)
          (editor/echo "Current buffer is not an .ex/_test.exs file" "error"))))))

(command/define "elixir-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (var target-line 0)
      (while (>= i 0)
        (when-let [name (elixir-extract-test (string/trim (get lines i "")))]
          (set target name)
          (set target-line i)
          (break))
        (-- i))
      (if target
        (elixir-run-single-test (buffer/path buf) target-line target)
        (editor/echo "No ExUnit test \"...\" found at or above cursor" "error")))))

(command/define "elixir-mix-deps-get"
  (fn [&]
    (task/run "mix deps.get" "mix" @["deps.get"])))

(command/define "elixir-doctor"
  (fn [&]
    (def tools ["elixir" "mix" "iex" "elixir-ls" "erl"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Elixir doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :elixir-mode)
(keymap/set "g i" "lsp-implementation" :elixir-mode)
(keymap/set "space c a" "elixir-toggle-test-file" :elixir-mode)
(keymap/set "space c t" "elixir-run-test-at-cursor" :elixir-mode)
(keymap/set "space c d" "elixir-mix-deps-get" :elixir-mode)
