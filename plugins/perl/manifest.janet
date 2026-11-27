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
                         "format" {:program "perltidy" :args ["-b"]}}}
   :capabilities [:process-execution :editor-access]})
