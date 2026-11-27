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
                         "format" {:program "dart" :args ["format" "."]}}}
   :capabilities [:process-execution :editor-access]})
