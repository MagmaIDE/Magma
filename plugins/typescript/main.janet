# TypeScript plugin entry — evaluated once at enable time with the plugin's
# capability context active.

(defn- ts-counterpart-path [path]
  (var target nil)
  (each [src dst] [[".test.tsx" ".tsx"] [".spec.tsx" ".tsx"]
                   [".test.ts" ".ts"] [".spec.ts" ".ts"]
                   [".tsx" ".test.tsx"] [".ts" ".test.ts"]]
    (when (string/has-suffix? src path)
      (set target (string (string/slice path 0 (- (length path) (length src))) dst))
      (break)))
  target)

(language/setup-plugin
  {:id "typescript"
   :formatter {:command "npx" :args @["prettier" "--stdin-filepath" "dummy.ts"]}
   :task-parser {:id "js-ts-toolchain"
                 :matcher @["npm" "npx" "pnpm" "tsc" "vitest" "jest" "eslint"]}
   :doctor {:label "TypeScript"
            :tools ["node" "npm" "pnpm" "tsc" "typescript-language-server" "prettier" "eslint"]}
   :counterpart {:fn ts-counterpart-path
                 :err "Current buffer is not a .ts/.tsx file"}
   :test-at-cursor {:err "No test()/it() call found at or above cursor"}})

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

(command/define "typescript-typecheck"
  (fn [&]
    (task/run "tsc --noEmit" "npx" @["tsc" "--noEmit"])))

(keymap/set "space c c" "typescript-typecheck" :typescript-mode)
