(template/define
  {:id "go.binary"
   :name "Go Application"
   :description "A Go executable module with go build, test, and run wired up."
   :category "application"
   :language "go"
   :source "."
   :toolchain "go.toolchain"
   :variables {:module_path {:type "text"
                             :default "example.com/app"
                             :required true
                             :description "Go module import path in go.mod"}
               :go_version {:type "choice"
                            :default "1.23"
                            :choices ["1.21" "1.22" "1.23" "1.24"]
                            :description "Go toolchain version"}}})
