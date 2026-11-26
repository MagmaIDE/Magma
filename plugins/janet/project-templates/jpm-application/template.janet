(template/define
  {:id "janet.jpm"
   :name "Janet Application (jpm)"
   :description "A jpm-packaged Janet application: project.janet manifest, main entry script, and janet test/run wired up."
   :category "application"
   :language "janet"
   :source "."
   :toolchain "janet.jpm"
   :variables {:janet_version {:type "choice"
                               :default "1.37"
                               :choices ["1.35" "1.36" "1.37"]
                               :description "Minimum Janet version, documented in the README"}
               :license {:type "choice"
                         :default "MIT"
                         :choices ["MIT" "Apache-2.0" "GPL-3.0"]
                         :description "License documented in the README"}}})
