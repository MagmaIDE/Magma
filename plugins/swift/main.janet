# Swift plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "swift" "treesitter")
(semantic/register-provider "swift" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "swift-mode"
  {:parent "prog"
   :layers [:swift-mode]
   :setup (fn []
            (def width (option/get "swift-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "swift" {:command "swift-format" :args @["--mode" "stdin"]})

# ── Test detection (XCTest / Swift Testing) & run-gutter ─────────────────────

(defn- swift-extract-test [trimmed lines idx]
  (cond
    (string/has-prefix? "func test" trimmed)
    (when-let [paren (string/find "(" trimmed)]
      (string/trim (string/slice trimmed 5 paren)))
    (string/has-prefix? "func " trimmed)
    (let [prev (if (> idx 0) (string/trim (get lines (- idx 1) "")) "")]
      (when (or (= prev "@Test") (string/has-prefix? "@Test(" prev))
        (when-let [paren (string/find "(" trimmed)]
          (string/trim (string/slice trimmed 5 paren)))))
    nil))

(defn- swift-run-single-test [name]
  (task/run (string "swift test " name) "swift" @["test" "--filter" name]))

(run-gutter/register-handler "swift" swift-extract-test
  (fn [_buf _line name] (swift-run-single-test name)))

# ── Swift IDE commands ───────────────────────────────────────────────────────

(command/define "swift-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (swift-extract-test (string/trim (get lines i "")) lines i)]
          (set target name)
          (break))
        (-- i))
      (if target
        (swift-run-single-test target)
        (editor/echo "No Swift test function found at or above cursor" "error")))))

(command/define "swift-doctor"
  (fn [&]
    (def tools ["swift" "swiftc" "sourcekit-lsp" "swift-format" "swiftlint" "lldb-dap"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Swift doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :swift-mode)
(keymap/set "g i" "lsp-implementation" :swift-mode)
(keymap/set "space c t" "swift-run-test-at-cursor" :swift-mode)
