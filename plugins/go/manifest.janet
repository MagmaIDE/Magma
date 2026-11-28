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
                         "tidy"      {:program "go" :args ["mod" "tidy"]}}
               :options [{:key "race" :label "Race detector" :description "Enable data race detection (-race)" :kind "bool" :default "false" :apply {:flag "-race"} :actions ["build" "test" "run"]}
                         {:key "verbose" :label "Verbose output" :description "Print packages and test logs (-v)" :kind "bool" :default "false" :apply {:flag "-v"} :actions ["build" "test"]}
                         {:key "tags" :label "Build tags" :description "Comma-separated build constraint tags (-tags)" :kind "str" :apply {:flag-value "-tags"} :actions ["build" "test" "run"]}
                         {:key "ldflags" :label "Linker flags" :description "Arguments passed to go tool link (-ldflags)" :kind "str" :apply {:flag-value "-ldflags"} :actions ["build" "run"]}
                         {:key "test-filter" :label "Test regex" :description "Run only tests matching regex (-run)" :kind "str" :apply {:flag-value "-run"} :actions ["test"]}
                         {:key "count" :label "Test count" :description "Run each test N times (-count, 1 disables cache)" :kind "str" :apply {:flag-value "-count"} :actions ["test"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to go" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
