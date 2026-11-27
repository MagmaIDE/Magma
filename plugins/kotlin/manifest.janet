# Kotlin language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Kotlin: highlighting, completion, LSP,
# major mode, formatting, debugging, toolchains, and project templates.
(plugin/define
  {:name "kotlin"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["kotlin"]
   :extensions {"kotlin" ["kt" "kts"]}
   :lsp {"kotlin" {:markers ["pom.xml" "build.gradle" "build.gradle.kts" "settings.gradle" "settings.gradle.kts"]
                   :single-file true}}
   :toolchains [{:id "kotlin.gradle"
                 :language "kotlin"
                 :detect ["build.gradle.kts" "settings.gradle.kts" "build.gradle" "settings.gradle"]
                 :debug {:adapter "kotlin-debug-adapter"}
                 :lifecycle ["clean" "build" "test" "check" "run" "lint" "format"]
                 :actions {"build"  {:program "gradle" :args ["build"]}
                           "test"   {:program "gradle" :args ["test"] :debuggable true}
                           "check"  {:program "gradle" :args ["check"]}
                           "run"    {:program "gradle" :args ["run"] :debuggable true}
                           "clean"  {:program "gradle" :args ["clean"]}
                           "lint"   {:program "ktlint" :args []}
                           "format" {:program "ktlint" :args ["-F"]}}}
                {:id "kotlin.maven"
                 :language "kotlin"
                 :detect ["pom.xml"]
                 :debug {:adapter "kotlin-debug-adapter"}
                 :lifecycle ["clean" "build" "test" "run" "lint"]
                 :actions {"build" {:program "mvn" :args ["compile"]}
                           "test"  {:program "mvn" :args ["test"] :debuggable true}
                           "run"   {:program "mvn" :args ["exec:java"] :debuggable true}
                           "clean" {:program "mvn" :args ["clean"]}
                           "lint"  {:program "ktlint" :args []}}}]
   :capabilities [:process-execution :editor-access]})
