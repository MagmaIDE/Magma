# Groovy language plugin — Groovy sources, Gradle builds, Jenkinsfiles.
(plugin/define
  {:name "groovy"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["groovy"]
   :extensions {"groovy" ["groovy" "gradle" "jenkinsfile"]}
   :filenames {"groovy" ["Jenkinsfile"]}
   :lsp {"groovy" {:single-file true}}
   :toolchain {:id "groovy.gradle"
               :language "groovy"
               :detect ["build.gradle" "build.gradle.kts"]
               :actions {"build" {:program "gradle" :args ["build"]}
                         "test"  {:program "gradle" :args ["test"]}
                         "run"   {:program "gradle" :args ["run"]}
                         "clean" {:program "gradle" :args ["clean"]}}}
   :capabilities [:process-execution :editor-access]})
