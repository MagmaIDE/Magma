# Janet language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Janet: highlighting, completion, LSP,
# major mode, formatting, toolchains, and project templates.
(plugin/define
  {:name "janet"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["janet"]
   :extensions {"janet" ["janet" "jdn"]}
   :grammar-symbols {"janet" "tree_sitter_janet_simple"}
   :lsp {"janet" {:markers ["project.janet"] :single-file true}}
   :toolchain {:id "janet.jpm"
               :language "janet"
               :detect ["project.janet"]
               :lifecycle ["clean" "build" "test" "run" "format"]
               :actions {"build"  {:program "jpm" :args ["build"]}
                         "test"   {:program "jpm" :args ["test"]}
                         "run"    {:program "janet" :args ["main.janet"]}
                         "clean"  {:program "jpm" :args ["clean"]}
                         "format" {:program "janet-format" :args ["-i"]}}
               :options [{:key "verbose" :label "Verbose output" :description "Print commands executed by jpm (--verbose)" :kind "bool" :default "false" :apply {:flag "--verbose"} :actions ["build" "test" "clean"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to jpm/janet" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
