# Rust plugin entry — evaluated once at enable time with the plugin's
# capability context active.

(let [ed (option/get "rust-formatter-edition")]
  (language/setup-plugin
    {:id "rust"
     :formatter {:command "rustfmt"
                 :args (if (and ed (> (length ed) 0)) @["--edition" ed] @[])}
     :task-parser {:id "rust-cargo" :matcher "cargo"}
     :doctor {:label "Rust"
              :tools ["cargo" "rustc" "rust-analyzer" "rustfmt" "cargo-clippy" "codelldb"]}
     :test-at-cursor {:err "No #[test] function found at or above cursor"}}))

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

(defn- rust-run-single-test [buf name]
  (def args @["test"])
  (when-let [path (and buf (try (buffer/path buf) ([_] nil)))
             root (project/root)]
    (when-let [target (build/cargo-target-for-file root path)
               pkg (get target :package)]
      (when (> (length pkg) 0)
        (array/push args "-p" pkg))))
  (array/push args name "--" "--nocapture")
  (task/run (string "cargo test " name) "cargo" args))

(run-gutter/register-handler "rust" rust-test-on-line
  (fn [buf _line name] (rust-run-single-test buf name)))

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

(keymap/set "space c e" "rust-expand-macro" :rust-mode)
(keymap/set "space c r" "rust-reload-workspace" :rust-mode)

# ── Frameworks ───────────────────────────────────────────────────────────────

(framework/register {:id "tauri" :name "Tauri" :kind "ui" :files ["src-tauri/tauri.conf.json"] :dep-file "Cargo.toml" :dep-keys ["tauri"]})
(framework/register {:id "slint" :name "Slint" :kind "ui" :files [] :dep-file "Cargo.toml" :dep-keys ["slint"]})
(framework/register {:id "dioxus" :name "Dioxus" :kind "ui" :files ["Dioxus.toml"] :dep-file "Cargo.toml" :dep-keys ["dioxus"]})
