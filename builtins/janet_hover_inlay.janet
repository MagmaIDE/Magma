# Pure-Janet JetBrains-style inlay hints and hover detail engine.
#
# Uses *stub-index* (builtins/janet_stubs.janet) for cross-file return-type
# propagation, call-site parameter-name hints, and full signature + doc hover.

(defn- ident-char? [b]
  (or (and (>= b 65) (<= b 90))
      (and (>= b 97) (<= b 122))
      (and (>= b 48) (<= b 57))
      (= b 95)))

(defn- unwrap-generic [ty]
  (cond
    (and (string/has-prefix? "Option<" ty) (string/has-suffix? ">" ty))
    (string/slice ty 7 (- (length ty) 1))
    (and (string/has-prefix? "Result<" ty) (string/has-suffix? ">" ty))
    (let [inner (string/slice ty 7 (- (length ty) 1))]
      (if-let [c (string/find "," inner)]
        (string/trim (string/slice inner 0 c))
        inner))
    ty))

(defn- last-callee-name [expr]
  (when-let [open (string/find "(" expr)]
    (var i (- open 1))
    (while (and (>= i 0) (ident-char? (in expr i))) (-- i))
    (def start (+ i 1))
    (when (< start open) (string/slice expr start open))))

(defn- constructor-type [v]
  (cond
    (string/has-prefix? "new " v)
    (let [rest (string/trim (string/slice v 4))]
      (when-let [p (or (string/find "(" rest) (string/find "<" rest))]
        (string/trim (string/slice rest 0 p))))
    (when-let [dc (string/find "::" v)]
      (def lhs (string/trim (string/slice v 0 dc)))
      (def rhs (string/slice v (+ dc 2)))
      (when (and (> (length lhs) 0)
                 (>= (in lhs 0) 65) (<= (in lhs 0) 90)
                 (or (string/has-prefix? "new(" rhs)
                     (string/has-prefix? "from(" rhs)
                     (string/has-prefix? "default(" rhs)
                     (string/has-prefix? "with_capacity(" rhs)))
        lhs))
    nil))

(defn- infer-expr-type [lang rhs locals]
  (var v (string/trim rhs))
  (when (string/has-suffix? ";" v) (set v (string/trim (string/slice v 0 (- (length v) 1)))))
  (var unwraps false)
  (when (or (string/has-suffix? "?" v) (string/has-suffix? ".unwrap()" v))
    (set unwraps true)
    (set v (if (string/has-suffix? "?" v)
             (string/trim (string/slice v 0 (- (length v) 1)))
             (string/trim (string/slice v 0 (- (length v) 9))))))
  (def raw-ty
    (or
      (when (empty? v) nil)
      (when (or (string/has-prefix? "\"" v) (string/has-prefix? "r#\"" v))
        (case lang "rust" "&str" "go" "string" "python" "str" "string"))
      (when (or (= v "true") (= v "false") (= v "True") (= v "False"))
        (case lang "rust" "bool" "go" "bool" "python" "bool" "boolean"))
      (when (or (string/has-prefix? "vec![" v) (string/has-prefix? "Vec::new" v)) "Vec<_>")
      (when (string/has-prefix? "Some(" v) "Option<_>")
      (when (or (string/has-prefix? "Ok(" v) (string/has-prefix? "Err(" v)) "Result<_, _>")
      (constructor-type v)
      (get locals v)
      (when-let [callee (last-callee-name v)
                 stub (stubs/lookup lang callee)]
        (get stub :return-type))
      (when (string/has-prefix? "[" v) (case lang "python" "list" "rust" "[_]" "array"))
      (when (and (string/has-prefix? "{" v) (not= lang "rust")) (case lang "python" "dict" "object"))
      (when (scan-number v)
        (if (string/find "." v)
          (case lang "rust" "f64" "go" "float64" "python" "float" "number")
          (case lang "rust" "i32" "go" "int" "python" "int" "number")))))
  (if (and raw-ty unwraps) (unwrap-generic raw-ty) raw-ty))

(defn- call-arg-positions [line open-idx]
  (def out @[])
  (var depth 0)
  (var in-str false)
  (var arg-start (+ open-idx 1))
  (for i (+ open-idx 1) (length line)
    (def b (in line i))
    (cond
      (= b 34) (set in-str (not in-str))
      in-str nil
      (or (= b 40) (= b 91) (= b 123)) (++ depth)
      (or (= b 41) (= b 93) (= b 125))
      (if (and (= b 41) (= depth 0))
        (do
          (def seg (string/slice line arg-start i))
          (def trimmed (string/triml seg))
          (when (> (length (string/trim seg)) 0)
            (array/push out [(+ arg-start (- (length seg) (length trimmed))) (string/trim seg)]))
          (break))
        (set depth (max 0 (- depth 1))))
      (and (= b 44) (= depth 0))
      (do
        (def seg (string/slice line arg-start i))
        (def trimmed (string/triml seg))
        (when (> (length (string/trim seg)) 0)
          (array/push out [(+ arg-start (- (length seg) (length trimmed))) (string/trim seg)]))
        (set arg-start (+ i 1)))))
  out)

