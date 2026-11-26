(template/define
  {:id "cpp.cmake"
   :name "C++ Application (CMake)"
   :description "A C++ executable configured with CMake, compile_commands.json for clangd, and a run target wired to cmake --build build --target run. Configure once with cmake -B build."
   :category "application"
   :language "cpp"
   :source "."
   :toolchain "cpp.cmake"
   :variables {:cpp_standard {:type "choice"
                              :default "20"
                              :choices ["17" "20" "23"]
                              :description "ISO C++ language standard"}
               :compiler {:type "choice"
                          :default "c++"
                          :choices ["c++" "g++" "clang++"]
                          :description "C++ compiler for the CMake project"}}})
