(template/define
  {:id "haskell.stack-executable"
   :name "Haskell Executable (Stack)"
   :description "A Stack-managed Haskell executable: stack.yaml resolver, cabal package with a library and hspec suite, and stack build/test/run wired up. The package name derives from the project name (lowercase kebab-case)."
   :category "application"
   :language "haskell"
   :source "."
   :toolchain "haskell.stack"
   :variables {:lts_resolver {:type "choice"
                              :default "lts-22.0"
                              :choices ["lts-22.0" "lts-23.0"]
                              :description "Stackage LTS resolver snapshot"}
               :cabal_version {:type "choice"
                               :default "3.4"
                               :choices ["2.4" "3.0" "3.4"]
                               :description "Cabal package description version"}}})
