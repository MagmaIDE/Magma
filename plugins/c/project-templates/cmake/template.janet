(template/define
  {:id "c.cmake"
   :name "C Application (CMake)"
   :description "A C executable configured with CMake and compile_commands.json for clangd."
   :category "application"
   :language "c"
   :source "."
   :variables {:c_standard {:type "choice"
                            :default "17"
                            :choices ["11" "17" "23"]
                            :description "ISO C language standard"}}})
