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
                         "update" {:program "nix" :args ["flake" "update"]}}}
   :capabilities [:process-execution :editor-access]})
