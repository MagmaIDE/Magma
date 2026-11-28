# Dart language plugin — Flutter and Dart sources.
(plugin/define
  {:name "dart"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["dart"]
   :extensions {"dart" ["dart"]}
   :lsp {"dart" {:markers ["pubspec.yaml"] :single-file true :args ["language-server" "--protocol=lsp"]}}
   :toolchain {:id "dart.pub"
               :language "dart"
               :detect ["pubspec.yaml"]
               :debug {:adapter "dart"}
               :lifecycle ["deps" "build" "test" "run" "lint" "format"]
               :actions {"deps"   {:program "dart" :args ["pub" "get"]}
                         "build"  {:program "dart" :args ["compile" "exe"]}
                         "test"   {:program "dart" :args ["test"] :debuggable true}
                         "run"    {:program "dart" :args ["run"] :debuggable true}
                         "lint"   {:program "dart" :args ["analyze"]}
                         "format" {:program "dart" :args ["format" "."]}}
               :options [{:key "enable-asserts" :label "Enable asserts" :description "Enable assert statements (--enable-asserts)" :kind "bool" :default "false" :apply {:flag "--enable-asserts"} :actions ["run" "test"]}
                         {:key "define" :label "Define" :description "Environment declaration (-Dkey=value)" :kind "str" :apply {:prefix "-D"} :actions ["build" "run" "test"]}
                         {:key "test-filter" :label "Test name filter" :description "Run tests matching substring (-n)" :kind "str" :apply {:flag-value "-n"} :actions ["test"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to dart" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
