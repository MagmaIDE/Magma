# Haskell language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Haskell: highlighting, completion, LSP,
# major mode, formatting, toolchains, and project templates.
(plugin/define
  {:name "haskell"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["haskell"]
   :extensions {"haskell" ["hs" "lhs"]}
   :lsp {"haskell" {:markers ["*.cabal" "stack.yaml" "cabal.project" "hie.yaml"] :single-file true}}
   :toolchains [{:id "haskell.cabal"
                 :language "haskell"
                 :detect ["cabal.project" "*.cabal"]
                 :lifecycle ["clean" "build" "test" "run" "lint" "format" "doc"]
                 :actions {"build"  {:program "cabal" :args ["build"]}
                           "test"   {:program "cabal" :args ["test"]}
                           "run"    {:program "cabal" :args ["run"]}
                           "clean"  {:program "cabal" :args ["clean"]}
                           "lint"   {:program "hlint" :args ["."]}
                           "format" {:program "fourmolu" :args ["-i" "."]}
                           "doc"    {:program "cabal" :args ["haddock"]}}
                 :options [{:key "optimize" :label "Optimization" :description "GHC optimization level (-O0, -O1, -O2)" :kind "enum" :default "default" :choices ["default" "0" "1" "2"] :omit-default true :apply {:prefix "-O"} :actions ["build" "test" "run"]}
                           {:key "target" :label "Target" :description "Cabal target or component name" :kind "str" :apply :positional :actions ["build" "test" "run"]}
                           {:key "flags" :label "Cabal flags" :description "Package flags (--flags=...)" :kind "str" :apply {:prefix "--flags="} :actions ["build" "test" "run"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to cabal" :kind "str" :apply :split-args}]}
                {:id "haskell.stack"
                 :language "haskell"
                 :detect ["stack.yaml"]
                 :lifecycle ["clean" "build" "test" "run" "lint" "format"]
                 :actions {"build"  {:program "stack" :args ["build"]}
                           "test"   {:program "stack" :args ["test"]}
                           "run"    {:program "stack" :args ["run"]}
                           "clean"  {:program "stack" :args ["clean"]}
                           "lint"   {:program "hlint" :args ["."]}
                           "format" {:program "fourmolu" :args ["-i" "."]}}
                 :options [{:key "fast" :label "Fast build" :description "Disable optimization for faster builds (--fast)" :kind "bool" :default "false" :apply {:flag "--fast"} :actions ["build" "test" "run"]}
                           {:key "pedantic" :label "Pedantic" :description "Turn on -Wall and -Werror (--pedantic)" :kind "bool" :default "false" :apply {:flag "--pedantic"} :actions ["build" "test"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to stack" :kind "str" :apply :split-args}]}]
   :capabilities [:process-execution :editor-access]})
