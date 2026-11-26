(template/define
  {:id "php.cli-application"
   :name "PHP CLI Application (Composer)"
   :description "A Composer-managed PHP command-line app with a bin/ entry point, composer start script, and PHPUnit tests. The PSR-4 namespace derives from the project name (CamelCase)."
   :category "application"
   :language "php"
   :source "."
   :toolchain "php.composer"
   :variables {:php_version {:type "choice"
                             :default "8.4"
                             :choices ["8.2" "8.3" "8.4"]
                             :description "Minimum PHP version"}}})
