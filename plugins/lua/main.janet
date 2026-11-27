# Lua plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "lua" "treesitter")
(semantic/register-provider "lua" "lsp")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "lua-mode"
  {:parent "prog"
   :layers [:lua-mode]
   :setup (fn []
            (def width (option/get "lua-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "lua" {:command "stylua" :args @["-"]})

# ── Test detection (busted `it(...)`) & run-gutter ───────────────────────────

(defn- lua-extract-test [trimmed]
  (when (or (string/has-prefix? "it(\"" trimmed) (string/has-prefix? "it('" trimmed))
    (def q (string/slice trimmed 3 4))
    (when-let [q2 (string/find q trimmed 4)]
      (string/slice trimmed 4 q2))))

(defn- lua-run-single-test [name]
  (task/run (string "busted " name) "busted" @["--filter" name]))

(run-gutter/register-handler "lua"
  (fn [trimmed _lines _idx] (lua-extract-test trimmed))
  (fn [_buf _line name] (lua-run-single-test name)))

# ── Lua IDE commands ─────────────────────────────────────────────────────────

(command/define "lua-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (lua-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (lua-run-single-test target)
        (editor/echo "No busted it(...) test found at or above cursor" "error")))))

(command/define "lua-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "lua " path) "lua" @[path])
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "lua-doctor"
  (fn [&]
    (def tools ["lua" "luajit" "lua-language-server" "stylua" "luacheck" "busted"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Lua doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :lua-mode)
(keymap/set "space c t" "lua-run-test-at-cursor" :lua-mode)
(keymap/set "space c r" "lua-run-current-file" :lua-mode)
