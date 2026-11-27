# Clojure plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "clojure" "treesitter")
(semantic/register-provider "clojure" "lsp")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "clojure-mode"
  {:parent "prog"
   :layers [:clojure-mode]
   :setup (fn []
            (def width (option/get "clojure-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "clojure" {:command "cljstyle" :args @["pipe"]})

# ── Test detection (`(deftest name ...)`) & run-gutter ───────────────────────

(defn- clojure-extract-test [trimmed]
  (when (string/has-prefix? "(deftest " trimmed)
    (def rest (string/trim (string/slice trimmed 9)))
    (def parts (string/split " " rest))
    (def name (string/trim (get parts 0 "") "()[]"))
    (when (> (length name) 0) name)))

(defn- clojure-run-single-test [name]
  (task/run (string "clojure test " name) "clojure" @["-M:test" "-v" name]))

(run-gutter/register-handler "clojure"
  (fn [trimmed _lines _idx] (clojure-extract-test trimmed))
  (fn [_buf _line name] (clojure-run-single-test name)))

# ── Clojure IDE commands ─────────────────────────────────────────────────────

(command/define "clojure-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (clojure-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (clojure-run-single-test target)
        (editor/echo "No (deftest ...) found at or above cursor" "error")))))

(command/define "clojure-lint"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "clj-kondo " path) "clj-kondo" @["--lint" path])
        (task/run "clj-kondo" "clj-kondo" @["--lint" "src" "test"])))))

(command/define "clojure-doctor"
  (fn [&]
    (def tools ["clojure" "lein" "bb" "clojure-lsp" "clj-kondo" "cljstyle"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Clojure doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :clojure-mode)
(keymap/set "space c t" "clojure-run-test-at-cursor" :clojure-mode)
(keymap/set "space c l" "clojure-lint" :clojure-mode)
