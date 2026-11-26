(template/define
  {:id "java.maven-application"
   :name "Java Application (Maven)"
   :description "A Java executable built with Maven: JUnit 5 tests, surefire, and exec:java run wired up. Classes use the default package; move them into your own package as the project grows."
   :category "application"
   :language "java"
   :source "."
   :toolchain "java.maven"
   :variables {:group_id {:type "text"
                          :default "com.example"
                          :required true
                          :description "Maven groupId in pom.xml"}
               :java_version {:type "choice"
                              :default "21"
                              :choices ["17" "21" "24"]
                              :description "Java language release level"}}})
