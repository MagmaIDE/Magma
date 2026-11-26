(template/define
  {:id "scala.sbt-application"
   :name "Scala Application (sbt)"
   :description "A Scala executable built with sbt: munit test suite, scalac options, and sbt run wired up."
   :category "application"
   :language "scala"
   :source "."
   :toolchain "scala.sbt"
   :variables {:scala_version {:type "choice"
                               :default "3.6.2"
                               :choices ["2.13.15" "3.3.4" "3.6.2"]
                               :description "Scala compiler version"}
               :sbt_version {:type "choice"
                             :default "1.10.1"
                             :choices ["1.9.9" "1.10.1"]
                             :description "sbt launcher version"}}})