(defn- decl-line? [trimmed]
  (or (string/has-prefix? "fn " trimmed) (string/has-prefix? "pub " trimmed)
      (string/has-prefix? "async fn " trimmed) (string/has-prefix? "def " trimmed)
      (string/has-prefix? "function " trimmed) (string/has-prefix? "func " trimmed)
      (string/has-prefix? "fun " trimmed)))

(defn janet-intel/default-inlay-hints
  "Infer local type hints and call-site parameter-name hints using `*stub-index*`."
  [lang text]
  (def lines (string/split "\n" text))
  (def hints @[])
  (def locals @{})
  (for i 0 (length lines)
    (def raw (in lines i))
    (def trimmed (string/trim raw))
    (var pref nil)
    (each p ["let mut " "let " "const " "var " "val "]
      (when (string/has-prefix? p trimmed) (set pref p) (break)))
    (when pref
      (def after (string/slice trimmed (length pref)))
      (when-let [eq (string/find "=" after)]
        (def lhs (string/trim (string/slice after 0 eq)))
        (def rhs (string/slice after (+ eq 1)))
        (if-let [colon (string/find ":" lhs)]
          (let [vname (string/trim (string/slice lhs 0 colon))
                vtype (string/trim (string/slice lhs (+ colon 1)))]
            (when (and (> (length vname) 0) (> (length vtype) 0)) (put locals vname vtype)))
          (when (and (> (length lhs) 0) (nil? (string/find " " lhs))
                     (not (string/has-prefix? "=" (string/trim rhs))))
            (when-let [ty (infer-expr-type lang rhs locals)]
              (put locals lhs ty)
              (when-let [pos (string/find lhs raw)]
                (array/push hints [i (+ pos (length lhs)) (string ": " ty)])))))))
    (unless (or (empty? trimmed) (decl-line? trimmed)
                (string/has-prefix? "//" trimmed) (string/has-prefix? "#" trimmed))
      (when-let [open (string/find "(" raw)
                 callee (last-callee-name raw)
                 stub (stubs/lookup lang callee)
                 params (get stub :params)]
        (when (> (length params) 0)
          (def args (call-arg-positions raw open))
          (for idx 0 (min (length params) (length args))
            (def pname (in (in params idx) 0))
            (def [acol atext] (in args idx))
            (when (and (> (length pname) 1) (not= atext pname) (not (string/has-prefix? (string pname ":") atext)))
              (array/push hints [i acol (string pname ": ")])))))))
  hints)

(defn janet-intel/hover-lines
  "Build rich JetBrains-style hover lines (signature, doc comments, inferred locals, AST)."
  [lang word buf &opt ev]
  (def out @[])
  (def path (or (when ev (get ev :path)) (when buf (try (buffer/path buf) ([_] nil))) ""))
  (if-let [stub (stubs/lookup lang word)]
    (do
      (array/push out ["code" (get stub :signature word)])
      (when-let [doc (get stub :doc)]
        (when (> (length doc) 0)
          (array/push out ["gap" ""])
          (each dl (string/split "\n" doc) (array/push out ["text" dl]))))
      (array/push out ["meta" (string (get stub :file path) ":" (get stub :line 1))]))
    (do
      (when buf
        (def text (buffer/slice buf 0 (buffer/len buf)))
        (def locals @{})
        (each raw (string/split "\n" text)
          (def trimmed (string/trim raw))
          (each p ["let mut " "let " "const " "var " "val "]
            (when (string/has-prefix? p trimmed)
              (def after (string/slice trimmed (length p)))
              (when-let [eq (string/find "=" after)]
                (def lhs (string/trim (string/slice after 0 eq)))
                (def rhs (string/slice after (+ eq 1)))
                (def ty (if-let [c (string/find ":" lhs)]
                          (string/trim (string/slice lhs (+ c 1)))
                          (infer-expr-type lang rhs locals)))
                (def vname (if-let [c (string/find ":" lhs)]
                             (string/trim (string/slice lhs 0 c))
                             lhs))
                (when (and (= vname word) (empty? out))
                  (array/push out ["code" (if ty (string p word ": " ty) trimmed)])
                  (array/push out ["meta" (string (if (> (length path) 0) path "buffer"))]))
                (when ty (put locals vname ty)))
              (break)))))
      (when (empty? out)
        (each d (semantic/definitions word)
          (array/push out ["code" (string (in d 1) " " (in d 0))])
          (array/push out ["meta" (string (in d 2) ":" (in d 3))])
          (break)))))
  out)
