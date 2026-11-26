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
                 :actions {"build" {:program "cmake" :args ["--build" "build"]}
                           "run"   {:program "cmake" :args ["--build" "build" "--target" "run"]}}}
                {:id "cpp.makefile"
                 :language "cpp"
                 :detect ["Makefile"]
                 :actions {"build" {:program "make" :args []}
                           "run"   {:program "make" :args ["run"]}
                           "clean" {:program "make" :args ["clean"]}}}]
   :capabilities [:process-execution :editor-access]})
