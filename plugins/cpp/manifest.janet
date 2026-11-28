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
                           "format"    {:program "clang-format" :args ["-i" "-style=file" "--fallback-style=LLVM"]}}
                 :options [{:key "build-type" :label "Build type" :description "CMake build configuration" :kind "enum" :default "Debug" :choices ["Debug" "Release" "RelWithDebInfo" "MinSizeRel"] :omit-default true :apply {:prefix "-DCMAKE_BUILD_TYPE="} :actions ["configure"]}
                           {:key "cxx-std" :label "C++ standard" :description "Override CMAKE_CXX_STANDARD" :kind "enum" :default "default" :choices ["default" "17" "20" "23"] :omit-default true :apply {:prefix "-DCMAKE_CXX_STANDARD="} :actions ["configure"]}
                           {:key "generator" :label "Generator" :description "CMake build system generator (-G, e.g. Ninja)" :kind "str" :apply {:flag-value "-G"} :actions ["configure"]}
                           {:key "target" :label "Build target" :description "Specific CMake target to build (--target)" :kind "str" :apply {:flag-value "--target"} :actions ["build"]}
                           {:key "jobs" :label "Parallel jobs" :description "Concurrent build jobs (-j, 0 = default)" :kind "int" :default "0" :omit-default true :apply {:prefix "-j"} :actions ["build"]}
                           {:key "test-filter" :label "Test regex" :description "Run CTest tests matching regex (-R)" :kind "str" :apply {:flag-value "-R"} :actions ["test"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to cmake/ctest" :kind "str" :apply :split-args}]}
                {:id "cpp.meson"
                 :language "cpp"
                 :detect ["meson.build"]
                 :debug {:adapter "codelldb"}
                 :lifecycle ["clean" "configure" "build" "test"]
                 :actions {"configure" {:program "meson" :args ["setup" "build"]}
                           "build"     {:program "meson" :args ["compile" "-C" "build"]}
                           "test"      {:program "meson" :args ["test" "-C" "build"]}
                           "clean"     {:program "meson" :args ["compile" "-C" "build" "--clean"]}}
                 :options [{:key "build-type" :label "Build type" :description "Meson build type (--buildtype)" :kind "enum" :default "debug" :choices ["debug" "debugoptimized" "release" "minsize"] :omit-default true :apply {:prefix "--buildtype="} :actions ["configure"]}
                           {:key "jobs" :label "Parallel jobs" :description "Concurrent compile jobs (-j, 0 = default)" :kind "int" :default "0" :omit-default true :apply {:prefix "-j"} :actions ["build"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to meson" :kind "str" :apply :split-args}]}
                {:id "cpp.makefile"
                 :language "cpp"
                 :detect ["Makefile"]
                 :debug {:adapter "codelldb"}
                 :lifecycle ["clean" "build" "test" "run" "lint"]
                 :actions {"build" {:program "make" :args []}
                           "test"  {:program "make" :args ["test"]}
                           "run"   {:program "make" :args ["run"] :debuggable true}
                           "clean" {:program "make" :args ["clean"]}
                           "lint"  {:program "clang-tidy" :args []}}
                 :options [{:key "jobs" :label "Parallel jobs" :description "Concurrent make jobs (-j, 0 = default)" :kind "int" :default "0" :omit-default true :apply {:prefix "-j"} :actions ["build" "test"]}
                           {:key "target" :label "Make target" :description "Specific Makefile target" :kind "str" :apply :positional :actions ["build"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional flags or variables (e.g. CXXFLAGS=-O2)" :kind "str" :apply :split-args}]}]
   :capabilities [:process-execution :editor-access]})
