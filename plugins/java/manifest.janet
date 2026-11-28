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
                           "clean"   {:program "mvn" :args ["clean"]}}
                 :options [{:key "profile" :label "Maven profile" :description "Comma-separated profiles to activate (-P)" :kind "str" :apply {:flag-value "-P"} :actions ["build" "test" "package" "run" "verify"]}
                           {:key "skip-tests" :label "Skip tests" :description "Skip running tests (-DskipTests)" :kind "bool" :default "false" :apply {:flag "-DskipTests"} :actions ["build" "package" "verify"]}
                           {:key "offline" :label "Offline mode" :description "Work offline (-o)" :kind "bool" :default "false" :apply {:flag "-o"} :actions ["build" "test" "package" "run" "verify"]}
                           {:key "main-class" :label "Main class" :description "Override exec.mainClass" :kind "str" :apply {:prefix "-Dexec.mainClass="} :actions ["run"]}
                           {:key "test-filter" :label "Test class/method" :description "Filter tests (-Dtest=...)" :kind "str" :apply {:prefix "-Dtest="} :actions ["test"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional Maven arguments" :kind "str" :apply :split-args}]}
                {:id "java.gradle"
                 :language "java"
                 :detect ["build.gradle" "build.gradle.kts" "settings.gradle" "settings.gradle.kts"]
                 :debug {:adapter "java-debug-adapter"}
                 :lifecycle ["clean" "build" "test" "check" "run"]
                 :actions {"build" {:program "gradle" :args ["build"]}
                           "test"  {:program "gradle" :args ["test"] :debuggable true}
                           "check" {:program "gradle" :args ["check"]}
                           "run"   {:program "gradle" :args ["run"] :debuggable true}
                           "clean" {:program "gradle" :args ["clean"]}}
                 :options [{:key "offline" :label "Offline mode" :description "Execute without accessing network resources" :kind "bool" :default "false" :apply {:flag "--offline"} :actions ["build" "test" "check" "run"]}
                           {:key "info" :label "Info logging" :description "Set log level to info (--info)" :kind "bool" :default "false" :apply {:flag "--info"} :actions ["build" "test" "check" "run"]}
                           {:key "no-daemon" :label "No daemon" :description "Do not use the Gradle daemon" :kind "bool" :default "false" :apply {:flag "--no-daemon"} :actions ["build" "test" "check" "run"]}
                           {:key "test-filter" :label "Test filter" :description "Filter tests (--tests)" :kind "str" :apply {:flag-value "--tests"} :actions ["test"]}
                           {:key "jvm-args" :label "GRADLE_OPTS" :description "JVM options for Gradle" :kind "str" :apply {:env "GRADLE_OPTS"} :actions ["build" "test" "run"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional Gradle arguments" :kind "str" :apply :split-args}]}]
   :capabilities [:process-execution :editor-access]})
