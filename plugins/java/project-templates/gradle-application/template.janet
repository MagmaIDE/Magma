(template/define
  {:id "java.gradle-application"
   :name "Java Application (Gradle)"
   :description "A Java executable built with Gradle: application plugin, JUnit 5 tests, and gradle run wired up. Classes use the default package; move them into your own package as the project grows."
   :category "application"
   :language "java"
   :source "."
   :toolchain "java.gradle"
   :variables {:java_version {:type "choice"
                              :default "21"
                              :choices ["17" "21" "24"]
                              :description "Java toolchain language release"}}})
