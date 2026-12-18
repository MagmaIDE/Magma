# Declarative helpers for language plugins.
#
# Eliminates repeated boilerplate across the 50+ language plugins:
#   - option/set-default       non-clobbering defaults for config.janet
#   - task/register-lazy-parser defer loading task_parser.janet until first task
#   - language/setup-plugin    standard providers, major mode, formatter, doctor,
#                              test-file toggle, run-test-at-cursor, and keymaps

(defn option/set-default
  "Set option `key` to `value` only when no user or config value exists."
  [key value]
  (when value
    (def current (option/get key))
    (when (or (nil? current) (= current ""))
      (option/set key value))))

(defn task/register-lazy-parser
  "Register a task output parser under `id` that loads `script-path` on first
   matching task invocation rather than eagerly at plugin enable time."
  [id matcher script-path]
  (var loaded false)
  (task/register-parser id matcher
    (fn [ctx]
      (unless loaded
        (set loaded true)
        (task/unregister-parser id)
        (dofile script-path)
        (task/parse-output ctx)))))

(defn language/setup-plugin
  "Wire standard language-plugin registrations from a declarative spec table:
     :id             language id (required)
     :providers      semantic providers (default [\"treesitter\" \"lsp\"])
     :mode-parent    parent major mode (default \"prog\")
     :formatter      formatter spec table for formatter/register
     :task-parser    {:id str :matcher str|arr :file \"task_parser.janet\"}
     :doctor         {:label str :tools [str ...]} -> defines <id>-doctor
     :counterpart    {:fn (fn [path] str|nil) :err str} -> <id>-toggle-test-file
     :test-at-cursor {:err str} -> <id>-run-test-at-cursor via run-gutter cache
     :lsp-nav        bind `g t` and `g i` on :<id>-mode (default true)"
  [spec]
  (def id (get spec :id))
  (unless id (error "language/setup-plugin: :id required"))
  (def mode (string id "-mode"))
  (def layer (keyword mode))

  (each prov (get spec :providers ["treesitter"])
    (semantic/register-provider id prov))

  (when-let [tp (get spec :task-parser)]
    (when-let [dir (dyn :magma/plugin-dir)]
      (def script (string dir "/" (get tp :file "task_parser.janet")))
      (task/register-lazy-parser (get tp :id) (get tp :matcher) script)))

  (major-mode/define mode
    {:parent (get spec :mode-parent "prog")
     :layers [layer]
     :setup (fn []
              (def width (option/get (string id "-indent-width")))
              (option/set-local "tab-width" width)
              (option/set-local "indent-width" width))})

  (when-let [fmt (get spec :formatter)]
    (builtin/ensure "formatter")
    (when-let [reg (get-in (curenv) ['formatter/register :value])]
      (reg id fmt)))

  (when-let [doc (get spec :doctor)]
    (def label (get doc :label id))
    (def tools (get doc :tools @[]))
    (command/define (string id "-doctor")
      (fn [&]
        (def parts @[])
        (each t tools
          (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
        (editor/echo (string label " doctor — " (string/join parts "  "))))))

  (when-let [cp (get spec :counterpart)]
    (def resolver (get cp :fn))
    (def err-msg (get cp :err (string "No counterpart file for current " id " buffer")))
    (def cmd (string id "-toggle-test-file"))
    (command/define cmd
      (fn [&]
        (when-let [buf (buffer/current)]
          (when-let [path (buffer/path buf)]
            (if-let [target (resolver path)]
              (command/run "open-file" :path target)
              (editor/echo err-msg "error"))))))
    (keymap/set "space c a" cmd layer))

  (when-let [tac (get spec :test-at-cursor)]
    (def err-msg (get tac :err "No runnable test found at or above cursor"))
    (def cmd (string id "-run-test-at-cursor"))
    (command/define cmd
      (fn [&]
        (when-let [buf (buffer/current)]
          (unless (run-gutter/run-at-or-above buf)
            (editor/echo err-msg "error")))))
    (keymap/set "space c t" cmd layer))

  (when-let [intel (get spec :intel)]
    (lang-intel/define id intel))

  (when (get spec :lsp-nav true)
    (keymap/set "g t" "lsp-type-definition" layer)
    (keymap/set "g i" "lsp-implementation" layer)))
