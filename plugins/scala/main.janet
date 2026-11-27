# Scala plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "scala" "treesitter")
(semantic/register-provider "scala" "lsp")

# ── Fallback highlighting ────────────────────────────────────────────────────

(syntax/define-rules "scala"
  ["def" "val" "var" "lazy" "object" "class" "trait" "case" "extends"
   "with" "for" "yield" "if" "then" "else" "while" "do" "match"
   "return" "new" "import" "export" "package" "sealed" "implicit"
   "override" "abstract" "final" "private" "protected" "type" "this"
   "super" "null" "true" "false" "require" "given" "using" "enum"
   "end" "throw" "try" "catch" "finally"]
  "//")

(syntax/map-extension "scala" "scala")
(syntax/map-extension "sc" "scala")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "scala-mode"
  {:parent "prog"
   :layers [:scala-mode]
   :setup (fn []
            (def width (option/get "scala-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "scala" {:command "scalafmt" :args @["--stdin"]})

# ── Test detection (MUnit / ScalaTest `test("...")`) & run-gutter ────────────

(defn- scala-extract-test [trimmed]
  (when (string/has-prefix? "test(\"" trimmed)
    (when-let [q2 (string/find "\"" trimmed 6)]
      (def name (string/slice trimmed 6 q2))
      (when (> (length name) 0) name))))

(defn- scala-run-single-test [name]
  (task/run (string "sbt test " name) "sbt"
            @[(string "testOnly * -- -z \"" name "\"")]))

(run-gutter/register-handler "scala"
  (fn [trimmed _lines _idx] (scala-extract-test trimmed))
  (fn [_buf _line name] (scala-run-single-test name)))

# ── Scala IDE commands ───────────────────────────────────────────────────────

(command/define "scala-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (scala-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (scala-run-single-test target)
        (editor/echo "No test(\"...\") found at or above cursor" "error")))))

(command/define "scala-doctor"
  (fn [&]
    (def tools ["scala" "scalac" "sbt" "scala-cli" "metals" "scalafmt"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Scala doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :scala-mode)
(keymap/set "g i" "lsp-implementation" :scala-mode)
(keymap/set "space c t" "scala-run-test-at-cursor" :scala-mode)
