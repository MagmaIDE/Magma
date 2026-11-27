# Go language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Go: highlighting, completion, LSP,
# major mode, formatting, debugging, run configurations, and templates.
(plugin/define
  {:name "go"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["go"]
   :extensions {"go" ["go"]}
   :lsp {"go" {:markers ["go.mod" "go.work"]}}
   :toolchain {:id "go.toolchain"
               :language "go"
               :detect ["go.mod" "go.work"]
               :debug {:adapter "dlv-dap"}
               :lifecycle ["clean" "build" "test" "test-race" "bench" "run" "lint" "format" "tidy"]
               :actions {"build"     {:program "go" :args ["build" "./..."]}
                         "test"      {:program "go" :args ["test" "./..."] :debuggable true}
                         "test-race" {:program "go" :args ["test" "-race" "./..."]}
                         "bench"     {:program "go" :args ["test" "-bench=." "-benchmem" "./..."]}
                         "run"       {:program "go" :args ["run" "."] :debuggable true}
                         "clean"     {:program "go" :args ["clean"]}
                         "lint"      {:program "go" :args ["vet" "./..."]}
                         "format"    {:program "gofmt" :args ["-w" "."]}
                         "tidy"      {:program "go" :args ["mod" "tidy"]}}}
   :capabilities [:process-execution :editor-access]})
