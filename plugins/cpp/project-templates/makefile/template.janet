(template/define
  {:id "cpp.makefile"
   :name "C++ Application (Make)"
   :description "A C++ executable built with a plain Makefile: compile_flags.txt for clangd, run and clean targets wired to make."
   :category "application"
   :language "cpp"
   :source "."
   :toolchain "cpp.makefile"
   :variables {:cpp_standard {:type "choice"
                              :default "20"
                              :choices ["17" "20" "23"]
                              :description "ISO C++ language standard"}
               :compiler {:type "choice"
                          :default "c++"
                          :choices ["c++" "g++" "clang++"]
                          :description "C++ compiler invoked by make"}}})
