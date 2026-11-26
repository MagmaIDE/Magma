(template/define
  {:id "kotlin.gradle-application"
   :name "Kotlin Application (Gradle)"
   :description "A Kotlin executable built with the Gradle Kotlin DSL: application plugin, kotlin.test suite, and gradle run wired up."
   :category "application"
   :language "kotlin"
   :source "."
   :toolchain "kotlin.gradle"
   :variables {:kotlin_version {:type "choice"
                                :default "2.1.20"
                                :choices ["1.9.25" "2.0.21" "2.1.20"]
                                :description "Kotlin compiler version"}
               :jvm_target {:type "choice"
                            :default "17"
                            :choices ["11" "17" "21"]
                            :description "JVM target bytecode level"}}})
