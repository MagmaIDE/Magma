(template/define
  {:id "c.makefile"
   :name "C Application (Make)"
   :description "A C executable built with a plain Makefile: compile_flags.txt for clangd, run and clean targets wired to make."
   :category "application"
   :language "c"
   :source "."
   :toolchain "c.makefile"
   :variables {:c_standard {:type "choice"
                            :default "17"
                            :choices ["11" "17" "23"]
                            :description "ISO C language standard"}
               :compiler {:type "choice"
                          :default "cc"
                          :choices ["cc" "gcc" "clang"]
                          :description "C compiler invoked by make"}}})
