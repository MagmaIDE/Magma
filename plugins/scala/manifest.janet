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
                           "format" {:program "sbt" :args ["scalafmtAll"]}}}
                {:id "scala.scala-cli"
                 :language "scala"
                 :detect ["project.scala"]
                 :lifecycle ["clean" "build" "test" "run" "format"]
                 :actions {"build"  {:program "scala-cli" :args ["compile" "."]}
                           "test"   {:program "scala-cli" :args ["test" "."]}
                           "run"    {:program "scala-cli" :args ["run" "."]}
                           "clean"  {:program "scala-cli" :args ["clean" "."]}
                           "format" {:program "scala-cli" :args ["fmt" "."]}}}]
   :capabilities [:process-execution :editor-access]})
