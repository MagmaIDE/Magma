# PHP plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "php" "treesitter")
(semantic/register-provider "php" "lsp")

# ── Fallback highlighting ────────────────────────────────────────────────────

(syntax/define-rules "php"
  ["abstract" "and" "array" "as" "break" "callable" "case" "catch"
   "class" "clone" "const" "continue" "declare" "default" "do" "echo"
   "else" "elseif" "empty" "enum" "extends" "final" "finally" "fn"
   "for" "foreach" "function" "global" "goto" "if" "implements"
   "include" "include_once" "instanceof" "interface" "isset" "list"
   "match" "namespace" "new" "or" "print" "private" "protected"
   "public" "readonly" "require" "require_once" "return" "static"
   "switch" "throw" "trait" "try" "unset" "use" "var" "while" "xor"
   "yield" "true" "false" "null" "this"]
  "//")

(syntax/map-extension "php" "php")
(syntax/map-extension "phtml" "php")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "php-mode"
  {:parent "prog"
   :layers [:php-mode]
   :setup (fn []
            (def width (option/get "php-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "php" {:command "php-cs-fixer" :args @["fix" "--using-cache=no" "-"]})

# ── Test detection (PHPUnit) & run-gutter ────────────────────────────────────

(defn- php-extract-test [trimmed]
  (when-let [idx (string/find "function test" trimmed)]
    (def rest (string/slice trimmed (+ idx 9)))
    (when-let [paren (string/find "(" rest)]
      (def name (string/trim (string/slice rest 0 paren)))
      (when (> (length name) 0) name))))

(defn- php-run-single-test [name]
  (task/run (string "phpunit " name) "vendor/bin/phpunit" @["--filter" name]))

(run-gutter/register-handler "php"
  (fn [trimmed _lines _idx] (php-extract-test trimmed))
  (fn [_buf _line name] (php-run-single-test name)))

# ── PHP IDE commands ─────────────────────────────────────────────────────────

(command/define "php-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (php-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (php-run-single-test target)
        (editor/echo "No PHPUnit test* method found at or above cursor" "error")))))

(command/define "php-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "php " path) "php" @[path])
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "php-doctor"
  (fn [&]
    (def tools ["php" "composer" "intelephense" "phpstan" "php-cs-fixer" "phpunit"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "PHP doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :php-mode)
(keymap/set "g i" "lsp-implementation" :php-mode)
(keymap/set "space c t" "php-run-test-at-cursor" :php-mode)
(keymap/set "space c r" "php-run-current-file" :php-mode)
