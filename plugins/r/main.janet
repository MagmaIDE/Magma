# R plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "r" "treesitter")
(semantic/register-provider "r" "lsp")

# ── Fallback highlighting ────────────────────────────────────────────────────

(syntax/define-rules "r"
  ["function" "if" "else" "for" "while" "repeat" "break" "next"
   "return" "switch" "in" "TRUE" "FALSE" "NULL" "NA" "NaN" "Inf"
   "library" "require" "source" "print" "cat" "length" "mean" "median"
   "sum" "min" "max" "apply" "sapply" "lapply" "mapply" "tapply"]
  "#")

(syntax/map-extension "r" "r")
(syntax/map-extension "R" "r")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "r-mode"
  {:parent "prog"
   :layers [:r-mode]
   :setup (fn []
            (def width (option/get "r-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Test detection (testthat `test_that("...", ...)`) & run-gutter ───────────

(defn- r-extract-test [trimmed]
  (when (string/has-prefix? "test_that(" trimmed)
    (var res nil)
    (each q ["\"" "'"]
      (when-let [i1 (string/find q trimmed)
                 i2 (string/find q trimmed (+ i1 1))]
        (def name (string/slice trimmed (+ i1 1) i2))
        (when (> (length name) 0) (set res name) (break))))
    res))

(defn- r-run-single-test [path name]
  (if path
    (task/run (string "testthat " name) "Rscript"
              @["-e" (string "testthat::test_file('" path "')")])
    (task/run (string "testthat " name) "Rscript"
              @["-e" "testthat::test_local()"])))

(run-gutter/register-handler "r"
  (fn [trimmed _lines _idx] (r-extract-test trimmed))
  (fn [buf _line name]
    (r-run-single-test (try (buffer/path buf) ([_] nil)) name)))

# ── R IDE commands ───────────────────────────────────────────────────────────

(command/define "r-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (r-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (r-run-single-test (buffer/path buf) target)
        (editor/echo "No test_that(...) found at or above cursor" "error")))))

(command/define "r-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "Rscript " path) "Rscript" @[path])
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "r-doctor"
  (fn [&]
    (def tools ["R" "Rscript"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "R doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "space c t" "r-run-test-at-cursor" :r-mode)
(keymap/set "space c r" "r-run-current-file" :r-mode)
