# Swift language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Swift: highlighting, completion, LSP,
# major mode, formatting, debugging, toolchains, and project templates.
(plugin/define
  {:name "swift"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["swift"]
   :extensions {"swift" ["swift"]}
   :lsp {"swift" {:markers ["Package.swift"] :single-file true}}
   :toolchain {:id "swift.package"
               :language "swift"
               :detect ["Package.swift"]
               :debug {:adapter "lldb-dap"}
               :lifecycle ["clean" "build" "build-release" "test" "run" "format" "lint"]
               :actions {"build"         {:program "swift" :args ["build"]}
                         "build-release" {:program "swift" :args ["build" "-c" "release"]}
                         "test"          {:program "swift" :args ["test"] :debuggable true}
                         "run"           {:program "swift" :args ["run"] :debuggable true}
                         "clean"         {:program "swift" :args ["package" "clean"]}
                         "format"        {:program "swift-format" :args ["-i" "-r" "."]}
                         "lint"          {:program "swiftlint" :args []}}
               :options [{:key "configuration" :label "Configuration" :description "SwiftPM build configuration (-c)" :kind "enum" :default "debug" :choices ["debug" "release"] :omit-default true :apply {:flag-value "-c"} :actions ["build" "test" "run"]}
                         {:key "target" :label "Target" :description "Specific SwiftPM target (--target)" :kind "str" :apply {:flag-value "--target"} :actions ["build"]}
                         {:key "test-filter" :label "Test filter" :description "Run tests matching regex (--filter)" :kind "str" :apply {:flag-value "--filter"} :actions ["test"]}
                         {:key "verbose" :label "Verbose output" :description "Increase build/test verbosity (-v)" :kind "bool" :default "false" :apply {:flag "-v"} :actions ["build" "build-release" "test" "run"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to swift" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
