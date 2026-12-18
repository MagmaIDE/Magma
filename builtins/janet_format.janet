# Shared pure-Janet formatters and inspections for zero-dependency language plugins.

(defn- pad-spaces [n]
  (if (<= n 0) "" (string/repeat " " n)))

(defn janet-format/clean
  "Trim trailing whitespace from every line and ensure a single trailing newline."
  [text &opt _opts]
  (def lines (string/split "\n" (string/replace-all "\r\n" "\n" text)))
  (def cleaned (map string/trimr lines))
  (while (and (> (length cleaned) 0) (= (last cleaned) ""))
    (array/pop cleaned))
  (if (empty? cleaned)
    ""
    (string (string/join cleaned "\n") "\n")))

(defn- count-braces [line]
  (var opens 0)
  (var closes 0)
  (var in-str false)
  (var quote 0)
  (var esc false)
  (for i 0 (length line)
    (def b (in line i))
    (cond
      esc (set esc false)
      (and in-str (= b 92)) (set esc true)
      (and in-str (= b quote)) (set in-str false)
      in-str nil
      (or (= b 34) (= b 39)) (do (set in-str true) (set quote b))
      (= b 123) (++ opens)
      (= b 125) (++ closes)))
  [opens closes])

(defn janet-format/brace
  "Re-indent a brace-delimited source file in pure Janet."
  [text &opt opts]
  (def step (or (when (dictionary? opts) (get opts :indent)) 4))
  (def lines (string/split "\n" (string/replace-all "\r\n" "\n" text)))
  (def out @[])
  (var depth 0)
  (each raw lines
    (def trimmed (string/trim raw))
    (if (empty? trimmed)
      (array/push out "")
      (do
        (def starts-close (or (string/has-prefix? "}" trimmed)
                              (string/has-prefix? ")" trimmed)
                              (string/has-prefix? "]" trimmed)))
        (when starts-close (set depth (max 0 (- depth 1))))
        (array/push out (string (pad-spaces (* depth step)) trimmed))
        (let [[o c] (count-braces trimmed)]
          (def net (- o (if starts-close (max 0 (- c 1)) c)))
          (set depth (max 0 (+ depth net)))))))
  (while (and (> (length out) 0) (= (last out) ""))
    (array/pop out))
  (if (empty? out) "" (string (string/join out "\n") "\n")))

(defn- count-parens [line]
  (var opens 0)
  (var closes 0)
  (var in-str false)
  (var esc false)
  (for i 0 (length line)
    (def b (in line i))
    (cond
      esc (set esc false)
      (and in-str (= b 92)) (set esc true)
      (and in-str (= b 34)) (set in-str false)
      in-str nil
      (= b 34) (set in-str true)
      (or (= b 35) (= b 59)) (break)
      (or (= b 40) (= b 91) (= b 123)) (++ opens)
      (or (= b 41) (= b 93) (= b 125)) (++ closes)))
  [opens closes])

(defn janet-format/sexp
  "Re-indent an S-expression source file (Janet, Clojure, Lisp, Scheme) in pure Janet."
  [text &opt opts]
  (def step (or (when (dictionary? opts) (get opts :indent)) 2))
  (def lines (string/split "\n" (string/replace-all "\r\n" "\n" text)))
  (def out @[])
  (var depth 0)
  (each raw lines
    (def trimmed (string/trim raw))
    (if (empty? trimmed)
      (array/push out "")
      (do
        (def starts-close (or (string/has-prefix? ")" trimmed)
                              (string/has-prefix? "]" trimmed)
                              (string/has-prefix? "}" trimmed)))
        (when starts-close (set depth (max 0 (- depth 1))))
        (array/push out (string (pad-spaces (* depth step)) trimmed))
        (let [[o c] (count-parens trimmed)]
          (def net (- o (if starts-close (max 0 (- c 1)) c)))
          (set depth (max 0 (+ depth net)))))))
  (while (and (> (length out) 0) (= (last out) ""))
    (array/pop out))
  (if (empty? out) "" (string (string/join out "\n") "\n")))

(defn- json-pretty [val depth step]
  (def ind (pad-spaces (* depth step)))
  (def inner (pad-spaces (* (+ depth 1) step)))
  (cond
    (nil? val) "null"
    (boolean? val) (if val "true" "false")
    (number? val) (string val)
    (string? val) (json/encode val)
    (indexed? val)
    (if (empty? val)
      "[]"
      (string "[\n"
              (string/join (map |(string inner (json-pretty $ (+ depth 1) step)) val) ",\n")
              "\n" ind "]"))
    (dictionary? val)
    (let [ks (sort (keys val))]
      (if (empty? ks)
        "{}"
        (string "{\n"
                (string/join
                  (map (fn [k]
                         (string inner (json/encode (string k)) ": "
                                 (json-pretty (get val k) (+ depth 1) step)))
                       ks)
                  ",\n")
                "\n" ind "}")))
    (json/encode val)))

(defn janet-format/json
  "Pretty-print JSON in pure Janet via json/decode."
  [text &opt opts]
  (def step (or (when (dictionary? opts) (get opts :indent)) 2))
  (try
    (string (json-pretty (json/decode text) 0 step) "\n")
    ([_] text)))

(defn janet-intel/todo-inspection
  "Return a standard TODO/FIXME inspection spec for `lang`."
  [lang]
  {:id (string lang ".todo")
   :severity "info"
   :check (fn [buf _ _]
            (def text (buffer/slice buf 0 (buffer/len buf)))
            (def lines (string/split "\n" text))
            (def out @[])
            (for i 0 (length lines)
              (def ln (in lines i))
              (when-let [col (or (string/find "TODO" ln) (string/find "FIXME" ln))]
                (array/push out [(+ i 1) col (+ i 1) (+ col 4) "Unresolved TODO/FIXME"])))
            out)})
