# Clojure language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Clojure: highlighting, completion, LSP,
# major mode, formatting, toolchains, and project templates.
(plugin/define
  {:name "clojure"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["clojure"]
   :extensions {"clojure" ["clj" "cljs" "cljc" "edn"]}
   :lsp {"clojure" {:markers ["deps.edn" "project.clj" "shadow-cljs.edn" "bb.edn"] :single-file true}}
   :toolchains [{:id "clojure.deps"
                 :language "clojure"
                 :detect ["deps.edn"]
                 :lifecycle ["test" "run" "lint" "format"]
                 :actions {"test"   {:program "clojure" :args ["-M:test"]}
                           "run"    {:program "clojure" :args ["-M:main"]}
                           "lint"   {:program "clj-kondo" :args ["--lint" "src" "test"]}
                           "format" {:program "cljstyle" :args ["fix"]}}
                 :options [{:key "aliases" :label "Aliases" :description "Extra deps.edn aliases (-A:...)" :kind "str" :apply {:prefix "-A:"} :actions ["test" "run"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to clojure" :kind "str" :apply :split-args}]}
                {:id "clojure.leiningen"
                 :language "clojure"
                 :detect ["project.clj"]
                 :lifecycle ["clean" "build" "test" "run" "lint"]
                 :actions {"build" {:program "lein" :args ["compile"]}
                           "test"  {:program "lein" :args ["test"]}
                           "run"   {:program "lein" :args ["run"]}
                           "clean" {:program "lein" :args ["clean"]}
                           "lint"  {:program "clj-kondo" :args ["--lint" "src" "test"]}}
                 :options [{:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to lein" :kind "str" :apply :split-args}]}]
   :capabilities [:process-execution :editor-access]})
