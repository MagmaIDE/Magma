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
                         "doc"    {:program "dune" :args ["build" "@doc"]}}
               :options [{:key "profile" :label "Dune profile" :description "Build profile (--profile)" :kind "enum" :default "dev" :choices ["dev" "release"] :omit-default true :apply {:flag-value "--profile"} :actions ["build" "test" "run"]}
                         {:key "watch" :label "Watch mode" :description "Rebuild automatically on file changes (-w)" :kind "bool" :default "false" :apply {:flag "-w"} :actions ["build" "test"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to dune" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
