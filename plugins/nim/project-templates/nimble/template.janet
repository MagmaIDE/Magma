(template/define
  {:id "nim.nimble"
   :name "Nim Package (nimble)"
   :description "A nimble-packaged Nim module with a test task and nimble build/test wired up. The module name is the snake_case form of the project name, so dashed names stay importable."
   :category "library"
   :language "nim"
   :source "."
   :variables {:nim_version {:type "choice"
                             :default "2.2"
                             :choices ["1.6" "2.0" "2.2"]
                             :description "Minimum Nim version"}
               :license {:type "choice"
                         :default "MIT"
                         :choices ["MIT" "Apache-2.0" "GPL-3.0"]
                         :description "SPDX license identifier"}
               :author {:type "text"
                        :default "Your Name"
                        :description "Author name recorded in the nimble file"}}})
