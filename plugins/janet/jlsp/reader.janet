# Error-recovering Janet CST reader with exact 0-based (line, col) spans.
#
# Janet's built-in parser only attaches source maps to tuples, not atoms, and
# aborts on syntax errors.  This reader preserves exact spans for every symbol,
# keyword, literal, and composite form, and recovers from unclosed delimiters
# so completion and hover continue to work while typing.

(def- delim-bytes
  {(chr " ") true (chr "\t") true (chr "\r") true (chr "\n") true
   (chr ",") true (chr "(") true (chr ")") true (chr "[") true
   (chr "]") true (chr "{") true (chr "}") true (chr "\"") true
   (chr "`") true (chr ";") true (chr "#") true})

(defn- make-state [src]
  @{:src src :len (length src) :pos 0 :line 0 :col 0 :errors @[]})

(defn- peek [st &opt off]
  (def i (+ (st :pos) (or off 0)))
  (when (< i (st :len)) (in (st :src) i)))

(defn- advance [st]
  (def b (in (st :src) (st :pos)))
  (put st :pos (+ (st :pos) 1))
  (if (= b 10)
    (do (put st :line (+ (st :line) 1)) (put st :col 0))
    (put st :col (+ (st :col) 1)))
  b)

(defn- add-err [st sl sc el ec msg]
  (array/push (st :errors)
              {:line sl :col sc :end-line el :end-col ec
               :severity 1 :message msg}))

(defn- skip-ws-and-comments [st]
  (while (< (st :pos) (st :len))
    (def b (peek st))
    (cond
      (or (= b 32) (= b 9) (= b 13) (= b 10) (= b 44)) (advance st)
      (= b (chr "#"))
      (while (and (< (st :pos) (st :len)) (not= (peek st) 10))
        (advance st))
      (break))))

(defn- read-string [st]
  (def sl (st :line)) (def sc (st :col)) (def start (st :pos))
  (advance st)
  (var closed false)
  (while (< (st :pos) (st :len))
    (def b (advance st))
    (cond
      (= b (chr "\\")) (when (< (st :pos) (st :len)) (advance st))
      (= b (chr "\"")) (do (set closed true) (break))))
  (unless closed
    (add-err st sl sc (st :line) (st :col) "unterminated string literal"))
  (def raw (string/slice (st :src) start (st :pos)))
  (def val (if closed (try (parse raw) ([_] raw)) raw))
  @{:kind :str :value val :raw raw :start [sl sc] :end [(st :line) (st :col)]})

(defn- read-long-string [st]
  (def sl (st :line)) (def sc (st :col)) (def start (st :pos))
  (var ticks 0)
  (while (= (peek st) (chr "`"))
    (advance st)
    (++ ticks))
  (var closed false)
  (while (< (st :pos) (st :len))
    (if (= (peek st) (chr "`"))
      (do
        (var n 0)
        (while (= (peek st) (chr "`")) (advance st) (++ n))
        (when (= n ticks) (set closed true) (break)))
      (advance st)))
  (unless closed
    (add-err st sl sc (st :line) (st :col) "unterminated long string"))
  (def raw (string/slice (st :src) start (st :pos)))
  (def val (if closed (try (parse raw) ([_] raw)) raw))
  @{:kind :str :value val :raw raw :start [sl sc] :end [(st :line) (st :col)]})

(defn- read-atom [st]
  (def sl (st :line)) (def sc (st :col)) (def start (st :pos))
  (while (< (st :pos) (st :len))
    (def b (peek st))
    (if (get delim-bytes b) (break) (advance st)))
  (def text (string/slice (st :src) start (st :pos)))
  (def kind
    (cond
      (string/has-prefix? ":" text) :kwd
      (or (= text "true") (= text "false")) :bool
      (= text "nil") :nil
      (scan-number text) :num
      :sym))
  {:kind kind :value text :start [sl sc] :end [(st :line) (st :col)]})

