# R language plugin — R scripts and notebooks.
(plugin/define
  {:name "r"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["r"]
   :extensions {"r" ["r" "R"]}
   :toolchain {:id "r.toolchain"
               :language "r"
               :detect ["DESCRIPTION"]
               :actions {"test" {:program "Rscript" :args ["-e" "testthat::test_local()"]}}}
   :capabilities [:process-execution :editor-access]})
