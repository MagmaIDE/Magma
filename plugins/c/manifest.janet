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
                 :actions {"build" {:program "cmake" :args ["--build" "build"]}
                           "run"   {:program "cmake" :args ["--build" "build" "--target" "run"]}}}
                {:id "c.makefile"
                 :language "c"
                 :detect ["Makefile"]
                 :actions {"build" {:program "make" :args []}
                           "run"   {:program "make" :args ["run"]}
                           "clean" {:program "make" :args ["clean"]}}}]
   :capabilities [:process-execution :editor-access]})
