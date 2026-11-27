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
                         "doc"         {:program "cargo" :args ["doc" "--no-deps"]}}}
   :capabilities [:process-execution :editor-access]})
