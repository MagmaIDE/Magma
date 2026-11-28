# Nix language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Nix: highlighting, completion, LSP,
# major mode, formatting, and flake toolchains.
(plugin/define
  {:name "nix"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["nix"]
   :extensions {"nix" ["nix"]}
   :lsp {"nix" {:markers ["flake.nix" "shell.nix" "default.nix"] :single-file true}}
   :toolchain {:id "nix.flake"
               :language "nix"
               :detect ["flake.nix"]
               :lifecycle ["build" "test" "run" "format" "update"]
               :actions {"build"  {:program "nix" :args ["build"]}
                         "test"   {:program "nix" :args ["flake" "check"]}
                         "run"    {:program "nix" :args ["run"]}
                         "format" {:program "nix" :args ["fmt"]}
                         "update" {:program "nix" :args ["flake" "update"]}}
               :options [{:key "print-build-logs" :label "Print build logs" :description "Print full build logs on stderr (-L)" :kind "bool" :default "false" :apply {:flag "-L"} :actions ["build" "test" "run"]}
                         {:key "show-trace" :label "Show trace" :description "Print detailed evaluation stack trace (--show-trace)" :kind "bool" :default "false" :apply {:flag "--show-trace"} :actions ["build" "test" "run"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to nix" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
