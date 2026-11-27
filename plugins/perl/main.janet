# Perl plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "perl" "treesitter")
(semantic/register-provider "perl" "lsp")

# ── Fallback highlighting ────────────────────────────────────────────────────

(syntax/define-rules "perl"
  ["sub" "my" "our" "local" "use" "no" "require" "package" "if" "elsif"
   "else" "unless" "while" "until" "for" "foreach" "do" "last" "next"
   "redo" "goto" "return" "wantarray" "eval" "die" "warn" "print"
   "printf" "sprintf" "exists" "delete" "defined" "bless" "ref" "scalar"
   "keys" "values" "each" "sort" "map" "grep" "push" "pop" "shift"
   "unshift" "chomp" "chop" "split" "join" "reverse" "lc" "uc" "length"
   "substr" "index" "int" "abs" "srand" "undef"]
  "#")

(syntax/map-extension "pl" "perl")
(syntax/map-extension "pm" "perl")
(syntax/map-extension "t" "perl")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "perl-mode"
  {:parent "prog"
   :layers [:perl-mode]
   :setup (fn []
            (def width (option/get "perl-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "perl" {:command "perltidy" :args @["-st" "-se"]})

# ── Perl IDE commands ────────────────────────────────────────────────────────

(command/define "perl-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (if (string/has-suffix? ".t" path)
          (task/run (string "prove " path) "prove" @["-lv" path])
          (task/run (string "perl " path) "perl" @[path]))
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "perl-check-syntax"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "perl -c " path) "perl" @["-cw" path])
        (editor/echo "Save buffer to a file before checking syntax" "error")))))

(command/define "perl-doctor"
  (fn [&]
    (def tools ["perl" "prove" "perlnavigator" "perltidy" "perlcritic"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Perl doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "space c r" "perl-run-current-file" :perl-mode)
(keymap/set "space c c" "perl-check-syntax" :perl-mode)
