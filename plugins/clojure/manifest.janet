# Clojure language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about clojure: highlighting, completion,
# major mode.
(plugin/define
  {:name "clojure"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["clojure"]
   :extensions {"clojure" ["clj" "cljs" "cljc" "edn"]}
   :lsp {"clojure" {:markers ["deps.edn" "project.clj" "shadow-cljs.edn"]}}
   :toolchains [{:id "clojure.deps"
                 :language "clojure"
                 :detect ["deps.edn"]
                 :actions {"test" {:program "clojure" :args ["-M:test"]}
                           "run"  {:program "clojure" :args ["-M:main"]}}}
                {:id "clojure.leiningen"
                 :language "clojure"
                 :detect ["project.clj"]
                 :actions {"build" {:program "lein" :args ["compile"]}
                           "test"  {:program "lein" :args ["test"]}
                           "run"   {:program "lein" :args ["run"]}
                           "clean" {:program "lein" :args ["clean"]}}}]
   :capabilities [:process-execution :editor-access]})
