(defn greet
  "Return a greeting for `name`."
  [name]
  (string/format "Hello, %s!" name))

(defn main
  [& args]
  (print (greet (or (first args) "{{project_name}}"))))
