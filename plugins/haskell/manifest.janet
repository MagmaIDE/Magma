# Haskell language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about haskell: highlighting, completion,
# major mode and formatting.
(plugin/define
  {:name "haskell"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["haskell"]
   :extensions {"haskell" ["hs" "lhs"]}
   :lsp {"haskell" {:markers ["*.cabal" "stack.yaml" "cabal.project" "hie.yaml"]}}
   :toolchains [{:id "haskell.cabal"
                 :language "haskell"
                 :detect ["cabal.project" "*.cabal"]
                 :actions {"build" {:program "cabal" :args ["build"]}
                           "test"  {:program "cabal" :args ["test"]}
                           "run"   {:program "cabal" :args ["run"]}
                           "clean" {:program "cabal" :args ["clean"]}}}
                {:id "haskell.stack"
                 :language "haskell"
                 :detect ["stack.yaml"]
                 :actions {"build" {:program "stack" :args ["build"]}
                           "test"  {:program "stack" :args ["test"]}
                           "run"   {:program "stack" :args ["run"]}
                           "clean" {:program "stack" :args ["clean"]}}}]
   :capabilities [:process-execution :editor-access]})
