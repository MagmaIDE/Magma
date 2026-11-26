(ns core)

(defn greet
  [name]
  (str "Hello, " name "!"))

(defn -main
  [& args]
  (println (greet (or (first args) "{{project_name}}"))))
