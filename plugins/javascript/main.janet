# JavaScript plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "javascript" "treesitter")
(semantic/register-provider "javascript" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "javascript-mode"
  {:parent "prog"
   :layers [:javascript-mode]
   :setup (fn []
            (def width (option/get "javascript-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "javascript"
  {:command "npx" :args @["prettier" "--stdin-filepath" "dummy.js"]})

# ── Test detection (Jest / Vitest / Node test) & run-gutter ──────────────────

(defn- js-extract-quoted [s]
  (var res nil)
  (each q ["\"" "'" "`"]
    (when-let [i1 (string/find q s)
               i2 (string/find q s (+ i1 1))]
      (def name (string/slice s (+ i1 1) i2))
      (when (> (length name) 0)
        (set res name)
        (break))))
  res)

(defn- js-extract-test [trimmed]
  (when (or (string/has-prefix? "test(" trimmed)
            (string/has-prefix? "it(" trimmed)
            (string/has-prefix? "test.only(" trimmed)
            (string/has-prefix? "it.only(" trimmed))
    (js-extract-quoted trimmed)))

(defn- js-run-single-test [name]
  (task/run (string "test " name) "npm" @["test" "--" "-t" name]))

(run-gutter/register-handler "javascript"
  (fn [trimmed _lines _idx] (js-extract-test trimmed))
  (fn [_buf _line name] (js-run-single-test name)))

# ── JavaScript IDE commands ──────────────────────────────────────────────────

(defn- js-counterpart-path [path]
  (var target nil)
  (each [src dst] [[".test.jsx" ".jsx"] [".spec.jsx" ".jsx"]
                   [".test.js" ".js"] [".spec.js" ".js"]
                   [".jsx" ".test.jsx"] [".js" ".test.js"]]
    (when (string/has-suffix? src path)
      (set target (string (string/slice path 0 (- (length path) (length src))) dst))
      (break)))
  target)

(command/define "javascript-toggle-test-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (when-let [path (buffer/path buf)]
        (if-let [target (js-counterpart-path path)]
          (command/run "open-file" :path target)
          (editor/echo "Current buffer is not a .js/.jsx file" "error"))))))

(command/define "javascript-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (js-extract-test (string/trim (get lines i "")))]
          (set target name)
          (break))
        (-- i))
      (if target
        (js-run-single-test target)
        (editor/echo "No test()/it() call found at or above cursor" "error")))))

(command/define "javascript-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "node " path) "node" @[path])
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "javascript-doctor"
  (fn [&]
    (def tools ["node" "npm" "pnpm" "typescript-language-server" "prettier" "eslint"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "JavaScript doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :javascript-mode)
(keymap/set "g i" "lsp-implementation" :javascript-mode)
(keymap/set "space c a" "javascript-toggle-test-file" :javascript-mode)
(keymap/set "space c t" "javascript-run-test-at-cursor" :javascript-mode)
(keymap/set "space c r" "javascript-run-current-file" :javascript-mode)

# ── Frameworks ───────────────────────────────────────────────────────────────

(framework/register {:id "nextjs" :name "Next.js" :kind "web" :files ["next.config.*"] :dep-file "package.json" :dep-keys ["next"]})
(framework/register {:id "vite" :name "Vite" :kind "web" :files ["vite.config.*"] :dep-file "package.json" :dep-keys ["vite"]})
(framework/register {:id "astro" :name "Astro" :kind "web" :files ["astro.config.*"] :dep-file "package.json" :dep-keys ["astro"]})
(framework/register {:id "svelte" :name "Svelte" :kind "web" :files ["svelte.config.*"] :dep-file "package.json" :dep-keys ["svelte" "@sveltejs/kit"]})
(framework/register {:id "vue" :name "Vue" :kind "web" :files ["nuxt.config.*"] :dep-file "package.json" :dep-keys ["vue" "nuxt"]})
(framework/register {:id "react" :name "React" :kind "web" :files [] :dep-file "package.json" :dep-keys ["react" "react-dom"]})
(framework/register {:id "tailwindcss" :name "Tailwind CSS" :kind "ui" :files ["tailwind.config.*"] :dep-file "package.json" :dep-keys ["tailwindcss"]})
(framework/register {:id "storybook" :name "Storybook" :kind "ui" :files [".storybook"] :dep-file "package.json" :dep-keys ["storybook" "@storybook/react" "@storybook/vue3"]})
