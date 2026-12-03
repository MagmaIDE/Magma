# Plugin manifests — the plugin/define pipeline.
#
# Split from plugin_system.janet (discovery and lifecycle) to keep each
# file at one abstraction.  A manifest.janet calls plugin/define while the
# loader binds its directory as :magma/plugin-dir; the filesystem helpers
# come from plugin_system.janet's shared environment, so this file must
# load after it.

(defn plugin/define
  "Declare a plugin.  Called from a plugin's manifest.janet; the loader
   binds the plugin's directory as :magma/plugin-dir while the manifest
   evaluates.  Languages the plugin serves are registered with the
   language registry (wiring modes, queries, and option defaults — see
   language/define); a grammar the plugin ships at
   grammars/tree-sitter-<lang>.<platform-ext> is picked up
   conventionally; an optional :toolchain spec and every
   project-templates/<name>/ template register too.

   Spec keys beyond the loader's own:
     :description    one-line summary, shown on the Plugins page
     :author         author name or handle
     :homepage       project URL
     :tags           discovery keywords (array of strings)
     :extensions     {\"rust\" [\"rs\"]} — file extensions per language
     :filenames      {\"makefile\" [\"Makefile\"]} — exact basenames per
                     language, for extensionless build files
     :lsp            {\"rust\" {:markers [\"Cargo.toml\"]}} — language-server
                     launch policy per language.  :markers are project-root
                     file names (\"*.suffix\" globs allowed) that trigger a
                     server on project open or buffer attach; without them
                     the server starts per buffer (:single-file true is
                     implied).  :server-key names a shared process for
                     several languages (\"tsserver\" for js/ts, \"clangd\"
                     for c/cpp); :args are extra argv.
     :grammar-symbols {\"terraform\" \"tree_sitter_hcl\"} — export name
                     override for a grammar whose C entry point deviates
                     from the conventional tree_sitter_<lang>
     :toolchain      {\"id\" ...} — a toolchain/register spec table
     :core           load right after discovery, without waiting for a
                     project or an offer — for plugins that provide
                     editor-wide surfaces (themes) rather than per-project
                     language support"
  [spec]
  (def root (dyn :magma/plugin-dir ""))
  (def name (get spec :name))
  (unless name (error "plugin/define: :name required"))
  (def entry (get spec :entry "main.janet"))
  (def ext-map (get spec :extensions @{}))
  (def filename-map (get spec :filenames @{}))
  (def lsp-map (get spec :lsp @{}))
  (def caps (get spec :capabilities @[]))
  (def symbol-map (get spec :grammar-symbols @{}))
  (def langs @[])
  (each lang (get spec :languages @[])
    (def syntax (when (file-exists? (string root "/syntax.scm"))
                  (string root "/syntax.scm")))
    (def folds (when (file-exists? (string root "/folds.scm"))
                 (string root "/folds.scm")))
    (def config (when (file-exists? (string root "/config.janet"))
                  (string root "/config.janet")))
    (def spec {:id lang
               :syntax syntax
               :folds folds
               :config config
               :extensions (get ext-map lang @[])
               :filenames (get filename-map lang @[])
               :plugin name})
    (def grammar (ts/grammar-lib-path root lang))
    # The spec literal is a struct; optional grammar keys merge into a
    # fresh table rather than mutating it.
    (def overrides @{})
    (when grammar (put overrides :grammar grammar))
    (when-let [sym (get symbol-map lang)]
      (put overrides :grammar-symbol sym))
    (language/define (merge spec overrides))
    # Spawning a language server is process execution: a manifest that
    # launches one without declaring the capability is a bug, not a
    # sandbox escape — fail loudly so the author fixes the manifest.
    (when-let [lsp (get lsp-map lang)]
      (unless (has-value? caps :process-execution)
        (error (string "plugin/define: " name " declares :lsp for " lang
                       " without the :process-execution capability")))
      (when (and (get lsp :install) (not (has-value? caps :network)))
        (error (string "plugin/define: " name " declares :lsp :install for "
                       lang " without the :network capability")))
      # The root rides along so a bundled :command resolves plugin-relative.
      (def resolved-lsp
        (if-let [ispec (get lsp :install)]
          (merge lsp {:install (install/resolve-spec ispec) :plugin-root root})
          (merge lsp {:plugin-root root})))
      (lsp/register-language-spec lang resolved-lsp))
    (array/push langs lang))
  (defn- register-tc [tc]
    (when (and (get tc :install) (not (has-value? caps :network)))
      (error (string "plugin/define: " name " declares :toolchain :install"
                     " without the :network capability")))
    (def resolved-tc
      (if-let [ispec (get tc :install)]
        (merge tc {:install (install/resolve-spec ispec) :plugin name})
        (merge tc {:plugin name})))
    (toolchain/register resolved-tc))
  (when-let [toolchain (get spec :toolchain)]
    (register-tc toolchain))
  # Multi-flavor languages (maven + gradle, make + cmake) declare a list.
  (each tc (get spec :toolchains @[])
    (register-tc tc))
  (plugin/register-templates root name)
  # Snippets are language-scoped in the registry, so plugin teardown
  # removes them with the language — no plugin attribution needed here.
  (def snippets (string root "/snippets.janet"))
  (when (file-exists? snippets)
    (try
      (editor/load-file snippets)
      ([err]
        (editor/warn (string "[plugin] bad snippets file " snippets ": " err)))))
  (plugin/register
    (merge spec
           {:root root
            :entry entry
            :languages langs
            :capabilities caps})))
