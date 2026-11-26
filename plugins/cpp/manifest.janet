# Cpp language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about cpp: highlighting, completion,
# major mode and formatting.
(plugin/define
  {:name "cpp"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["cpp"]
   :extensions {"cpp" ["cpp" "cc" "cxx" "hpp" "hh" "hxx"]}
   :lsp {"cpp" {:markers ["compile_commands.json" "compile_flags.txt"] :server-key "clangd"}}
   :toolchains [{:id "cpp.cmake"
                 :language "cpp"
                 :detect ["CMakeLists.txt"]
                 :debug {:adapter "codelldb"}
                 :lifecycle ["clean" "configure" "build" "test" "run"]
                 :actions {"configure" {:program "cmake" :args ["-S" "." "-B" "build"]}
                           "build"     {:program "cmake" :args ["--build" "build"] :build-before "configure"}
                           "test"      {:program "ctest" :args ["--test-dir" "build"] :build-before "build"}
                           "run"       {:program "cmake" :args ["--build" "build" "--target" "run"] :debuggable true}
                           "clean"     {:program "cmake" :args ["--build" "build" "--target" "clean"]}}}
                {:id "cpp.makefile"
                 :language "cpp"
                 :detect ["Makefile"]
                 :debug {:adapter "codelldb"}
                 :actions {"build" {:program "make" :args []}
                           "test"  {:program "make" :args ["test"]}
                           "run"   {:program "make" :args ["run"] :debuggable true}
                           "clean" {:program "make" :args ["clean"]}}}]
   :capabilities [:process-execution :editor-access]})
