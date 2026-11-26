# Ruby language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about ruby: highlighting, completion,
# major mode and formatting.
(plugin/define
  {:name "ruby"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["ruby"]
   :extensions {"ruby" ["rb"]}
   :lsp {"ruby" {:markers ["Gemfile" "*.gemspec"]}}
   :toolchain {:id "ruby.bundler"
               :language "ruby"
               :detect ["Gemfile"]
               :debug {:adapter "rdbg"}
               :actions {"test" {:program "rake" :args ["test"]}
                         "run"  {:program "rake" :args ["run"] :debuggable true}
                         "lint" {:program "rubocop" :args []}}}
   :capabilities [:process-execution :editor-access]})
