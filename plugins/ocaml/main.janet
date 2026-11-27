# OCaml plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "ocaml" "treesitter")
(semantic/register-provider "ocaml" "lsp")

# ── Fallback highlighting ────────────────────────────────────────────────────

(syntax/define-rules "ocaml"
  ["let" "in" "rec" "if" "then" "else" "match" "with" "when" "begin"
   "end" "type" "of" "and" "module" "sig" "struct" "functor" "open"
   "include" "try" "exception" "function" "fun" "mutable" "ref" "true"
   "false" "not" "ignore" "as" "private" "virtual" "inherit"
   "constraint" "lazy" "assert"]
  "(*")

(syntax/map-extension "ml" "ocaml")
(syntax/map-extension "mli" "ocaml")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "ocaml-mode"
  {:parent "prog"
   :layers [:ocaml-mode]
   :setup (fn []
            (def width (option/get "ocaml-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "ocaml" {:command "ocamlformat" :args @["--name" "buffer.ml" "-"]})

# ── OCaml IDE commands (.ml ↔ .mli switch + doctor) ──────────────────────────

(defn- ocaml-counterpart-path [path]
  (cond
    (string/has-suffix? ".mli" path)
    (string (string/slice path 0 (- (length path) 4)) ".ml")
    (string/has-suffix? ".ml" path)
    (string (string/slice path 0 (- (length path) 3)) ".mli")
    nil))

(command/define "ocaml-switch-ml-mli"
  (fn [&]
    (when-let [buf (buffer/current)]
      (when-let [path (buffer/path buf)]
        (if-let [target (ocaml-counterpart-path path)]
          (command/run "open-file" :path target)
          (editor/echo "Current buffer is not an .ml or .mli file" "error"))))))

(command/define "ocaml-dune-promote"
  (fn [&]
    (task/run "dune promote" "dune" @["promote"])))

(command/define "ocaml-doctor"
  (fn [&]
    (def tools ["ocaml" "ocamlc" "dune" "opam" "ocamllsp" "ocamlformat"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "OCaml doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :ocaml-mode)
(keymap/set "space c h" "ocaml-switch-ml-mli" :ocaml-mode)
(keymap/set "space c p" "ocaml-dune-promote" :ocaml-mode)