(varfn read-form [st] nil)

(defn- read-seq [st close-byte kind]
  (def sl (st :line)) (def sc (st :col))
  (advance st)
  (def children @[])
  (var closed false)
  (while (< (st :pos) (st :len))
    (skip-ws-and-comments st)
    (when (>= (st :pos) (st :len)) (break))
    (def b (peek st))
    (cond
      (= b close-byte) (do (advance st) (set closed true) (break))
      (or (= b (chr ")")) (= b (chr "]")) (= b (chr "}")))
      (do
        (def el (st :line)) (def ec (st :col))
        (advance st)
        (add-err st el ec (st :line) (st :col)
                 (string "unexpected closing delimiter '" (string/from-bytes b) "'"))
        (break))
      (when-let [child (read-form st)]
        (array/push children child))))
  (unless closed
    (add-err st sl sc (st :line) (st :col)
             (string "unclosed delimiter, expected '" (string/from-bytes close-byte) "'")))
  @{:kind kind :children children :start [sl sc] :end [(st :line) (st :col)]})

(set read-form
  (fn [st]
    (skip-ws-and-comments st)
    (when (< (st :pos) (st :len))
      (def sl (st :line)) (def sc (st :col))
      (def b (peek st))
      (cond
        (= b (chr "(")) (read-seq st (chr ")") :list)
        (= b (chr "[")) (read-seq st (chr "]") :tuple)
        (= b (chr "{")) (read-seq st (chr "}") :struct)
        (= b (chr "\"")) (read-string st)
        (= b (chr "`")) (read-long-string st)
        (or (= b (chr ")")) (= b (chr "]")) (= b (chr "}")))
        (do
          (advance st)
          (add-err st sl sc (st :line) (st :col)
                   (string "unexpected closing delimiter '" (string/from-bytes b) "'"))
          nil)
        (= b (chr "@"))
        (let [next (peek st 1)]
          (cond
            (= next (chr "(")) (do (advance st) (put (read-seq st (chr ")") :array) :start [sl sc]))
            (= next (chr "[")) (do (advance st) (put (read-seq st (chr "]") :array) :start [sl sc]))
            (= next (chr "{")) (do (advance st) (put (read-seq st (chr "}") :table) :start [sl sc]))
            (= next (chr "\"")) (do (advance st) (-> (read-string st) (put :kind :buf) (put :start [sl sc])))
            (= next (chr "`")) (do (advance st) (-> (read-long-string st) (put :kind :buf) (put :start [sl sc])))
            (read-atom st)))
        (or (= b (chr "'")) (= b (chr "~")) (= b (chr ";")) (= b (chr "|")))
        (do
          (advance st)
          (def inner (read-form st))
          @{:kind :prefix :op (string/from-bytes b) :children (if inner @[inner] @[])
            :start [sl sc] :end (if inner (inner :end) [(st :line) (st :col)])})
        (read-atom st)))))

(defn parse-source
  "Parse Janet source text into {:forms @[...] :errors @[...]}."
  [src]
  (def st (make-state src))
  (def forms @[])
  (while (< (st :pos) (st :len))
    (skip-ws-and-comments st)
    (when (>= (st :pos) (st :len)) (break))
    (when-let [f (read-form st)]
      (array/push forms f)))
  {:forms forms :errors (st :errors)})

(defn pos-in-range? [line col start end]
  (def [sl sc] start) (def [el ec] end)
  (and (or (> line sl) (and (= line sl) (>= col sc)))
       (or (< line el) (and (= line el) (<= col ec)))))

(defn node-at
  "Return the innermost node containing (line, col), or nil."
  [forms line col]
  (var found nil)
  (defn walk [node]
    (when (pos-in-range? line col (node :start) (node :end))
      (set found node)
      (each c (get node :children @[])
        (walk c))))
  (each f forms (walk f))
  found)
