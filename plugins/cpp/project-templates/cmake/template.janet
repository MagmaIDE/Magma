(template/define
  {:id "cpp.cmake"
   :name "C++ Application (CMake)"
   :description "A C++ executable configured with CMake and compile_commands.json for clangd."
   :category "application"
   :language "cpp"
   :source "."
   :variables {:cpp_standard {:type "choice"
                              :default "20"
                              :choices ["17" "20" "23"]
                              :description "ISO C++ language standard"}}})
