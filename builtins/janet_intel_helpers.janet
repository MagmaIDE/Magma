# Shared pure-Janet JetBrains-style intelligence helpers.
#
# Provides reusable AST/text symbol, reference, and dependency extraction,
# context-aware completions, AST-aware hover, quick-fix inspections, and
# cursor intentions so language plugins stay concise and dependency-free.

(defn janet-intel/extract-ident [s]
  (var end 0)
  (while (< end (length s))
    (def b (in s end))
    (if (or (and (>= b 65) (<= b 90))
            (and (>= b 97) (<= b 122))
            (and (>= b 48) (<= b 57))
            (= b 95) (= b 45))
      (++ end)
      (break)))
  (when (> end 0) (string/slice s 0 end)))

(defn- extract-dep-token [rest]
  (def s (string/trim rest))
  (var start 0)
  (when (and (> (length s) 0) (or (= (in s 0) 34) (= (in s 0) 39) (= (in s 0) 60)))
    (set start 1))
  (var end start)
  (while (< end (length s))
    (def b (in s end))
    (if (or (= b 34) (= b 39) (= b 62) (= b 59) (= b 32) (= b 9) (= b 40) (= b 41) (= b 123))
      (break)
      (++ end)))
  (when (> end start) (string/slice s start end)))

(defn janet-intel/analyze-text
  "Extract {:symbols :references :dependencies} for `lang` from `text`,
   combining Tree-sitter queries (when loaded) with pure-Janet rules."
  [lang _buf path text rules import-prefixes &opt ts-query]
  (def symbols @[])
  (def seen-syms @{})
  (def deps @[])
  (def seen-deps @{})
  (def lines (string/split "\n" text))

  (when (and ts-query (ts/has-language lang))
    (when-let [caps (ts/query-text lang text ts-query)]
      (each cap caps
        (def start (in cap 0))
        (def end (in cap 1))
        (def kind (in cap 2))
        (when (and (< start end) (<= end (length text)))
          (def name (string/slice text start end))
          (unless (get seen-syms name)
            (put seen-syms name true)
            (def prefix-text (string/slice text 0 start))
            (def line (length (string/split "\n" prefix-text)))
            (array/push symbols [name kind line 0 name]))))))

  (for i 0 (length lines)
    (def raw (in lines i))
    (def trimmed (string/trim raw))
    (each [pref kind] rules
      (when (string/has-prefix? pref trimmed)
        (def rest (string/slice trimmed (length pref)))
        (when-let [name (janet-intel/extract-ident rest)]
          (unless (get seen-syms name)
            (put seen-syms name true)
            (array/push symbols [name kind (+ i 1) (or (string/find name raw) 0) trimmed])))
        (break)))
    (each ipref (or import-prefixes @[])
      (when (string/has-prefix? ipref trimmed)
        (when-let [dep (extract-dep-token (string/slice trimmed (length ipref)))]
          (unless (get seen-deps dep)
            (put seen-deps dep true)
            (array/push deps dep)))
        (break))))

  (def refs @[])
  (when (> (length symbols) 0)
    (for i 0 (length lines)
      (def raw (in lines i))
      (each sym symbols
        (def name (in sym 0))
        (def def-line (in sym 2))
        (when (and (not= (+ i 1) def-line) (> (length name) 2))
          (when-let [col (string/find name raw)]
            (array/push refs [name (+ i 1) col]))))))

  {:symbols symbols :references refs :dependencies deps})

(defn janet-intel/context-completions
  "Build a context-aware `:completions` callback using `ts/node-at`,
   `stdlib` entries, and buffer-local symbols."
  [lang stdlib]
  (fn [ctx]
    (def buf (get ctx :buffer-id))
    (def prefix (string/ascii-lower (or (get ctx :prefix) "")))
    (def node (when buf
                (def off (or (try (buffer/cursor buf) ([_] 0)) 0))
                (ts/node-at buf off)))
    (def nkind (when node (get node :kind "")))
    (if (or (= nkind "comment") (= nkind "line_comment") (= nkind "block_comment"))
      @[]
      (do
        (def out @[])
        (each item (or stdlib @[])
          (def lbl (if (dictionary? item) (get item :label) item))
          (when (or (empty? prefix) (string/has-prefix? prefix (string/ascii-lower lbl)))
            (array/push out (if (dictionary? item)
                              item
                              {:label lbl :kind "function" :detail lang :insert lbl}))))
        out))))

(defn janet-intel/hover-with-ast
  "Build an AST-aware `:hover` callback showing symbol definitions and node kind."
  [_lang]
  (fn [word buf]
    (def out @[])
    (each d (semantic/definitions word)
      (array/push out ["signature" (string (in d 1) " " (in d 0) " (" (in d 2) ":" (in d 3) ")")])
      (break))
    (when buf
      (def off (or (try (buffer/cursor buf) ([_] 0)) 0))
      (when-let [node (ts/node-at buf off)]
        (array/push out ["detail" (string "AST: " (get node :kind "")
                                          (if-let [pk (get node :parent-kind)]
                                            (string " in " pk) ""))])))
    out))

(defn janet-intel/trailing-ws-inspection
  "Inspection flagging trailing whitespace with a one-click quick-fix."
  [lang]
  {:id (string lang ".trailing-ws")
   :severity "info"
   :check (fn [buf _ _]
            (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
            (def out @[])
            (for i 0 (length lines)
              (def ln (in lines i))
              (def trimmed (string/trimr ln))
              (when (< (length trimmed) (length ln))
                (array/push out [(+ i 1) (length trimmed) (+ i 1) (length ln)
                                 "Trailing whitespace" "Trim trailing whitespace"])))
            out)
   :fix (fn [buf _finding]
          (def text (buffer/slice buf 0 (buffer/len buf)))
          (def cleaned (janet-format/clean text))
          (unless (= cleaned text)
            (buffer/delete buf 0 (buffer/len buf))
            (buffer/insert buf 0 cleaned)))})

(defn janet-intel/flip-eq-intention
  "Cursor intention flipping `==` and `!=` on the current line."
  [lang]
  {:id (string lang ".flip-equality")
   :title "Flip == / !="
   :kind "refactor"
   :when (fn [buf off]
           (def line-idx (or (try (buffer/line-of buf off) ([_] 0)) 0))
           (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
           (def ln (get lines line-idx ""))
           (or (not (nil? (string/find "==" ln))) (not (nil? (string/find "!=" ln)))))
   :apply (fn [buf off]
            (def line-idx (or (try (buffer/line-of buf off) ([_] 0)) 0))
            (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
            (def ln (get lines line-idx ""))
            (def next-ln (if (string/find "==" ln)
                           (string/replace "==" "!=" ln)
                           (string/replace "!=" "==" ln)))
            (put lines line-idx next-ln)
            (def updated (string/join lines "\n"))
            (buffer/delete buf 0 (buffer/len buf))
            (buffer/insert buf 0 updated))})

(defn janet-intel/doc-comment-intention
  "Cursor intention inserting a doc comment above the current line."
  [lang prefix]
  {:id (string lang ".add-doc-comment")
   :title "Add doc comment"
   :kind "refactor"
   :when (fn [buf off]
           (def line-idx (or (try (buffer/line-of buf off) ([_] 0)) 0))
           (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
           (> (length (string/trim (get lines line-idx ""))) 0))
   :apply (fn [buf off]
            (def line-idx (or (try (buffer/line-of buf off) ([_] 0)) 0))
            (when-let [start (buffer/line-start-offset buf line-idx)]
              (buffer/insert buf start (string prefix " TODO: document\n"))))})
