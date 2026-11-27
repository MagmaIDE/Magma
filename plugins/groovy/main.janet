# Groovy plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "groovy" "treesitter")
(semantic/register-provider "groovy" "lsp")

# ── Fallback highlighting ────────────────────────────────────────────────────

(syntax/define-rules "groovy"
  ["def" "if" "else" "for" "while" "in" "return" "switch" "case"
   "break" "continue" "import" "package" "new" "try" "catch" "finally"
   "throw" "class" "interface" "trait" "extends" "implements" "public"
   "private" "protected" "static" "final" "abstract" "void" "boolean"
   "int" "long" "double" "float" "String" "true" "false" "null" "it"
   "as" "this" "super" "assert" "synchronized" "volatile" "transient"
   "native" "enum"]
  "//")

(syntax/map-extension "groovy" "groovy")
(syntax/map-extension "gradle" "groovy")
(syntax/map-extension "jenkinsfile" "groovy")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "groovy-mode"
  {:parent "prog"
   :layers [:groovy-mode]
   :setup (fn []
            (def width (option/get "groovy-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "groovy" {:command "npm-groovy-lint" :args @["--format" "-"]})

# ── Groovy IDE commands ──────────────────────────────────────────────────────

(command/define "groovy-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "groovy " path) "groovy" @[path])
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "groovy-doctor"
  (fn [&]
    (def tools ["groovy" "groovyc" "gradle" "groovy-language-server" "npm-groovy-lint"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Groovy doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :groovy-mode)
(keymap/set "space c r" "groovy-run-current-file" :groovy-mode)
