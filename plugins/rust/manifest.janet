# Rust language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Rust: highlighting, completion, LSP,
# major mode, formatting, debugging, run configurations, project
# detection, and project templates.
(plugin/define
  {:name "rust"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["rust"]
   :extensions {"rust" ["rs"]}
   :lsp {"rust" {:markers ["Cargo.toml"]}}
   :toolchain {:id "rust.cargo"
               :language "rust"
               :detect ["Cargo.toml"]
               :debug {:adapter "codelldb"}
               :lifecycle ["clean" "check" "build" "test" "test-doc" "run" "run-release" "bench" "lint" "format" "doc"]
               :actions {"build"       {:program "cargo" :args ["build" "--all-targets"]}
                         "check"       {:program "cargo" :args ["check" "--all-targets"]}
                         "test"        {:program "cargo" :args ["test"] :debuggable true}
                         "test-doc"    {:program "cargo" :args ["test" "--doc"]}
                         "run"         {:program "cargo" :args ["run"] :debuggable true}
                         "run-release" {:program "cargo" :args ["run" "--release"]}
                         "bench"       {:program "cargo" :args ["bench"]}
                         "clean"       {:program "cargo" :args ["clean"]}
                         "format"      {:program "cargo" :args ["fmt"]}
                         "lint"        {:program "cargo" :args ["clippy" "--all-targets"]}
                         "doc"         {:program "cargo" :args ["doc" "--no-deps"]}}
               :options [{:key "release" :label "Release mode" :description "Compile with optimizations (--release)" :kind "bool" :default "false" :apply {:flag "--release"} :actions ["build" "check" "test" "run"]}
                         {:key "profile" :label "Build profile" :description "Cargo profile name" :kind "enum" :default "dev" :choices ["dev" "release" "test" "bench"] :omit-default true :apply {:flag-value "--profile"} :actions ["build" "check" "test" "run"]}
                         {:key "features" :label "Features" :description "Comma- or space-separated Cargo features" :kind "str" :apply {:flag-value "--features"} :actions ["build" "check" "test" "run" "lint"]}
                         {:key "all-features" :label "All features" :description "Activate all available features" :kind "bool" :default "false" :apply {:flag "--all-features"} :actions ["build" "check" "test" "run" "lint"]}
                         {:key "no-default-features" :label "No default features" :description "Do not activate default features" :kind "bool" :default "false" :apply {:flag "--no-default-features"} :actions ["build" "check" "test" "run" "lint"]}
                         {:key "package" :label "Package" :description "Workspace package to target (-p)" :kind "str" :apply {:flag-value "-p"} :actions ["build" "check" "test" "run" "lint" "doc"]}
                         {:key "bin" :label "Binary target" :description "Name of the bin target (--bin)" :kind "str" :apply {:flag-value "--bin"} :actions ["build" "run"]}
                         {:key "target" :label "Target triple" :description "Cross-compilation target triple" :kind "str" :apply {:flag-value "--target"} :actions ["build" "check" "test" "run"]}
                         {:key "test-filter" :label "Test filter" :description "Only run tests matching this substring" :kind "str" :apply :positional :actions ["test"]}
                         {:key "rust-log" :label "RUST_LOG" :description "Tracing / env_logger filter directive" :kind "str" :apply {:env "RUST_LOG"} :actions ["run" "test"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to cargo" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
