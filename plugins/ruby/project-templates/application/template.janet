(template/define
  {:id "ruby.application"
   :name "Ruby Application"
   :description "A bundler-managed Ruby executable: bin/ script, lib/ code, Rakefile with run and test tasks, and a Minitest suite. The module namespace derives from the project name (CamelCase)."
   :category "application"
   :language "ruby"
   :source "."
   :toolchain "ruby.bundler"
   :variables {:ruby_version {:type "choice"
                              :default "3.4"
                              :choices ["3.2" "3.3" "3.4"]
                              :description "Minimum supported Ruby minor version"}
               :author {:type "text"
                        :default "Your Name"
                        :description "Author name recorded in the gemspec"}}})
