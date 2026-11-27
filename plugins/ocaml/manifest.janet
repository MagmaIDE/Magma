# OCaml language plugin — OCaml sources and interfaces.
(plugin/define
  {:name "ocaml"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["ocaml"]
   :extensions {"ocaml" ["ml" "mli"]}
   :lsp {"ocaml" {:markers ["dune-project" "dune-workspace"] :single-file true}}
   :toolchain {:id "ocaml.dune"
               :language "ocaml"
               :detect ["dune-project"]
               :lifecycle ["clean" "build" "test" "run" "format" "doc"]
               :actions {"build"  {:program "dune" :args ["build"]}
                         "test"   {:program "dune" :args ["runtest"]}
                         "run"    {:program "dune" :args ["exec" "bin/main"]}
                         "clean"  {:program "dune" :args ["clean"]}
                         "format" {:program "dune" :args ["fmt"]}
                         "doc"    {:program "dune" :args ["build" "@doc"]}}}
   :capabilities [:process-execution :editor-access]})
