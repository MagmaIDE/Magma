# Scala language plugin — Scala sources and build files.
(plugin/define
  {:name "scala"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["scala"]
   :extensions {"scala" ["scala" "sc"]}
   :lsp {"scala" {:markers ["build.sbt" "project.scala" "build.sc"] :single-file true}}
   :toolchains [{:id "scala.sbt"
                 :language "scala"
                 :detect ["build.sbt"]
                 :lifecycle ["clean" "build" "test" "run" "format"]
                 :actions {"build"  {:program "sbt" :args ["compile"]}
                           "test"   {:program "sbt" :args ["test"]}
                           "run"    {:program "sbt" :args ["run"]}
                           "clean"  {:program "sbt" :args ["clean"]}
                           "format" {:program "sbt" :args ["scalafmtAll"]}}
                 :options [{:key "batch" :label "Batch mode" :description "Run sbt non-interactively (-batch)" :kind "bool" :default "false" :apply {:flag "-batch"} :actions ["build" "test" "run" "clean"]}
                           {:key "sbt-opts" :label "SBT_OPTS" :description "JVM options for sbt" :kind "str" :apply {:env "SBT_OPTS"} :actions ["build" "test" "run"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to sbt" :kind "str" :apply :split-args}]}
                {:id "scala.scala-cli"
                 :language "scala"
                 :detect ["project.scala"]
                 :lifecycle ["clean" "build" "test" "run" "format"]
                 :actions {"build"  {:program "scala-cli" :args ["compile" "."]}
                           "test"   {:program "scala-cli" :args ["test" "."]}
                           "run"    {:program "scala-cli" :args ["run" "."]}
                           "clean"  {:program "scala-cli" :args ["clean" "."]}
                           "format" {:program "scala-cli" :args ["fmt" "."]}}
                 :options [{:key "scala-version" :label "Scala version" :description "Override Scala version (-S)" :kind "str" :apply {:flag-value "-S"} :actions ["build" "test" "run"]}
                           {:key "main-class" :label "Main class" :description "Specify main class (-M)" :kind "str" :apply {:flag-value "-M"} :actions ["run"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to scala-cli" :kind "str" :apply :split-args}]}]
   :capabilities [:process-execution :editor-access]})
