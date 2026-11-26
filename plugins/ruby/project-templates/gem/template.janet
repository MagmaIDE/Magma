(template/define
  {:id "ruby.gem"
   :name "Ruby Gem"
   :description "A distributable Ruby gem: gemspec, bundler, Rake test task, and Minitest suite wired up. Files live under lib/ and the module namespace derives from the project name (CamelCase)."
   :category "library"
   :language "ruby"
   :source "."
   :toolchain "ruby.bundler"
   :variables {:ruby_version {:type "choice"
                              :default "3.4"
                              :choices ["3.2" "3.3" "3.4"]
                              :description "Minimum supported Ruby minor version"}
               :license {:type "choice"
                         :default "MIT"
                         :choices ["MIT" "Apache-2.0" "BSD-2-Clause"]
                         :description "SPDX license identifier"}
               :author {:type "text"
                        :default "Your Name"
                        :description "Author name recorded in the gemspec"}}})
