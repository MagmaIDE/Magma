# Janet language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about janet: highlighting, completion,
# major mode.
(plugin/define
  {:name "janet"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["janet"]
   :extensions {"janet" ["janet" "jdn"]}
   :grammar-symbols {"janet" "tree_sitter_janet_simple"}
   :toolchain {:id "janet.jpm"
               :language "janet"
               :detect ["project.janet"]
               :actions {"build" {:program "jpm" :args ["build"]}
                         "test"  {:program "janet" :args ["test.janet"]}
                         "run"   {:program "janet" :args ["main.janet"]}
                         "clean" {:program "jpm" :args ["clean"]}}}
   :capabilities [:process-execution :editor-access]})
