# Rust plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "rust" "treesitter")
(semantic/register-provider "rust" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "rust-mode"
  {:parent "prog"
   :layers [:rust-mode]
   :setup (fn []
            (def width (option/get "rust-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(let [ed (option/get "rust-formatter-edition")]
  (formatter/register "rust"
    {:command "rustfmt"
     :args (if (and ed (> (length ed) 0)) @["--edition" ed] @[])}))

# ── Test detection & run-gutter ──────────────────────────────────────────────

(defn- rust-test-attr? [line]
  (or (= line "#[test]")
      (string/has-prefix? "#[test]" line)
      (not (nil? (string/find "::test" line)))
      (not (nil? (string/find "test(" line)))))

(defn- rust-extract-fn-name [trimmed]
  (var s trimmed)
  (each pref ["pub(crate) " "pub " "async " "unsafe "]
    (when (string/has-prefix? pref s)
      (set s (string/slice s (length pref)))))
  (when (string/has-prefix? "fn " s)
    (def rest (string/slice s 3))
    (when-let [paren (string/find "(" rest)]
      (def name (string/trim (string/slice rest 0 paren)))
      (when (> (length name) 0) name))))

(defn- rust-test-on-line [trimmed lines idx]
  (when-let [name (rust-extract-fn-name trimmed)]
    (var found false)
    (var j (- idx 1))
    (while (and (>= j 0) (>= j (- idx 5)))
      (def prev (string/trim (get lines j "")))
      (cond
        (empty? prev) (break)
        (rust-test-attr? prev) (do (set found true) (break))
        (string/has-prefix? "#[" prev) (-- j)
        (break)))
    (when found name)))

(defn- rust-run-single-test [name]
  (task/run (string "cargo test " name) "cargo"
            @["test" name "--" "--nocapture"]))

(run-gutter/register-handler "rust" rust-test-on-line
  (fn [_buf _line name] (rust-run-single-test name)))

# ── rust-analyzer & IDE commands ─────────────────────────────────────────────

(defn- rust-lsp-doc-pos []
  (when-let [buf (buffer/current)]
    (when-let [path (buffer/path buf)]
      (def off (or (buffer/cursor buf) 0))
      (def pos (buffer/lsp-position buf off))
      (string "{\"textDocument\":{\"uri\":\"file://" path "\"},"
              "\"position\":{\"line\":" (get pos 0 0)
              ",\"character\":" (get pos 1 0) "}}"))))

(defn- rust-lsp-ready? []
  (if (semantic/dumb-mode?)
    (do (editor/echo "Rust analysis is still indexing (dumb mode)" "info") false)
    true))

(command/define "rust-expand-macro"
  (fn [&]
    (when (rust-lsp-ready?)
      (when-let [params (rust-lsp-doc-pos)]
        (lsp/request "rust" "rust-analyzer/expandMacro" params)))))

(command/define "rust-open-docs"
  (fn [&]
    (when (rust-lsp-ready?)
      (when-let [params (rust-lsp-doc-pos)]
        (lsp/request "rust" "rust-analyzer/openDocs" params)))))

(command/define "rust-parent-module"
  (fn [&]
    (when (rust-lsp-ready?)
      (when-let [params (rust-lsp-doc-pos)]
        (lsp/request "rust" "rust-analyzer/parentModule" params)))))

(command/define "rust-reload-workspace"
  (fn [&]
    (when (rust-lsp-ready?)
      (lsp/request "rust" "rust-analyzer/reloadWorkspace" "null")
      (editor/echo "Reloading Cargo workspace…"))))

(command/define "rust-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def text (buffer/slice buf 0 (buffer/len buf)))
      (def lines (string/split "\n" text))
      (def cur-line (buffer/line-of buf (or (buffer/cursor buf) 0)))
      (var target nil)
      (var i (min cur-line (max 0 (- (length lines) 1))))
      (while (>= i 0)
        (when-let [name (rust-test-on-line (string/trim (get lines i "")) lines i)]
          (set target name)
          (break))
        (-- i))
      (if target
        (rust-run-single-test target)
        (editor/echo "No #[test] function found at or above cursor" "error")))))

(command/define "rust-doctor"
  (fn [&]
    (def tools ["cargo" "rustc" "rust-analyzer" "rustfmt" "cargo-clippy" "codelldb"])
    (def parts @[])
    (each t tools
      (def found (toolchain/find-extended t))
      (array/push parts (string t ":" (if found "ok" "missing"))))
    (editor/echo (string "Rust doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :rust-mode)
(keymap/set "g i" "lsp-implementation" :rust-mode)
(keymap/set "space c e" "rust-expand-macro" :rust-mode)
(keymap/set "space c t" "rust-run-test-at-cursor" :rust-mode)
(keymap/set "space c r" "rust-reload-workspace" :rust-mode)
