(template/define
  {:id "clojure.deps-edn"
   :name "Clojure Application (deps.edn)"
   :description "A Clojure CLI/deps.edn application: main namespace, clojure.test suite with offline test-runner alias, and clojure -M:main / -M:test wired up."
   :category "application"
   :language "clojure"
   :source "."
   :toolchain "clojure.deps"
   :variables {:clojure_version {:type "choice"
                                 :default "1.12.1"
                                 :choices ["1.11.4" "1.12.0" "1.12.1"]
                                 :description "org.clojure/clojure version"}}})
