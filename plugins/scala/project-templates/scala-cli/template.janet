(template/define
  {:id "scala.cli-project"
   :name "Scala CLI Project"
   :description "A lightweight Scala project run directly by scala-cli: shared project.scala directives, munit suite, and scala-cli run/test wired up."
   :category "application"
   :language "scala"
   :source "."
   :toolchain "scala.scala-cli"
   :variables {:scala_version {:type "choice"
                               :default "3.6.2"
                               :choices ["2.13.15" "3.3.4" "3.6.2"]
                               :description "Scala compiler version"}}})
