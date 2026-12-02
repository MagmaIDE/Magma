# Dart plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "dart" "treesitter")
(semantic/register-provider "dart" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# ── Fallback highlighting ────────────────────────────────────────────────────

(syntax/define-rules "dart"
  ["class" "extends" "implements" "with" "mixin" "abstract" "interface"
   "enum" "extension" "typedef" "library" "import" "export" "part" "of"
   "void" "int" "double" "num" "bool" "String" "var" "final" "const"
   "late" "static" "get" "set" "operator" "async" "await" "yield"
   "try" "catch" "finally" "throw" "rethrow" "if" "else" "for" "while"
   "do" "switch" "case" "default" "break" "continue" "return" "new"
   "this" "super" "is" "as" "in" "show" "hide" "external" "factory"
   "null" "true" "false"]
  "//")

(syntax/map-extension "dart" "dart")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "dart-mode"
  {:parent "prog"
   :layers [:dart-mode]
   :setup (fn []
            (def width (option/get "dart-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "dart" {:command "dart" :args @["format"]})

# ── Test detection (`test('...')` / `testWidgets('...')`) & run-gutter ───────

(defn- dart-extract-test [trimmed]
  (when (or (string/has-prefix? "test(" trimmed)
            (string/has-prefix? "testWidgets(" trimmed))
    (var res nil)
    (each q ["'" "\""]
      (when-let [i1 (string/find q trimmed)
                 i2 (string/find q trimmed (+ i1 1))]
        (def name (string/slice trimmed (+ i1 1) i2))
        (when (> (length name) 0) (set res name) (break))))
    res))

(defn- dart-run-single-test [path name]
  (if path
    (task/run (string "dart test " name) "dart" @["test" path "-N" name])
    (task/run (string "dart test " name) "dart" @["test" "-N" name])))

(run-gutter/register-handler "dart"
  (fn [trimmed _lines _idx] (dart-extract-test trimmed))
  (fn [buf _line name]
    (dart-run-single-test (try (buffer/path buf) ([_] nil)) name)))

# ── Dart IDE commands ────────────────────────────────────────────────────────

(command/define "dart-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (dart-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (dart-run-single-test (buffer/path buf) target)
        (editor/echo "No Dart test(...) found at or above cursor" "error")))))

(command/define "dart-pub-get"
  (fn [&]
    (task/run "dart pub get" "dart" @["pub" "get"])))

(command/define "dart-doctor"
  (fn [&]
    (def tools ["dart" "flutter"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Dart doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :dart-mode)
(keymap/set "g i" "lsp-implementation" :dart-mode)
(keymap/set "space c t" "dart-run-test-at-cursor" :dart-mode)
(keymap/set "space c d" "dart-pub-get" :dart-mode)

# ── Frameworks ───────────────────────────────────────────────────────────────

(framework/register {:id "flutter" :name "Flutter" :kind "mobile" :files [] :dep-file "pubspec.yaml" :dep-keys ["flutter"]})
