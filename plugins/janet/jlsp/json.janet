# Minimal RFC 8259 JSON encoder and decoder (zero external dependencies).

(defn- escape-str [s buf]
  (buffer/push-byte buf (chr "\""))
  (each b s
    (case b
      (chr "\"") (buffer/push-string buf "\\\"")
      (chr "\\") (buffer/push-string buf "\\\\")
      8  (buffer/push-string buf "\\b")
      12 (buffer/push-string buf "\\f")
      10 (buffer/push-string buf "\\n")
      13 (buffer/push-string buf "\\r")
      9  (buffer/push-string buf "\\t")
      (if (< b 32)
        (buffer/push-string buf (string/format "\\u%04x" b))
        (buffer/push-byte buf b))))
  (buffer/push-byte buf (chr "\"")))

(defn- encode-into [val buf]
  (case (type val)
    :nil (buffer/push-string buf "null")
    :boolean (buffer/push-string buf (if val "true" "false"))
    :number (if (and (= val val) (not= val math/inf) (not= val math/-inf))
              (buffer/push-string buf (string val))
              (buffer/push-string buf "null"))
    :string (escape-str val buf)
    :buffer (escape-str (string val) buf)
    :keyword (if (= val :null)
               (buffer/push-string buf "null")
               (escape-str (string val) buf))
    :symbol (escape-str (string val) buf)
    :array (do
             (buffer/push-byte buf (chr "["))
             (for i 0 (length val)
               (when (> i 0) (buffer/push-byte buf (chr ",")))
               (encode-into (in val i) buf))
             (buffer/push-byte buf (chr "]")))
    :tuple (do
             (buffer/push-byte buf (chr "["))
             (for i 0 (length val)
               (when (> i 0) (buffer/push-byte buf (chr ",")))
               (encode-into (in val i) buf))
             (buffer/push-byte buf (chr "]")))
    :table (do
             (buffer/push-byte buf (chr "{"))
             (var first true)
             (eachp [k v] val
               (unless first (buffer/push-byte buf (chr ",")))
               (set first false)
               (escape-str (string k) buf)
               (buffer/push-byte buf (chr ":"))
               (encode-into v buf))
             (buffer/push-byte buf (chr "}")))
    :struct (do
              (buffer/push-byte buf (chr "{"))
              (var first true)
              (eachp [k v] val
                (unless first (buffer/push-byte buf (chr ",")))
                (set first false)
                (escape-str (string k) buf)
                (buffer/push-byte buf (chr ":"))
                (encode-into v buf))
              (buffer/push-byte buf (chr "}")))
    (errorf "json/encode: unsupported type %v" (type val))))

(defn encode
  "Encode a Janet value as a JSON string."
  [val]
  (def buf @"")
  (encode-into val buf)
  (string buf))

(defn- codepoint->utf8 [cp]
  (cond
    (< cp 0x80) (string/from-bytes cp)
    (< cp 0x800) (string/from-bytes
                   (bor 0xC0 (brshift cp 6))
                   (bor 0x80 (band cp 0x3F)))
    (< cp 0x10000) (string/from-bytes
                     (bor 0xE0 (brshift cp 12))
                     (bor 0x80 (band (brshift cp 6) 0x3F))
                     (bor 0x80 (band cp 0x3F)))
    (string/from-bytes
      (bor 0xF0 (brshift cp 18))
      (bor 0x80 (band (brshift cp 12) 0x3F))
      (bor 0x80 (band (brshift cp 6) 0x3F))
      (bor 0x80 (band cp 0x3F)))))

(defn- unescape-unicode [hex]
  (codepoint->utf8 (scan-number (string "0x" hex))))

(defn- unescape-surrogate [hi lo]
  (def h (scan-number (string "0x" hi)))
  (def l (scan-number (string "0x" lo)))
  (codepoint->utf8 (+ 0x10000 (blshift (- h 0xD800) 10) (- l 0xDC00))))

(def- json-grammar
  (peg/compile
    ~{:ws (any (set " \t\r\n"))
      :hex (range "09" "af" "AF")
      :u4 (<- (* :hex :hex :hex :hex))
      :surrogate (/ (* "\\u" (<- (* (set "dD") (set "89abAB") :hex :hex))
                       "\\u" (<- (* (set "dD") (set "cdefCDEF") :hex :hex)))
                    ,unescape-surrogate)
      :esc (+ :surrogate
              (/ (* "\\u" :u4) ,unescape-unicode)
              (* "\\" (/ (<- (set "\"\\/bfnrt"))
                         ,{"\"" "\"" "\\" "\\" "/" "/" "b" "\b"
                           "f" "\f" "n" "\n" "r" "\r" "t" "\t"})))
      :str (* "\"" (% (any (+ :esc (<- (some (if-not (set "\"\\") 1)))))) "\"")
      :num (/ (<- (* (? "-")
                     (+ "0" (* (range "19") (any :d)))
                     (? (* "." (some :d)))
                     (? (* (set "eE") (? (set "+-")) (some :d)))))
              ,scan-number)
      :arr (/ (* "[" :ws (? (* :val (any (* :ws "," :ws :val)))) :ws "]")
              ,(fn [& items] (array ;items)))
      :pair (* :str :ws ":" :ws :val)
      :obj (/ (* "{" :ws (? (* :pair (any (* :ws "," :ws :pair)))) :ws "}")
              ,(fn [& kvs] (table ;kvs)))
      :val (+ :obj
              :arr
              :str
              :num
              (/ "true" ,true)
              (/ "false" ,false)
              (/ "null" ,nil))
      :main (* :ws :val :ws -1)}))

(defn decode
  "Decode a JSON string into Janet values (tables, arrays, strings, numbers, bools, nil)."
  [text]
  (def res (peg/match json-grammar text))
  (unless res (error "json/decode: invalid JSON"))
  (in res 0))
