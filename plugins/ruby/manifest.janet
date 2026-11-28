# Ruby language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Ruby: highlighting, completion, LSP,
# major mode, formatting, debugging, toolchains, and project templates.
(plugin/define
  {:name "ruby"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["ruby"]
   :extensions {"ruby" ["rb" "rake" "gemspec"]}
   :lsp {"ruby" {:markers ["Gemfile" "*.gemspec"] :single-file true}}
   :toolchain {:id "ruby.bundler"
               :language "ruby"
               :detect ["Gemfile"]
               :debug {:adapter "rdbg"}
               :lifecycle ["install" "test" "spec" "run" "lint" "format"]
               :actions {"install" {:program "bundle" :args ["install"]}
                         "test"    {:program "bundle" :args ["exec" "rake" "test"] :debuggable true}
                         "spec"    {:program "bundle" :args ["exec" "rspec"] :debuggable true}
                         "run"     {:program "bundle" :args ["exec" "rake" "run"] :debuggable true}
                         "lint"    {:program "bundle" :args ["exec" "rubocop"]}
                         "format"  {:program "bundle" :args ["exec" "rubocop" "-A"]}}
               :options [{:key "rails-env" :label "RAILS_ENV" :description "Rails/Rack environment" :kind "enum" :default "default" :choices ["default" "development" "test" "production"] :omit-default true :apply {:env "RAILS_ENV"} :actions ["test" "spec" "run"]}
                         {:key "spec-filter" :label "Spec example filter" :description "Run RSpec examples matching string (-e)" :kind "str" :apply {:flag-value "-e"} :actions ["spec"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to bundle/rspec" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
