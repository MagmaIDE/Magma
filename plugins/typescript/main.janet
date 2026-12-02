# TypeScript plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "typescript" "treesitter")
(semantic/register-provider "typescript" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# Attach Tailwind CSS language server alongside tsserver in Tailwind projects.
# Uses O(1) WorkspaceModel facets when available to avoid per-open disk scans.
(event/on "buffer-created"
  (fn [data]
    (when-let [buf (get data :buffer)]
      (def path (or (buffer/path buf) ""))
      (when (and (not= (project/root-kind path) :excluded)
                 (or (string/has-suffix? ".tsx" path) (string/has-suffix? ".ts" path)))
        (def mod (project/module-for-path path))
        (def has-tw
          (if mod
            (has-value? (get mod :facets @[]) "tailwindcss")
            (some |(= (get $ :id) "tailwindcss") (project/detect-frameworks))))
        (when has-tw
          (lsp/attach-buffer buf "tailwindcss"))))))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "typescript-mode"
  {:parent "prog"
   :layers [:typescript-mode]
   :setup (fn []
            (def width (option/get "typescript-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "typescript"
  {:command "npx" :args @["prettier" "--stdin-filepath" "dummy.ts"]})

# ── Test detection (Vitest / Jest / Node test) & run-gutter ──────────────────

(defn- ts-extract-quoted [s]
  (var res nil)
  (each q ["\"" "'" "`"]
    (when-let [i1 (string/find q s)
               i2 (string/find q s (+ i1 1))]
      (def name (string/slice s (+ i1 1) i2))
      (when (> (length name) 0)
        (set res name)
        (break))))
  res)

(defn- ts-extract-test [trimmed]
  (when (or (string/has-prefix? "test(" trimmed)
            (string/has-prefix? "it(" trimmed)
            (string/has-prefix? "test.only(" trimmed)
            (string/has-prefix? "it.only(" trimmed))
    (ts-extract-quoted trimmed)))

(defn- ts-run-single-test [name]
  (task/run (string "test " name) "npm" @["test" "--" "-t" name]))

(run-gutter/register-handler "typescript"
  (fn [trimmed _lines _idx] (ts-extract-test trimmed))
  (fn [_buf _line name] (ts-run-single-test name)))

# ── TypeScript IDE commands ──────────────────────────────────────────────────

(defn- ts-counterpart-path [path]
  (var target nil)
  (each [src dst] [[".test.tsx" ".tsx"] [".spec.tsx" ".tsx"]
                   [".test.ts" ".ts"] [".spec.ts" ".ts"]
                   [".tsx" ".test.tsx"] [".ts" ".test.ts"]]
    (when (string/has-suffix? src path)
      (set target (string (string/slice path 0 (- (length path) (length src))) dst))
      (break)))
  target)

(command/define "typescript-toggle-test-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (when-let [path (buffer/path buf)]
        (if-let [target (ts-counterpart-path path)]
          (command/run "open-file" :path target)
          (editor/echo "Current buffer is not a .ts/.tsx file" "error"))))))

(command/define "typescript-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (ts-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (ts-run-single-test target)
        (editor/echo "No test()/it() call found at or above cursor" "error")))))

(command/define "typescript-typecheck"
  (fn [&]
    (task/run "tsc --noEmit" "npx" @["tsc" "--noEmit"])))

(command/define "typescript-doctor"
  (fn [&]
    (def tools ["node" "npm" "pnpm" "tsc" "typescript-language-server" "prettier" "eslint"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "TypeScript doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :typescript-mode)
(keymap/set "g i" "lsp-implementation" :typescript-mode)
(keymap/set "space c a" "typescript-toggle-test-file" :typescript-mode)
(keymap/set "space c t" "typescript-run-test-at-cursor" :typescript-mode)
(keymap/set "space c c" "typescript-typecheck" :typescript-mode)
