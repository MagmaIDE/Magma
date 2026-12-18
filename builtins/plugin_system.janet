# Plugin System — discovery, dependency resolution, startup.
#
# A plugin is a directory with a manifest.janet calling plugin/define (see
# builtins/plugin_manifest.janet) and an entry script (conventionally
# main.janet).  Dependencies resolve depth-first before a plugin loads;
# unknown or cyclic dependencies are reported, never silently skipped.
# Template/toolchain contributions are picked up here too — see
# builtins/plugin_templates.janet.

# ── Helpers ──────────────────────────────────────────────────────────────────

(defn- stat-mode
  "The :mode of a filesystem entry, :missing if it does not exist.
   os/stat returns nil for absent paths (no error), so the default of
   the get must be :missing — never a plausible mode."
  [path]
  (if-let [st (try (os/stat path) ([_] nil))]
    (get st :mode :missing)
    :missing))

(defn- dir-exists? [path] (= :directory (stat-mode path)))

(defn- file-exists? [path] (let [m (stat-mode path)] (or (= :file m) (= :link m))))

# ── Discovery ────────────────────────────────────────────────────────────────

(defn plugin/discover
  "Register every plugin found under `root`.  A sub-directory is a plugin
   when it holds a manifest.janet; directories without one are not plugins.
   Returns the number of plugins found."
  [root]
  (var count 0)
  (each entry (try (os/dir root) ([_] @[]))
    (def dir (string root "/" entry))
    (when (dir-exists? dir)
      (def manifest (string dir "/manifest.janet"))
      (when (file-exists? manifest)
        (setdyn :magma/plugin-dir dir)
        (try
          (editor/load-file manifest)
          ([err] (editor/warn (string "[plugin] bad manifest " manifest ": " err))))
        (++ count))))
  count)

# ── Dependency resolution ────────────────────────────────────────────────────

(defn plugin/enable-many
  "Load each plugin named in `names` together with its dependencies,
   depth-first.  Returns :ok, or a string describing the first unknown
   plugin, cycle, or load failure."
  [names]
  (def visiting @{})
  (def done @{})
  (var result :ok)
  (defn visit [n]
    (unless (get done n)
      (when (get visiting n)
        (error (string "dependency cycle at plugin " n)))
      (def status (plugin/status n))
      (unless status
        (error (string "plugin not found: " n)))
      (put visiting n true)
      (each dep (get status :deps @[])
        (visit dep))
      (put visiting n nil)
      # The entry script resolves sibling files against its own directory.
      (setdyn :magma/plugin-dir (get status :root ""))
      (when (and (= (get status :loaded) false) (= (plugin/load n) :error))
        (error (string "plugin failed to load: " n)))
      (put done n true)))
  (try
    (each n names (visit n))
    ([err] (set result err)))
  result)

(defn plugin/enable
  "Load a plugin and its dependencies.  See plugin/enable-many."
  [name]
  (plugin/enable-many [name]))

# ── Startup ──────────────────────────────────────────────────────────────────

(defn- find-bundled-plugins-root [cwd]
  (def exe (or (try (editor/exe-path) ([_] nil)) ""))
  (def parts (if (> (length exe) 0) (string/split "/" exe) @[]))
  (def exe-dir (when (> (length parts) 1)
                 (string/join (array/slice parts 0 (- (length parts) 1)) "/")))
  (def repo-dir (when (> (length parts) 3)
                  (string/join (array/slice parts 0 (- (length parts) 3)) "/")))
  (find |(and $ (dir-exists? $))
        @[(string cwd "/plugins")
          (when exe-dir (string exe-dir "/plugins"))
          (when repo-dir (string repo-dir "/plugins"))]))

(defn plugin/bootstrap
  "Discover plugins from disk — nothing loads here except :core plugins,
   which enable right after discovery (they provide editor-wide surfaces
   like themes, not per-project language support).  Manifests evaluate
   (languages, launch policies, toolchains register) but other entries
   stay unloaded until enabled: explicitly by a verb or the settings
   page, or on request when an opened project matches a plugin's
   language (plugin_install.janet offers the enable).
   plugins-enabled=false disables discovery entirely; plugins-root
   overrides the user plugin directory (the fallback is
   ~/.config/magma/plugins); plugins-disabled names are never offered.
   The bundled directory is <cwd>/plugins."
  [cwd home]
  (def bundled (or (find-bundled-plugins-root cwd) (string cwd "/plugins")))
  (ts/set-bundled-plugins-root bundled)
  (unless (= (option/get "plugins-enabled") "false")
    (plugin/discover bundled)
    (def configured (option/get "plugins-root"))
    (def user-root
      (cond
        (and configured (> (length configured) 0)) configured
        (> (length home) 0) (string home "/.config/magma/plugins")
        nil))
    (when (and user-root (> (length user-root) 0))
      (plugin/discover user-root))
    (each p (plugin/list)
      (when (get p :core)
        (when (= :ok (plugin/enable (get p :name)))
          (editor/log-message
            (string "[plugin] enabled core: " (get p :name))))))))

# ── Events ───────────────────────────────────────────────────────────────────

(event/on "plugin-registered"
  (fn [data]
    (editor/log-message
      (string "[plugin] registered: " (get data :name "?") " v" (get data :version "?")))))

(event/on "plugin-loaded"
  (fn [data]
    (editor/log-message (string "[plugin] loaded: " (get data :name "?")))))
