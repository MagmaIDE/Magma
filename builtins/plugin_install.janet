# Plugin installation and per-project configuration.
#
# Loaded after plugin_system.janet: install clones a repository into a
# plugin root and enables what lands; a project's .magma/plugins.janet
# adjusts what is loaded while that project is open.  Both ride events
# and verbs the core registers.

(defn plugin/user-root
  "The user plugin directory: the plugins-root option when set, else
   ~/.config/magma/plugins.  Nil when no home directory is known."
  []
  (def configured (option/get "plugins-root"))
  (cond
    (and configured (> (length configured) 0)) configured
    (> (length (os/getenv "HOME" "")) 0)
    (string (os/getenv "HOME" "") "/.config/magma/plugins")
    nil))

(defn plugin/install
  "Clone a plugin repository into a plugin root (the user root unless
   given explicitly), discover it, and enable it.  `source` is anything
   `git clone` accepts; the plugin directory name comes from the URL.
   Returns :ok or a failure description."
  [source &opt root]
  (default root (plugin/user-root))
  (if (or (nil? root) (= (length root) 0))
    "no plugin root (set plugins-root or $HOME)"
    (let [norm (string/replace-all "\\" "/" source)
          stripped (string/replace ".git" "" norm)
          name (last (string/split "/" stripped))
          dest (string root "/" name)]
      (cond
        (or (nil? name) (= (length name) 0))
        "cannot derive a plugin name from the source"
        (dir-exists? dest)
        (string "already installed: " dest)
        (let [result (process/run "git" @["clone" "--depth" "1" source dest])]
          (if (= (get result :exit-code) 0)
            (let [found (plugin/discover root)]
              # The directory name is not the plugin name: enable whatever
              # the cloned manifest declared itself as.
              (def installed
                (find (fn [p] (= (get p :root) dest)) (plugin/list)))
              (if (and installed (= :ok (plugin/enable (get installed :name))))
                (do
                  (editor/log-message
                    (string "[plugin] installed " (get installed :name)
                            " (" found " plugins at " root ")"))
                  :ok)
                "cloned, but no manifest.janet with a valid plugin was found"))
            (let [err (or (get result :stderr "") (get result :stdout ""))]
              (string "git clone failed: " (string/slice err 0 (min 160 (length err)))))))))))

# ── Per-project configuration ────────────────────────────────────────────────
#
# <root>/.magma/plugins.janet holds a table:
#   {:enable  ["rust"]          load these in this project, even if the
#                               global plugins-disabled list keeps them off
#    :disable  ["graphql"]}     unload these while this project is open
#
# Unload is a real teardown now (commands, handlers, and bindings go with
# the plugin), so a project can shed plugins it does not want without a
# restart.  A bad config file reports and is skipped.

# The open project's root — the lazy-enable offer's re-fire aims here.
(var *active-root* "")

(event/on "project-opened"
  (fn [data]
    (def root (get data :root ""))
    (set *active-root* root)
    (def config (string root "/.magma/plugins.janet"))
    (when (file-exists? config)
      # Parse as pure Janet data (no code evaluation) so opening an untrusted
      # repository cannot execute arbitrary code via .magma/plugins.janet.
      (def spec
        (try
          (parse (slurp config))
          ([err]
            (editor/warn (string "[plugin] bad project config " config ": " err))
            nil)))
      (when (dictionary? spec)
        (when (get spec :enable)
          (each name (get spec :enable)
            (when (= :ok (plugin/enable name))
              (editor/log-message (string "[plugin] enabled by project: " name)))))
        (when (get spec :disable)
          (each name (get spec :disable)
            (when (plugin/status name)
              (plugin/unload name)
              (editor/log-message (string "[plugin] disabled by project: " name)))))))))

# ── Lazy enablement ──────────────────────────────────────────────────────────
# Bootstrap discovers plugins but does not load them.  When the detected
# project language has no loaded plugin yet, offer the discovered one
# that declares it — nothing loads until the user accepts.

(defn plugin/relight-buffers
  "Activate the major mode an open buffer's path calls for when the
   buffer does not carry it yet — a file opened before its language
   plugin loaded stays in fundamental-mode otherwise, with no LSP, folds,
   or run markers — then refocus every buffer so LSP attach runs."
  []
  # buffer/list yields descriptors; :slab is the buffer id.
  (def ids (map |(get $ :slab) (buffer/list)))
  (each buf-id ids
    (def path (or (buffer/path buf-id) ""))
    (when-let [mode (and (> (length path) 0) (mode-for-path path))]
      (when (and (get *major-modes* mode)
                 (not (= mode (try (buffer/major-mode buf-id) ([_] nil)))))
        (activate-mode mode buf-id))))
  (each buf-id ids
    (event/emit "buffer-focused" {"buffer-id" (string buf-id)})))

(defn- plugin-offer-resolve
  "Answer a plugin offer.  `id` names one plugin or a comma-joined set
   (the project-wide language offer); each member's answer is remembered
   so no other trigger re-asks it."
  [id accepted?]
  (def names (filter |(> (length $) 0) (string/split "," id)))
  (each n names
    (put *offered* (string "plugin/" n) (if accepted? :accepted :declined)))
  (when accepted?
    (var any-loaded false)
    (each n names
      (if (= :ok (plugin/enable n))
        (do (set any-loaded true)
            (editor/log-message (string "[plugin] enabled by offer: " n)))
        (editor/warn (string "[plugin] could not enable " n))))
    (when any-loaded
      # Re-light the project: detection and LSP attach for markers, then
      # modes and LSP for buffers already open.
      (when (> (length *active-root*) 0)
        (event/emit "project-opened" {"root" *active-root*}))
      (plugin/relight-buffers))))

(install/set-plugin-resolver plugin-offer-resolve)

(defn- supports? [record lang]
  (has-value? (get record :languages @[]) lang))

(defn plugin/activate-installed
  "Discover `root`, enable the plugin located at `dest`, relight open
   buffers, and return the activated plugin name."
  [root dest]
  (plugin/discover root)
  (def installed (find (fn [p] (= (get p :root) dest)) (plugin/list)))
  (unless installed
    (error "cloned, but no manifest.janet with a valid plugin was found"))
  (def name (get installed :name))
  (def res (plugin/enable name))
  (unless (= res :ok)
    (error (string "plugin enable failed: " res)))
  (plugin/relight-buffers)
  name)

(command/define "plugin-refresh-registry"
  (fn [_] (plugin/refresh-registry)))

(command/define "plugin-install"
  (fn [args]
    (def src (string/trim (string (or args ""))))
    (when (> (length src) 0)
      (plugin/install-async src))))

(command/define "plugin-update"
  (fn [args]
    (def name (string/trim (string (or args ""))))
    (when (> (length name) 0)
      (plugin/update name))))

(command/define "plugin-uninstall"
  (fn [args]
    (def name (string/trim (string (or args ""))))
    (when (> (length name) 0)
      (plugin/uninstall name))))

(event/on "tasks-detected"
  (fn [data]
    (def lang (get data :language ""))
    (when (> (length lang) 0)
      (unless (some |(and (get $ :loaded) (supports? $ lang)) (plugin/list))
        (when-let [candidate
                   (find |(and (not (get $ :loaded)) (supports? $ lang)) (plugin/list))]
          (def disabled (string/split "," (or (option/get "plugins-disabled") "")))
          (unless (has-value? disabled (get candidate :name))
            (install/offer-enable
              (get candidate :name) (get candidate :name)
              (string "Support for " lang " projects — highlighting, language server, build tasks."))))))))
