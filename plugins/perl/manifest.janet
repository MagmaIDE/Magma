# Perl language plugin — Perl scripts and modules.
(plugin/define
  {:name "perl"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["perl"]
   :extensions {"perl" ["pl" "pm" "t"]}
   :toolchain {:id "perl.toolchain"
               :language "perl"
               :detect ["Makefile.PL"]
               :actions {"test" {:program "prove" :args ["-lr" "t"]}}}
   :capabilities [:process-execution :editor-access]})
