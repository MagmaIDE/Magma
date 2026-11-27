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
                         "format"  {:program "bundle" :args ["exec" "rubocop" "-A"]}}}
   :capabilities [:process-execution :editor-access]})
