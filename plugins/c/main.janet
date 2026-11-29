# C plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "c" "treesitter")
(semantic/register-provider "c" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "c-mode"
  {:parent "prog"
   :layers [:c-mode]
   :setup (fn []
            (def width (option/get "c-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "c"
  {:command "clang-format"
   :args @["-style=file" "--fallback-style=LLVM"]})

# ── Switch source ↔ header (clangd + filename fallback) ──────────────────────

(defn- c-counterpart-path [path]
  (cond
    (string/has-suffix? ".c" path)
    (string (string/slice path 0 (- (length path) 2)) ".h")
    (string/has-suffix? ".h" path)
    (string (string/slice path 0 (- (length path) 2)) ".c")
    nil))

(defn- strip-file-uri [raw]
  (def trimmed (string/trim (string/trim raw "\"")))
  (if (string/has-prefix? "file://" trimmed)
    (string/slice trimmed 7)
    trimmed))

(event/on "lsp-response"
  (fn [ev]
    (when (= (get ev :method) "textDocument/switchSourceHeader")
      (def raw (or (get ev :result) ""))
      (when (and (> (length raw) 2) (not= raw "null"))
        (def target (strip-file-uri raw))
        (when (> (length target) 0)
          (command/run "open-file" :path target))))))

(command/define "c-switch-source-header"
  (fn [&]
    (when-let [buf (buffer/current)]
      (when-let [path (buffer/path buf)]
        (if (= :ready (get *lsp-servers* "c"))
          (lsp/request "c" "textDocument/switchSourceHeader"
                       (string "{\"uri\":\"file://" path "\"}"))
          (if-let [target (c-counterpart-path path)]
            (command/run "open-file" :path target)
            (editor/echo "Current buffer is not a .c or .h file" "error")))))))

# ── Single-file compile, CMake configure, & doctor ───────────────────────────

(command/define "c-compile-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (let [cc (or (option/get "c-compiler") "cc")
              out (string path ".out")]
          (task/run (string "compile " path) cc
                    @["-Wall" "-Wextra" "-g" path "-o" out]))
        (editor/echo "Save buffer to a file before compiling" "error")))))

(command/define "c-cmake-configure"
  (fn [&]
    (def build-dir (or (option/get "c-build-dir") "build"))
    (task/run "cmake configure" "cmake"
              @["-S" "." "-B" build-dir "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON"])))

(command/define "c-doctor"
  (fn [&]
    (def tools ["cc" "clang" "gcc" "clangd" "clang-format" "clang-tidy" "cmake" "make" "meson" "codelldb"])
    (def parts @[])
    (each t tools
      (def found (toolchain/find-extended t))
      (array/push parts (string t ":" (if found "ok" "missing"))))
    (editor/echo (string "C doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g d" "lsp-declaration" :c-mode)
(keymap/set "g t" "lsp-type-definition" :c-mode)
(keymap/set "space c h" "c-switch-source-header" :c-mode)
(keymap/set "space c b" "c-compile-current-file" :c-mode)
(keymap/set "space c c" "c-cmake-configure" :c-mode)
