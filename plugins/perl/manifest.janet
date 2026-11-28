# Perl language plugin — Perl scripts and modules.
(plugin/define
  {:name "perl"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["perl"]
   :extensions {"perl" ["pl" "pm" "t"]}
   :lsp {"perl" {:markers ["Makefile.PL" "Build.PL" "cpanfile"] :single-file true}}
   :toolchain {:id "perl.toolchain"
               :language "perl"
               :detect ["Makefile.PL" "Build.PL" "cpanfile"]
               :lifecycle ["test" "lint" "format"]
               :actions {"test"   {:program "prove" :args ["-lr" "t"]}
                         "lint"   {:program "perlcritic" :args ["."]}
                         "format" {:program "perltidy" :args ["-b"]}}
               :options [{:key "verbose" :label "Verbose tests" :description "Print all test lines (-v)" :kind "bool" :default "false" :apply {:flag "-v"} :actions ["test"]}
                         {:key "jobs" :label "Parallel jobs" :description "Concurrent test jobs (-j, 0 = default)" :kind "int" :default "0" :omit-default true :apply {:prefix "-j"} :actions ["test"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to prove" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
