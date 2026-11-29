# Kotlin plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "kotlin" "treesitter")
(semantic/register-provider "kotlin" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (try (dofile (string dir "/../java/task_parser.janet")) ([_] nil)))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "kotlin-mode"
  {:parent "prog"
   :layers [:kotlin-mode]
   :setup (fn []
            (def width (option/get "kotlin-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "kotlin" {:command "ktlint" :args @["--stdin"]})

# ── Test detection (@Test) & run-gutter ──────────────────────────────────────

(defn- kotlin-extract-fun-name [trimmed]
  (var s trimmed)
  (each pref ["internal " "public " "private " "suspend " "override "]
    (when (string/has-prefix? pref s)
      (set s (string/slice s (length pref)))))
  (when (string/has-prefix? "fun " s)
    (def rest (string/slice s 4))
    (when-let [paren (string/find "(" rest)]
      (def name (string/trim (string/slice rest 0 paren)))
      (when (> (length name) 0) name))))

(defn- kotlin-test-on-line [trimmed lines idx]
  (when-let [name (kotlin-extract-fun-name trimmed)]
    (var found false)
    (var j (- idx 1))
    (while (and (>= j 0) (>= j (- idx 4)))
      (def prev (string/trim (get lines j "")))
      (cond
        (empty? prev) (break)
        (or (= prev "@Test") (string/has-prefix? "@Test(" prev))
        (do (set found true) (break))
        (string/has-prefix? "@" prev) (-- j)
        (break)))
    (when found name)))

(defn- kotlin-run-single-test [name]
  (task/run (string "gradle test " name) "gradle" @["test" "--tests" (string "*." name)]))

(run-gutter/register-handler "kotlin" kotlin-test-on-line
  (fn [_buf _line name] (kotlin-run-single-test name)))

# ── Kotlin IDE commands ──────────────────────────────────────────────────────

(command/define "kotlin-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (kotlin-test-on-line (string/trim (get lines i "")) lines i)]
          (set target name)
          (break))
        (-- i))
      (if target
        (kotlin-run-single-test target)
        (editor/echo "No @Test function found at or above cursor" "error")))))

(command/define "kotlin-doctor"
  (fn [&]
    (def tools ["kotlinc" "kotlin" "gradle" "mvn" "kotlin-language-server" "ktlint"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Kotlin doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :kotlin-mode)
(keymap/set "g i" "lsp-implementation" :kotlin-mode)
(keymap/set "space c t" "kotlin-run-test-at-cursor" :kotlin-mode)
