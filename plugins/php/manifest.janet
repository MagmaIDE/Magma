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
                         "format"  {:program "php-cs-fixer" :args ["fix"]}}
               :options [{:key "memory-limit" :label "Memory limit" :description "Override PHP memory_limit (-d memory_limit=...)" :kind "str" :apply {:prefix "-dmemory_limit="} :actions ["run"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to php/composer" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
