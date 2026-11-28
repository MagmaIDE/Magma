# Groovy language plugin — Groovy sources, Gradle builds, Jenkinsfiles.
(plugin/define
  {:name "groovy"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["groovy"]
   :extensions {"groovy" ["groovy" "gradle" "jenkinsfile"]}
   :filenames {"groovy" ["Jenkinsfile"]}
   :lsp {"groovy" {:markers ["build.gradle" "settings.gradle" "Jenkinsfile"] :single-file true}}
   :toolchain {:id "groovy.gradle"
               :language "groovy"
               :detect ["build.gradle" "build.gradle.kts"]
               :lifecycle ["clean" "build" "test" "check" "run"]
               :actions {"build" {:program "gradle" :args ["build"]}
                         "test"  {:program "gradle" :args ["test"]}
                         "check" {:program "gradle" :args ["check"]}
                         "run"   {:program "gradle" :args ["run"]}
                         "clean" {:program "gradle" :args ["clean"]}}
               :options [{:key "offline" :label "Offline mode" :description "Execute without accessing network resources" :kind "bool" :default "false" :apply {:flag "--offline"} :actions ["build" "test" "check" "run"]}
                         {:key "info" :label "Info logging" :description "Set log level to info (--info)" :kind "bool" :default "false" :apply {:flag "--info"} :actions ["build" "test" "check" "run"]}
                         {:key "test-filter" :label "Test filter" :description "Filter tests (--tests)" :kind "str" :apply {:flag-value "--tests"} :actions ["test"]}
                         {:key "jvm-args" :label "GRADLE_OPTS" :description "JVM options for Gradle" :kind "str" :apply {:env "GRADLE_OPTS"} :actions ["build" "test" "run"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional Gradle arguments" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
