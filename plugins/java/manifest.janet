# Java language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Java: highlighting, completion, LSP,
# major mode, formatting, debugging, toolchains, and project templates.
(plugin/define
  {:name "java"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["java"]
   :extensions {"java" ["java"]}
   :lsp {"java" {:markers ["pom.xml" "build.gradle" "build.gradle.kts" "settings.gradle" "settings.gradle.kts"]
                 :single-file true}}
   :toolchains [{:id "java.maven"
                 :language "java"
                 :detect ["pom.xml"]
                 :debug {:adapter "java-debug-adapter"}
                 :lifecycle ["clean" "build" "test" "package" "run" "verify"]
                 :actions {"build"   {:program "mvn" :args ["compile"]}
                           "test"    {:program "mvn" :args ["test"] :debuggable true}
                           "package" {:program "mvn" :args ["package"]}
                           "run"     {:program "mvn" :args ["exec:java"] :debuggable true}
                           "verify"  {:program "mvn" :args ["verify"]}
                           "clean"   {:program "mvn" :args ["clean"]}}}
                {:id "java.gradle"
                 :language "java"
                 :detect ["build.gradle" "build.gradle.kts" "settings.gradle" "settings.gradle.kts"]
                 :debug {:adapter "java-debug-adapter"}
                 :lifecycle ["clean" "build" "test" "check" "run"]
                 :actions {"build" {:program "gradle" :args ["build"]}
                           "test"  {:program "gradle" :args ["test"] :debuggable true}
                           "check" {:program "gradle" :args ["check"]}
                           "run"   {:program "gradle" :args ["run"] :debuggable true}
                           "clean" {:program "gradle" :args ["clean"]}}}]
   :capabilities [:process-execution :editor-access]})
