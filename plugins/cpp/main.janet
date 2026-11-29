# C++ plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "cpp" "treesitter")
(semantic/register-provider "cpp" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (try (dofile (string dir "/../c/task_parser.janet")) ([_] nil)))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "cpp-mode"
  {:parent "prog"
   :layers [:cpp-mode]
   :setup (fn []
            (def width (option/get "cpp-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "cpp"
  {:command "clang-format"
   :args @["-style=file" "--fallback-style=LLVM"]})

# ── Switch source ↔ header (clangd + filename fallback) ──────────────────────

(defn- cpp-counterpart-path [path]
  (var target nil)
  (each [src dst] [[".cpp" ".hpp"] [".cc" ".hh"] [".cxx" ".hxx"]
                   [".hpp" ".cpp"] [".hh" ".cc"] [".hxx" ".cxx"]]
    (when (string/has-suffix? src path)
      (set target (string (string/slice path 0 (- (length path) (length src))) dst))
      (break)))
  target)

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

(command/define "cpp-switch-source-header"
  (fn [&]
    (when-let [buf (buffer/current)]
      (when-let [path (buffer/path buf)]
        (if (= :ready (get *lsp-servers* "cpp"))
          (lsp/request "cpp" "textDocument/switchSourceHeader"
                       (string "{\"uri\":\"file://" path "\"}"))
          (if-let [target (cpp-counterpart-path path)]
            (command/run "open-file" :path target)
            (editor/echo "Current buffer is not a C++ source or header file" "error")))))))

# ── Test detection (GoogleTest / Catch2) & run-gutter ────────────────────────

(defn- cpp-test-on-line [trimmed _lines _idx]
  (cond
    (or (string/has-prefix? "TEST(" trimmed)
        (string/has-prefix? "TEST_F(" trimmed))
    (when-let [open (string/find "(" trimmed)
               close (string/find ")" trimmed)]
      (def inner (string/slice trimmed (+ open 1) close))
      (def parts (map string/trim (string/split "," inner)))
      (when (>= (length parts) 2)
        (string (get parts 0) "." (get parts 1))))
    (string/has-prefix? "TEST_CASE(" trimmed)
    (when-let [q1 (string/find "\"" trimmed)
               q2 (string/find "\"" trimmed (+ q1 1))]
      (string/slice trimmed (+ q1 1) q2))
    nil))

(defn- cpp-run-single-test [name]
  (def build-dir (or (option/get "cpp-build-dir") "build"))
  (task/run (string "ctest " name) "ctest"
            @["--test-dir" build-dir "--output-on-failure" "-R" name]))

(run-gutter/register-handler "cpp" cpp-test-on-line
  (fn [_buf _line name] (cpp-run-single-test name)))

# ── Compile, CMake configure, & doctor ───────────────────────────────────────

(command/define "cpp-compile-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (let [cxx (or (option/get "cpp-compiler") "c++")
              std (or (option/get "cpp-std") "c++20")
              out (string path ".out")]
          (task/run (string "compile " path) cxx
                    @[(string "-std=" std) "-Wall" "-Wextra" "-g" path "-o" out]))
        (editor/echo "Save buffer to a file before compiling" "error")))))

(command/define "cpp-cmake-configure"
  (fn [&]
    (def build-dir (or (option/get "cpp-build-dir") "build"))
    (task/run "cmake configure" "cmake"
              @["-S" "." "-B" build-dir "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON"])))

(command/define "cpp-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (cpp-test-on-line (string/trim (get lines i "")) lines i)]
          (set target name)
          (break))
        (-- i))
      (if target
        (cpp-run-single-test target)
        (editor/echo "No TEST/TEST_CASE found at or above cursor" "error")))))

(command/define "cpp-doctor"
  (fn [&]
    (def tools ["c++" "clang++" "g++" "clangd" "clang-format" "clang-tidy" "cmake" "make" "meson" "codelldb"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "C++ doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g d" "lsp-declaration" :cpp-mode)
(keymap/set "g t" "lsp-type-definition" :cpp-mode)
(keymap/set "g i" "lsp-implementation" :cpp-mode)
(keymap/set "space c h" "cpp-switch-source-header" :cpp-mode)
(keymap/set "space c b" "cpp-compile-current-file" :cpp-mode)
(keymap/set "space c c" "cpp-cmake-configure" :cpp-mode)
(keymap/set "space c t" "cpp-run-test-at-cursor" :cpp-mode)
