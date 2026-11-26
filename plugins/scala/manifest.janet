# Scala language plugin — Scala sources and build files.
(plugin/define
  {:name "scala"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["scala"]
   :extensions {"scala" ["scala" "sc"]}
   :lsp {"scala" {:single-file true}}
   :toolchains [{:id "scala.sbt"
                 :language "scala"
                 :detect ["build.sbt"]
                 :actions {"build" {:program "sbt" :args ["compile"]}
                           "test"  {:program "sbt" :args ["test"]}
                           "run"   {:program "sbt" :args ["run"]}
                           "clean" {:program "sbt" :args ["clean"]}}}
                {:id "scala.scala-cli"
                 :language "scala"
                 :detect ["project.scala"]
                 :actions {"build" {:program "scala-cli" :args ["compile" "."]}
                           "test"  {:program "scala-cli" :args ["test" "."]}
                           "run"   {:program "scala-cli" :args ["run" "."]}
                           "clean" {:program "scala-cli" :args ["clean" "."]}}}]
   :capabilities [:process-execution :editor-access]})
