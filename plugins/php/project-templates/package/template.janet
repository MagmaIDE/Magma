(template/define
  {:id "php.package"
   :name "PHP Package (Composer)"
   :description "A PSR-4 Composer library: PHPUnit tests, composer test script, and strict autoload mapping. The PSR-4 namespace derives from the project name (CamelCase)."
   :category "library"
   :language "php"
   :source "."
   :toolchain "php.composer"
   :variables {:php_version {:type "choice"
                             :default "8.4"
                             :choices ["8.2" "8.3" "8.4"]
                             :description "Minimum PHP version"}}})
