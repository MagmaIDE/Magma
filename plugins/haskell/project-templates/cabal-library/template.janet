(template/define
  {:id "haskell.cabal-library"
   :name "Haskell Library (cabal)"
   :description "A cabal-built Haskell library with an hspec test suite and cabal build/test wired up. The package name derives from the project name (lowercase kebab-case)."
   :category "library"
   :language "haskell"
   :source "."
   :toolchain "haskell.cabal"
   :variables {:cabal_version {:type "choice"
                               :default "3.4"
                               :choices ["2.4" "3.0" "3.4"]
                               :description "Cabal package description version"}}})
