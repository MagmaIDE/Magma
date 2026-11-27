# Erlang plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "erlang" "treesitter")
(semantic/register-provider "erlang" "lsp")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "erlang-mode"
  {:parent "prog"
   :layers [:erlang-mode]
   :setup (fn []
            (def width (option/get "erlang-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "erlang" {:command "erlfmt" :args @["-"]})

# ── Test detection (EUnit `*_test()`) & run-gutter ───────────────────────────

(defn- erlang-extract-test [trimmed]
  (when-let [paren (string/find "()" trimmed)]
    (def name (string/trim (string/slice trimmed 0 paren)))
    (when (or (string/has-suffix? "_test" name)
              (string/has-suffix? "_test_" name))
      name)))

(defn- erlang-run-single-test [name]
  (task/run (string "eunit " name) "rebar3" @["eunit" "--verbose"]))

(run-gutter/register-handler "erlang"
  (fn [trimmed _lines _idx] (erlang-extract-test trimmed))
  (fn [_buf _line name] (erlang-run-single-test name)))

# ── Erlang IDE commands ──────────────────────────────────────────────────────

(command/define "erlang-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (erlang-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (erlang-run-single-test target)
        (editor/echo "No EUnit *_test() function found at or above cursor" "error")))))

(command/define "erlang-dialyzer"
  (fn [&]
    (task/run "rebar3 dialyzer" "rebar3" @["dialyzer"])))

(command/define "erlang-doctor"
  (fn [&]
    (def tools ["erl" "erlc" "rebar3" "erlang_ls" "erlfmt"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Erlang doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :erlang-mode)
(keymap/set "space c t" "erlang-run-test-at-cursor" :erlang-mode)
(keymap/set "space c l" "erlang-dialyzer" :erlang-mode)
