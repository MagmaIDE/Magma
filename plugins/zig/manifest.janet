# Zig language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Zig: highlighting, completion, LSP,
# major mode, formatting, debugging, toolchains, and project templates.
(plugin/define
  {:name "zig"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["zig"]
   :extensions {"zig" ["zig"]}
   :lsp {"zig" {:markers ["build.zig" "build.zig.zon"] :single-file true}}
   :toolchain {:id "zig.toolchain"
               :language "zig"
               :detect ["build.zig"]
               :debug {:adapter "codelldb"}
               :lifecycle ["build" "build-release" "test" "run" "format"]
               :actions {"build"         {:program "zig" :args ["build"]}
                         "build-release" {:program "zig" :args ["build" "-Doptimize=ReleaseSafe"]}
                         "test"          {:program "zig" :args ["build" "test"] :debuggable true}
                         "run"           {:program "zig" :args ["build" "run"] :debuggable true}
                         "format"        {:program "zig" :args ["fmt" "."]}}}
   :capabilities [:process-execution :editor-access]})
