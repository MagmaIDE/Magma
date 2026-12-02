# Slint plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "slint" "treesitter")
(semantic/register-provider "slint" "lsp")

# ── Fallback highlighting ────────────────────────────────────────────────────

(syntax/define-rules "slint"
  ["import" "export" "from" "as"
   "component" "inherits" "uses" "implements"
   "struct" "enum" "global" "interface"
   "property" "callback" "function" "pure"
   "public" "private" "protected"
   "in" "out" "in-out"
   "if" "else" "for" "return" "let"
   "animate" "states" "transitions" "when" "changed"
   "true" "false" "parent" "root" "self"
   "int" "float" "bool" "string" "color" "brush" "image"
   "length" "physical-length" "duration" "angle" "percent"
   "relative-font-size" "easing"]
  "//")

(syntax/map-extension "slint" "slint")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "slint-mode"
  {:parent "prog"
   :layers [:slint-mode]
   :setup (fn []
            (def width (option/get "slint-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────
# slint-lsp's formatter takes a path; /dev/stdin makes it consume the text
# the formatter registry pipes through stdin.  Windows has no /dev/stdin.

(unless (= (os/which) :windows)
  (formatter/register "slint" {:command "slint-lsp" :args @["format" "/dev/stdin"]}))

# ── Previews ─────────────────────────────────────────────────────────────────

(defn- slint-buffer-id [ev]
  (def raw (get ev :buffer-id))
  (cond
    (number? raw) raw
    (string? raw) (scan-number raw)
    nil))

(defn- slint-path [buf-id]
  (when buf-id
    (def path (try (buffer/path buf-id) ([_] nil)))
    (when (and path (string/has-suffix? ".slint" path))
      path)))

(defn- slint-viewer []
  (def cmd (or (option/get "slint-viewer-command") "slint-viewer"))
  (or (toolchain/find-extended cmd)
      (do
        (notify/post "error"
                     (string "Slint viewer not found: " cmd)
                     "Install it with `cargo install --locked slint-viewer` or set slint-viewer-command")
        nil)))

(defn- slint-shell-quote [s]
  (if (= (os/which) :windows)
    (string "\"" s "\"")
    (string "'" (string/replace-all "'" "'\\''" s) "'")))

# One screenshot per buffer per session: the preview session reloads the
# image from this path whenever the buffer text that produced it changes.
(defn- slint-temp-png [buf-id]
  (def dir (or (os/getenv "TMPDIR") (os/getenv "TEMP") (os/getenv "TMP") "/tmp"))
  (string dir "/magma-slint-preview-" buf-id ".png"))

(defn- slint-file? [path]
  (def mode (get (try (os/stat path) ([_] nil)) :mode :missing))
  (or (= mode :file) (= mode :link)))

(defn- slint-render-preview [buf-id &opt quiet]
  (def path (slint-path buf-id))
  (unless path
    (editor/echo "Save the buffer to a .slint file first" "error")
    (break))
  (when-let [viewer (slint-viewer)]
    (def png (slint-temp-png buf-id))
    (def result (process/run viewer @["--screenshot" png path]))
    (def code (get result :exit-code -1))
    (if (and (= code 0) (slint-file? png))
      (do
        (def title (string "Slint Preview — " (buffer/name buf-id)))
        (preview/open {:kind "image"
                       :buffer-id buf-id
                       :title title
                       :path png
                       :content (buffer/slice buf-id 0 (buffer/len buf-id))})
        (editor/echo (string "Slint preview — " path)))
      (do
        (def out (string/trim (string (get result :stdout "") "\n" (get result :stderr ""))))
        (def detail (string/slice out 0 (min 400 (length out))))
        (unless quiet
          (notify/post "error" "Slint preview failed"
                       (if (> (length detail) 0) detail (string "slint-viewer exited " code))))
        (editor/log-message (string "[slint] preview failed: " detail))))))

(command/define "slint-preview"
  (fn [&]
    (when-let [buf-id (buffer/current)]
      (slint-render-preview buf-id))))

(command/define "slint-live-preview"
  (fn [&]
    (def buf-id (buffer/current))
    (if-let [path (slint-path buf-id)]
      (when-let [viewer (slint-viewer)]
        (process/spawn (slint-shell-quote viewer)
                       (string "--auto-reload " (slint-shell-quote path)))
        (editor/echo (string "Slint live preview — " path)))
      (editor/echo "Save the buffer to a .slint file first" "error"))))

(command/define "slint-check"
  (fn [&]
    (def buf-id (buffer/current))
    (if-let [path (slint-path buf-id)]
      (when-let [viewer (slint-viewer)]
        (def result (process/run viewer @["--check" path]))
        (def code (get result :exit-code -1))
        (if (= code 0)
          (editor/echo (string "Slint check passed — " path))
          (do
            (def out (string/trim (string (get result :stdout "") "\n" (get result :stderr ""))))
            (def detail (string/slice out 0 (min 500 (length out))))
            (notify/post "error" "Slint check failed"
                         (if (> (length detail) 0) detail (string "slint-viewer exited " code)))
            (editor/log-message (string "[slint] check failed: " detail)))))
      (editor/echo "Save the buffer to a .slint file first" "error"))))

# Re-render on save only when the buffer already has a visible preview — a
# dead preview must not turn every save into a compile.  Failures stay in
# the log: a mid-edit save often does not compile, and a toast per save
# would be noise.
(event/on "buffer-after-save"
  (fn [ev]
    (when-let [buf-id (slint-buffer-id ev)]
      (def visible
        (some |(and (= buf-id (get $ :buffer-id))
                    (not= "editor" (get $ :mode)))
              (preview/list)))
      (when (and (slint-path buf-id) visible)
        (slint-render-preview buf-id true)))))

# ── IDE commands ─────────────────────────────────────────────────────────────

(command/define "slint-doctor"
  (fn [&]
    (def tools ["slint-lsp" "slint-viewer"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Slint doctor — " (string/join parts "  ")))))

# ── Mode keybindings ────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :slint-mode)
(keymap/set "g i" "lsp-implementation" :slint-mode)
(keymap/set "ctrl-shift-v" "slint-preview" :slint-mode)
(keymap/set "space c l" "slint-live-preview" :slint-mode)
(keymap/set "space c c" "slint-check" :slint-mode)
(keymap/set "space c d" "slint-doctor" :slint-mode)
(unless (= (os/which) :windows)
  (keymap/set "space c f" "slint-format-buffer" :slint-mode))
