# Go plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "go" "treesitter")
(semantic/register-provider "go" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "go-mode"
  {:parent "prog"
   :layers [:go-mode]
   :setup (fn []
            (def width (option/get "go-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────
# Override binary via `(option/set "go-formatter-command" "goimports")` in
# init.janet to organize imports on format.

(formatter/register "go" {:command "gofmt" :args @[]})

# ── Test & benchmark detection + run-gutter ──────────────────────────────────

(defn- go-extract-test-or-bench [trimmed]
  (cond
    (string/has-prefix? "func Test" trimmed)
    (when-let [paren (string/find "(" trimmed)]
      {:kind :test :name (string/trim (string/slice trimmed 5 paren))})
    (string/has-prefix? "func Benchmark" trimmed)
    (when-let [paren (string/find "(" trimmed)]
      {:kind :bench :name (string/trim (string/slice trimmed 5 paren))})
    nil))

(defn- go-run-match [m]
  (def name (get m :name))
  (if (= (get m :kind) :bench)
    (task/run (string "go bench " name) "go"
              @["test" "-v" "-run" "^$" "-bench" (string "^" name "$") "./..."])
    (task/run (string "go test " name) "go"
              @["test" "-v" "-run" (string "^" name "$") "./..."])))

(run-gutter/register-handler "go"
  (fn [trimmed _lines _idx] (go-extract-test-or-bench trimmed))
  (fn [_buf _line m] (go-run-match m)))

# ── Go IDE commands ──────────────────────────────────────────────────────────

(defn- go-counterpart-path [path]
  (cond
    (string/has-suffix? "_test.go" path)
    (string (string/slice path 0 (- (length path) 8)) ".go")
    (string/has-suffix? ".go" path)
    (string (string/slice path 0 (- (length path) 3)) "_test.go")
    nil))

(command/define "go-toggle-test-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (when-let [path (buffer/path buf)]
        (if-let [target (go-counterpart-path path)]
          (command/run "open-file" :path target)
          (editor/echo "Current buffer is not a .go file" "error"))))))

(command/define "go-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def text (buffer/slice buf 0 (buffer/len buf)))
      (def lines (string/split "\n" text))
      (def cur-line (buffer/line-of buf (or (buffer/cursor buf) 0)))
      (var target nil)
      (var i (min cur-line (max 0 (- (length lines) 1))))
      (while (>= i 0)
        (when-let [m (go-extract-test-or-bench (string/trim (get lines i "")))]
          (set target m)
          (break))
        (-- i))
      (if target
        (go-run-match target)
        (editor/echo "No Test/Benchmark function found at or above cursor" "error")))))

(command/define "go-mod-tidy"
  (fn [&]
    (task/run "go mod tidy" "go" @["mod" "tidy"])))

(command/define "go-doctor"
  (fn [&]
    (def tools ["go" "gopls" "dlv" "goimports" "gofmt" "golangci-lint"])
    (def parts @[])
    (each t tools
      (def found (toolchain/find-extended t))
      (array/push parts (string t ":" (if found "ok" "missing"))))
    (editor/echo (string "Go doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :go-mode)
(keymap/set "g i" "lsp-implementation" :go-mode)
(keymap/set "space c a" "go-toggle-test-file" :go-mode)
(keymap/set "space c t" "go-run-test-at-cursor" :go-mode)
(keymap/set "space c m" "go-mod-tidy" :go-mode)
