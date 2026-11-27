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
                           "doc"    {:program "cabal" :args ["haddock"]}}}
                {:id "haskell.stack"
                 :language "haskell"
                 :detect ["stack.yaml"]
                 :lifecycle ["clean" "build" "test" "run" "lint" "format"]
                 :actions {"build"  {:program "stack" :args ["build"]}
                           "test"   {:program "stack" :args ["test"]}
                           "run"    {:program "stack" :args ["run"]}
                           "clean"  {:program "stack" :args ["clean"]}
                           "lint"   {:program "hlint" :args ["."]}
                           "format" {:program "fourmolu" :args ["-i" "."]}}}]
   :capabilities [:process-execution :editor-access]})
