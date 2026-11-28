# R language plugin — R scripts and notebooks.
(plugin/define
  {:name "r"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["r"]
   :extensions {"r" ["r" "R"]}
   :lsp {"r" {:markers ["DESCRIPTION" ".Rprofile"] :single-file true :args ["--slave" "-e" "languageserver::run()"]}}
   :toolchain {:id "r.toolchain"
               :language "r"
               :detect ["DESCRIPTION"]
               :lifecycle ["test" "lint" "format" "doc"]
               :actions {"test"   {:program "Rscript" :args ["-e" "testthat::test_local()"]}
                         "lint"   {:program "Rscript" :args ["-e" "lintr::lint_package()"]}
                         "format" {:program "Rscript" :args ["-e" "styler::style_pkg()"]}
                         "doc"    {:program "Rscript" :args ["-e" "roxygen2::roxygenise()"]}}
               :options [{:key "vanilla" :label "Vanilla R" :description "Skip .Rprofile and saved workspace (--vanilla)" :kind "bool" :default "false" :apply {:flag "--vanilla"} :actions ["test" "lint" "format" "doc"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to Rscript" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
