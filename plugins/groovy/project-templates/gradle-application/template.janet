(template/define
  {:id "groovy.gradle"
   :name "Groovy Application (Gradle)"
   :description "A Groovy executable built with Gradle: application plugin, GroovyTestCase suite, and gradle run/test wired up."
   :category "application"
   :language "groovy"
   :source "."
   :toolchain "groovy.gradle"
   :variables {:groovy_version {:type "choice"
                                :default "5.0.0"
                                :choices ["4.0.15" "4.0.21" "5.0.0"]
                                :description "Apache Groovy version"}
               :main_class {:type "text"
                            :default "App"
                            :required true
                            :description "Main class for the application plugin"}}})
