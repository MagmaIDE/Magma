# PHP language plugin — PHP scripts and templates.
(plugin/define
  {:name "php"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["php"]
   :extensions {"php" ["php" "phtml"]}
   :lsp {"php" {:markers ["composer.json"] :single-file true :args ["--stdio"]}}
   :toolchain {:id "php.composer"
               :language "php"
               :detect ["composer.json"]
               :lifecycle ["install" "test" "run" "lint" "format"]
               :actions {"install" {:program "composer" :args ["install"]}
                         "test"    {:program "composer" :args ["test"]}
                         "run"     {:program "php" :args ["bin/app"]}
                         "lint"    {:program "phpstan" :args ["analyse"]}
                         "format"  {:program "php-cs-fixer" :args ["fix"]}}}
   :capabilities [:process-execution :editor-access]})
