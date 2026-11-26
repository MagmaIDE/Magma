(template/define
  {:id "kotlin.maven-application"
   :name "Kotlin Application (Maven)"
   :description "A Kotlin executable built with Maven: kotlin-maven-plugin, JUnit 5 tests via kotlin.test, and exec:java run wired up."
   :category "application"
   :language "kotlin"
   :source "."
   :toolchain "kotlin.maven"
   :variables {:kotlin_version {:type "choice"
                                :default "2.1.20"
                                :choices ["1.9.25" "2.0.21" "2.1.20"]
                                :description "Kotlin stdlib and compiler version"}
               :jvm_target {:type "choice"
                            :default "17"
                            :choices ["11" "17" "21"]
                            :description "JVM target bytecode level"}}})
