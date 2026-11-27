# Nim language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Nim: highlighting, completion, LSP,
# major mode, formatting, debugging, toolchains, and project templates.
(plugin/define
  {:name "nim"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["nim"]
   :extensions {"nim" ["nim" "nims" "nimble"]}
   :lsp {"nim" {:markers ["*.nimble" "nim.cfg" "config.nims"] :single-file true}}
   :toolchain {:id "nim.nimble"
               :language "nim"
               :detect ["*.nimble" "nim.cfg"]
               :debug {:adapter "codelldb"}
               :lifecycle ["build" "test" "run" "format"]
               :actions {"build"  {:program "nimble" :args ["build"]}
                         "test"   {:program "nimble" :args ["test"]}
                         "run"    {:program "nimble" :args ["run"] :debuggable true}
                         "format" {:program "nimpretty" :args ["."]} }}
   :capabilities [:process-execution :editor-access]})
