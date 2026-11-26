(template/define
  {:id "c.cmake"
   :name "C Application (CMake)"
   :description "A C executable configured with CMake, compile_commands.json for clangd, and a run target wired to cmake --build build --target run. Configure once with cmake -B build."
   :category "application"
   :language "c"
   :source "."
   :toolchain "c.cmake"
   :variables {:c_standard {:type "choice"
                            :default "17"
                            :choices ["11" "17" "23"]
                            :description "ISO C language standard"}
               :compiler {:type "choice"
                          :default "cc"
                          :choices ["cc" "gcc" "clang"]
                          :description "C compiler for the CMake project"}}})
