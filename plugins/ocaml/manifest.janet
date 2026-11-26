# Ocaml language plugin — OCaml sources and interfaces.
(plugin/define
  {:name "ocaml"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["ocaml"]
   :extensions {"ocaml" ["ml" "mli"]}
   :lsp {"ocaml" {:single-file true}}
   :toolchain {:id "ocaml.dune"
               :language "ocaml"
               :detect ["dune-project"]
               :actions {"build" {:program "dune" :args ["build"]}
                         "test"  {:program "dune" :args ["runtest"]}
                         "run"   {:program "dune" :args ["exec" "bin/main"]}
                         "clean" {:program "dune" :args ["clean"]}}}
   :capabilities [:process-execution :editor-access]})
