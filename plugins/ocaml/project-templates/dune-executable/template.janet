(template/define
  {:id "ocaml.dune-executable"
   :name "OCaml Executable (dune)"
   :description "A dune-built OCaml executable with a library, inline test suite, and dune build/runtest/exec wired up."
   :category "application"
   :language "ocaml"
   :source "."
   :toolchain "ocaml.dune"
   :variables {:dune_version {:type "choice"
                              :default "3.16"
                              :choices ["3.12" "3.16" "3.17"]
                              :description "Dune language version"}}})
