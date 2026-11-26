# Php language plugin — PHP scripts and templates.
(plugin/define
  {:name "php"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["php"]
   :extensions {"php" ["php" "phtml"]}
   :lsp {"php" {:single-file true}}
   :toolchain {:id "php.composer"
               :language "php"
               :detect ["composer.json"]
               :actions {"test" {:program "composer" :args ["test"]}
                         "run"  {:program "php" :args ["bin/app"]}}}
   :capabilities [:process-execution :editor-access]})
