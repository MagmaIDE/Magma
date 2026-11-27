# Haskell plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "haskell" "treesitter")
(semantic/register-provider "haskell" "lsp")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "haskell-mode"
  {:parent "prog"
   :layers [:haskell-mode]
   :setup (fn []
            (def width (option/get "haskell-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "haskell" {:command "fourmolu" :args @["--stdin-input-file" "Main.hs"]})

# ── Test detection (HSpec `it "..."`) & run-gutter ───────────────────────────

(defn- haskell-extract-test [trimmed]
  (when (string/has-prefix? "it \"" trimmed)
    (when-let [q2 (string/find "\"" trimmed 4)]
      (def name (string/slice trimmed 4 q2))
      (when (> (length name) 0) name))))

(defn- haskell-run-single-test [name]
  (task/run (string "cabal test " name) "cabal"
            @["test" "--test-options" (string "-m \"" name "\"")]))

(run-gutter/register-handler "haskell"
  (fn [trimmed _lines _idx] (haskell-extract-test trimmed))
  (fn [_buf _line name] (haskell-run-single-test name)))

# ── Haskell IDE commands ─────────────────────────────────────────────────────

(command/define "haskell-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (haskell-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (haskell-run-single-test target)
        (editor/echo "No HSpec it \"...\" test found at or above cursor" "error")))))

(command/define "haskell-hlint"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "hlint " path) "hlint" @[path])
        (task/run "hlint ." "hlint" @["."])))))

(command/define "haskell-doctor"
  (fn [&]
    (def tools ["ghc" "cabal" "stack" "haskell-language-server-wrapper" "fourmolu" "hlint"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Haskell doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :haskell-mode)
(keymap/set "g i" "lsp-implementation" :haskell-mode)
(keymap/set "space c t" "haskell-run-test-at-cursor" :haskell-mode)
(keymap/set "space c l" "haskell-hlint" :haskell-mode)
