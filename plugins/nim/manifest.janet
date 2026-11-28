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
                         "format" {:program "nimpretty" :args ["."]}}
               :options [{:key "release" :label "Release build" :description "Compile with release optimizations (-d:release)" :kind "bool" :default "false" :apply {:flag "-d:release"} :actions ["build" "test" "run"]}
                         {:key "define" :label "Define symbol" :description "Define a compile-time symbol (-d:...)" :kind "str" :apply {:prefix "-d:"} :actions ["build" "test" "run"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to nimble" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
