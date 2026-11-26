# Nim language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about nim: highlighting, completion,
# major mode.
(plugin/define
  {:name "nim"
   :version "0.1.0"
   :entry "main.janet"
   :languages ["nim"]
   :extensions {"nim" ["nim"]}
   :lsp {"nim" {:markers ["*.nimble" "nim.cfg"]}}
   :toolchain {:id "nim.nimble"
               :language "nim"
               :detect ["*.nimble" "nim.cfg"]
               :debug {:adapter "codelldb"}
               :actions {"build" {:program "nimble" :args ["build"]}
                         "test"  {:program "nimble" :args ["test"]}
                         "run"   {:program "nimble" :args ["run"] :debuggable true}}}
   :capabilities [:process-execution :editor-access]})
