# LSP attach — launch policies declared by plugins.
#
# Marker and path helpers live in lsp_markers.janet.  A plugin's manifest
# declares how its language server starts:
#   :lsp {"rust" {:markers ["Cargo.toml"]}}
# Languages with :markers start when the marker is found — at the open
# project's root, or walking up from an opened file's directory.  Languages
# without markers are single-file: the server starts with the first buffer.
# A :server-key groups languages onto one process (tsserver for js/ts,
# clangd for c/cpp); the group shares the first server that becomes ready.
# The server binary itself resolves in priority order: the
# `<lang>-lsp-command` option, a bundled `:command` (plugin-relative,
# platform-suffixed), a previous `install/fetch` landing, a system
# install, and finally the manifest's `:install` pin, which installs
# (url + sha256 + format) after the user accepts the offer
# (servers-offer-install).

(var *lang-lsp-specs* @{})
(var *buffer-lsp-routes* @{})

(defn lsp/register-language-spec
  "Record `lang`'s launch policy.  Spec keys: :markers (project-root file
   names, \"*.suffix\" and \"prefix.*\" globs allowed), :single-file (start
   with the first buffer even when markers are set), :server-key (share one
   process across languages), :args (extra argv)."
  [lang spec]
  (put *lang-lsp-specs* lang spec))

(defn- spec-for [lang] (get *lang-lsp-specs* lang))

(defn- server-key [lang] (get (spec-for lang) :server-key nil))

(defn- resolve-command
  "The server binary per install.janet's priority chain — the option
   override, the plugin's bundled :command, a previous install landing,
   a system install, or the manifest-pinned download."
  [lang]
  (install/resolve-lsp-command lang (spec-for lang)))

(defn- resolve-args
  "Extra argv: the `<lang>-lsp-args` option wins over the manifest spec.
   When a bundled :janet-script is active, prepend `--janet <script>` so
   the Magma binary runs it directly."
  [lang]
  (def spec (spec-for lang))
  (def opt-args (option/get (string lang "-lsp-args")))
  (def extra
    (if (and opt-args (> (length (string/trim opt-args)) 0))
      (filter |(> (length $) 0) (string/split " " (string/trim opt-args)))
      (get spec :args @[])))
  (def script (when (install/uses-janet-script? lang spec)
                (install/bundled-janet-script spec)))
  (if script
    @["--janet" script ;extra]
    extra))

(defn- group-started?
  "True when a sibling language of this :server-key group already has a
   live or starting server — the group shares it once ready."
  [lang]
  (def key (server-key lang))
  (when key
    (some (fn [l] (and (not (= l lang))
                       (= key (server-key l))
                       (get *lsp-servers* l)))
          (keys *lang-lsp-specs*))))

(defn- ensure-server
  "Start `lang`'s server unless it or its server-key group is live."
  [lang]
  (when (and (spec-for lang)
             (not (get *lsp-servers* lang))
             (not (group-started? lang)))
    (def cmd (resolve-command lang))
    (when cmd
      (put *lsp-servers* lang :starting)
      (lsp/start lang cmd ;(resolve-args lang)))))

(defn lsp-attach/route-for-buffer
  "Return the cached module-scoped LSP route table for `buf-id`, or nil."
  [buf-id]
  (get *buffer-lsp-routes* buf-id))

(defn- attach-buffer
  "Track the buffer's language and start its server when the buffer's
   location calls for one."
  [buf-id]
  (def path (or (buffer/path buf-id) ""))
  (unless (= (project/root-kind path) :excluded)
    (def lang (language-for-path path))
    (when lang
      (put *buffer-languages* buf-id lang)
      (when (> (length path) 0)
        (when-let [route (semantic/route-lsp path lang)]
          (put *buffer-lsp-routes* buf-id route)))
      (def spec (spec-for lang))
      (when spec
        (def markers (get spec :markers @[]))
        (def mod (when (> (length path) 0) (project/module-for-path path)))
        (def mod-root (when mod (get mod :root "")))
        (cond
          (or (empty? markers) (get spec :single-file false)) (ensure-server lang)
          (and mod-root (> (length mod-root) 0) (marker-in-root? mod-root markers)) (ensure-server lang)
          (marker-upstream? path markers) (ensure-server lang))))
    (send-did-open buf-id)))

(event/on "buffer-created" (fn [ev] (when-let [id (scan-number (get ev :buffer-id))] (attach-buffer id))))
(event/on "buffer-focused" (fn [ev] (when-let [id (scan-number (get ev :buffer-id))] (attach-buffer id))))

(event/on "project-opened"
  (fn [data]
    (def root (get data :root ""))
    (def roots @[])
    (when (> (length root) 0) (array/push roots root))
    (each m (project/modules)
      (def mr (get m :root ""))
      (when (and (> (length mr) 0) (not (has-value? roots mr)))
        (array/push roots mr)))
    (each r roots
      (each lang (keys *lang-lsp-specs*)
        (def markers (get (spec-for lang) :markers @[]))
        (when (and (not (empty? markers)) (marker-in-root? r markers))
          (ensure-server lang))))))

# One process, several languages: when a server-key group's first server
# becomes ready, alias it under the sibling language ids so their buffers
# attach instead of spawning a second process.
(event/on "lsp-initialized"
  (fn [ev]
    (def lang (get ev :language))
    (def key (server-key lang))
    (when key
      (each other (keys *lang-lsp-specs*)
        (when (and (not (= other lang)) (= key (server-key other)))
          (when (lsp/share-server lang other)
            (put *lsp-servers* other :ready)
            (each buf-id (keys *buffer-languages*)
              (when (= other (get *buffer-languages* buf-id))
                (put *attached-buffers* buf-id nil)
                (send-did-open buf-id)))))))))

# A shared server crash clears the whole group's state, not just the
# language the event names.  Restart stays passive — the kernel owns the
# restart budget, and the next buffer attach or project-open retries.
(event/on "lsp-server-exited"
  (fn [ev]
    (def exited (get ev :language))
    # No live server of any language left: the pill goes.
    (when (empty? *lsp-servers*)
      (status/set-segment "lsp" ""))
    (def key (server-key exited))
    (each buf-id (keys *buffer-languages*)
      (def lang (get *buffer-languages* buf-id))
      (when (and lang
                 (or (= lang exited) (and key (= key (server-key lang)))))
        (put *lsp-servers* lang nil)
        (put *attached-buffers* buf-id nil)))))

# Plugin teardown unregisters the language; its launch policy goes with it.
(event/on "language-unregistered"
  (fn [data]
    (put *lang-lsp-specs* (get data :name "?") nil)))

# A pinned download landing clears the way: start the server now.  The
# lsp-initialized handler syncs every buffer of the language once the
# handshake is ready — ensure-server alone is enough here, and its guards
# make a duplicate completion a no-op.
(event/on "install-completed"
  (fn [ev]
    (when (= "servers" (get ev :kind))
      (def lang (get ev :id))
      (when (spec-for lang)
        (ensure-server lang)))))
