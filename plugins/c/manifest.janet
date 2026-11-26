# C language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about C: highlighting, completion, LSP,
# major mode, formatting, and build run configurations.
(plugin/define
  {:name "c"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["c"]
   :extensions {"c" ["c" "h"]}
   :lsp {"c" {:markers ["compile_commands.json" "compile_flags.txt"] :server-key "clangd"}}
   :toolchains [{:id "c.cmake"
                 :language "c"
                 :detect ["CMakeLists.txt"]
                 :debug {:adapter "codelldb"}
                 :lifecycle ["clean" "configure" "build" "test" "run"]
                 :actions {"configure" {:program "cmake" :args ["-S" "." "-B" "build"]}
                           "build"     {:program "cmake" :args ["--build" "build"] :build-before "configure"}
                           "test"      {:program "ctest" :args ["--test-dir" "build"] :build-before "build"}
                           "run"       {:program "cmake" :args ["--build" "build" "--target" "run"] :debuggable true}
                           "clean"     {:program "cmake" :args ["--build" "build" "--target" "clean"]}}}
                {:id "c.makefile"
                 :language "c"
                 :detect ["Makefile"]
                 :debug {:adapter "codelldb"}
                 :actions {"build" {:program "make" :args []}
                           "test"  {:program "make" :args ["test"]}
                           "run"   {:program "make" :args ["run"] :debuggable true}
                           "clean" {:program "make" :args ["clean"]}}}]
   :capabilities [:process-execution :editor-access]})
