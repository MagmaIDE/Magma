# C++ language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about C++: highlighting, completion, LSP,
# major mode, formatting, debugging, build toolchains, and project templates.
(plugin/define
  {:name "cpp"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["cpp"]
   :extensions {"cpp" ["cpp" "cc" "cxx" "hpp" "hh" "hxx"]}
   :lsp {"cpp" {:markers ["compile_commands.json" "compile_flags.txt" "CMakeLists.txt" "Makefile" "meson.build"]
                :single-file true
                :server-key "clangd"
                :args ["--background-index" "--clang-tidy" "--completion-style=detailed" "--header-insertion=iwyu"]}}
   :toolchains [{:id "cpp.cmake"
                 :language "cpp"
                 :detect ["CMakeLists.txt"]
                 :debug {:adapter "codelldb"}
                 :lifecycle ["clean" "configure" "build" "test" "run" "lint" "format"]
                 :actions {"configure" {:program "cmake" :args ["-S" "." "-B" "build" "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON"]}
                           "build"     {:program "cmake" :args ["--build" "build"] :build-before "configure"}
                           "test"      {:program "ctest" :args ["--test-dir" "build" "--output-on-failure"] :build-before "build" :debuggable true}
                           "run"       {:program "cmake" :args ["--build" "build" "--target" "run"] :debuggable true}
                           "clean"     {:program "cmake" :args ["--build" "build" "--target" "clean"]}
                           "lint"      {:program "clang-tidy" :args ["-p" "build"]}
                           "format"    {:program "clang-format" :args ["-i" "-style=file" "--fallback-style=LLVM"]}}}
                {:id "cpp.meson"
                 :language "cpp"
                 :detect ["meson.build"]
                 :debug {:adapter "codelldb"}
                 :lifecycle ["clean" "configure" "build" "test"]
                 :actions {"configure" {:program "meson" :args ["setup" "build"]}
                           "build"     {:program "meson" :args ["compile" "-C" "build"]}
                           "test"      {:program "meson" :args ["test" "-C" "build"]}
                           "clean"     {:program "meson" :args ["compile" "-C" "build" "--clean"]}}}
                {:id "cpp.makefile"
                 :language "cpp"
                 :detect ["Makefile"]
                 :debug {:adapter "codelldb"}
                 :lifecycle ["clean" "build" "test" "run" "lint"]
                 :actions {"build" {:program "make" :args []}
                           "test"  {:program "make" :args ["test"]}
                           "run"   {:program "make" :args ["run"] :debuggable true}
                           "clean" {:program "make" :args ["clean"]}
                           "lint"  {:program "clang-tidy" :args []}}}]
   :capabilities [:process-execution :editor-access]})
