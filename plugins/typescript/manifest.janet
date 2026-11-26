# Typescript language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about typescript: highlighting, completion,
# major mode and formatting.
(plugin/define
  {:name "typescript"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["typescript"]
   :extensions {"typescript" ["ts" "tsx" "mts" "cts"]}
   :lsp {"typescript" {:markers ["tsconfig.json" "jsconfig.json" "package.json"] :server-key "tsserver"}}
   :toolchain {:id "typescript.node"
               :language "typescript"
               :detect ["package.json"]
               :debug {:adapter "js-debug-adapter"}
               :actions {"build" {:program "npm" :args ["run" "build"]}
                         "test"  {:program "npm" :args ["test"]}
                         "run"   {:program "npm" :args ["start"] :debuggable true}}}
   :capabilities [:process-execution :editor-access]})
