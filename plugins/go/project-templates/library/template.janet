(template/define
  {:id "go.library"
   :name "Go Library"
   :description "A reusable Go library package with unit tests."
   :category "library"
   :language "go"
   :source "."
   :toolchain "go.toolchain"
   :variables {:module_path {:type "text"
                             :default "example.com/lib"
                             :required true
                             :description "Go module import path in go.mod"}
               :go_version {:type "choice"
                            :default "1.23"
                            :choices ["1.21" "1.22" "1.23" "1.24"]
                            :description "Go toolchain version"}}})
