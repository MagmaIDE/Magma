(template/define
  {:id "haskell.cabal-executable"
   :name "Haskell Executable (cabal)"
   :description "A cabal-built Haskell executable with a library, hspec test suite, and cabal build/test/run wired up. The package name derives from the project name (lowercase kebab-case)."
   :category "application"
   :language "haskell"
   :source "."
   :toolchain "haskell.cabal"
   :variables {:cabal_version {:type "choice"
                               :default "3.4"
                               :choices ["2.4" "3.0" "3.4"]
                               :description "Cabal package description version"}}})
