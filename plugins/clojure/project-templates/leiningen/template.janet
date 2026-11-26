(template/define
  {:id "clojure.leiningen"
   :name "Clojure Application (Leiningen)"
   :description "A Leiningen application: project.clj, main namespace, clojure.test suite, and lein run/test wired up."
   :category "application"
   :language "clojure"
   :source "."
   :toolchain "clojure.leiningen"
   :variables {:clojure_version {:type "choice"
                                 :default "1.12.1"
                                 :choices ["1.11.4" "1.12.0" "1.12.1"]
                                 :description "org.clojure/clojure version"}}})
