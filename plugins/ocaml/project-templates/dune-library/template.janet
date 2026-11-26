(template/define
  {:id "ocaml.dune-library"
   :name "OCaml Library (dune)"
   :description "A dune-built OCaml library with a test suite and dune build/runtest wired up."
   :category "library"
   :language "ocaml"
   :source "."
   :toolchain "ocaml.dune"
   :variables {:dune_version {:type "choice"
                              :default "3.16"
                              :choices ["3.12" "3.16" "3.17"]
                              :description "Dune language version"}}})
