# Whole-workspace pure-Janet Stub Index (JetBrains-style).
#
# Extracts function signatures, parameter lists, return types, type definitions,
# and preceding doc comments across the active project so hover cards and inlay
# hints (return-type propagation + call-site parameter names) work across files
# with zero external LSPs.

(var *stub-index* @{})
(var *stub-indexed-roots* @{})

(defn- ident-prefix [s]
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

(defn- strip-doc-prefix [line]
  (def t (string/trim line))
  (cond
    (string/has-prefix? "///" t) (string/trim (string/slice t 3))
    (string/has-prefix? "//!" t) (string/trim (string/slice t 3))
    (string/has-prefix? "* " t) (string/trim (string/slice t 2))
    (string/has-prefix? "/**" t) (string/trim (string/slice t 3))
    (string/has-prefix? ";;" t) (string/trim (string/slice t 2))
    (string/has-prefix? "#" t) (string/trim (string/slice t 1))
    nil))

(defn- find-matching-paren [s open-idx]
  (var depth 0)
  (var res nil)
  (for i open-idx (length s)
    (def b (in s i))
    (cond
      (= b 40) (++ depth)
      (= b 41) (do (-- depth) (when (= depth 0) (set res i) (break)))))
  res)

(defn- split-top-level [s]
  (def parts @[])
  (var depth 0)
  (var start 0)
  (for i 0 (length s)
    (def b (in s i))
    (cond
      (or (= b 40) (= b 91) (= b 123) (= b 60)) (++ depth)
      (or (= b 41) (= b 93) (= b 125) (= b 62)) (set depth (max 0 (- depth 1)))
      (and (= b 44) (= depth 0))
      (do (array/push parts (string/trim (string/slice s start i)))
          (set start (+ i 1)))))
  (def tail (string/trim (string/slice s start)))
  (when (> (length tail) 0) (array/push parts tail))
  parts)

(defn- parse-params [header]
  (def out @[])
  (when-let [open (string/find "(" header)
             close (find-matching-paren header open)]
    (def inside (string/trim (string/slice header (+ open 1) close)))
    (each raw (split-top-level inside)
      (def t (string/trim raw))
      (unless (or (empty? t)
                  (= t "self") (= t "&self") (= t "&mut self")
                  (string/has-prefix? "self:" t))
        (def clean (if (string/has-prefix? "mut " t) (string/trim (string/slice t 4)) t))
        (if-let [colon (string/find ":" clean)]
          (let [pname (string/trim (string/slice clean 0 colon))
                ptype (string/trim (string/slice clean (+ colon 1)))]
            (when (> (length pname) 0) (array/push out [pname ptype])))
          (when-let [pname (ident-prefix clean)]
            (array/push out [pname ""]))))))
  out)

(defn- parse-return-type [header]
  (when-let [open (string/find "(" header)
             close (find-matching-paren header open)]
    (var tail (string/trim (string/slice header (+ close 1))))
    (when-let [brace (string/find "{" tail)]
      (set tail (string/trim (string/slice tail 0 brace))))
    (when-let [wh (string/find " where" tail)]
      (set tail (string/trim (string/slice tail 0 wh))))
    (when (string/has-suffix? ";" tail)
      (set tail (string/trim (string/slice tail 0 (- (length tail) 1)))))
    (cond
      (string/has-prefix? "->" tail)
      (let [r (string/trim (string/slice tail 2))]
        (when (> (length r) 0) r))
      (string/has-prefix? ":" tail)
      (let [r (string/trim (string/slice tail 1))]
        (when (> (length r) 0) r))
      nil)))

(def- fn-prefixes
  ["pub(crate) async fn " "pub(super) async fn " "pub async fn " "async fn "
   "pub(crate) unsafe fn " "pub unsafe fn " "unsafe fn "
   "pub(crate) const fn " "pub const fn " "const fn "
   "pub(crate) fn " "pub(super) fn " "pub fn " "fn "
   "export async function " "export function " "async function " "function "
   "async def " "def " "func " "suspend fun " "fun "])

(def- type-prefixes
  [["pub(crate) struct " "struct"] ["pub struct " "struct"] ["struct " "struct"]
   ["pub(crate) enum " "enum"] ["pub enum " "enum"] ["enum " "enum"]
   ["pub(crate) trait " "interface"] ["pub trait " "interface"] ["trait " "interface"]
   ["export interface " "interface"] ["interface " "interface"]
   ["export class " "class"] ["public class " "class"] ["class " "class"]
   ["pub type " "type"] ["type " "type"]])

(defn- clean-header [line]
  (var h (string/trim line))
  (when-let [b (string/find "{" h)]
    (set h (string/trim (string/slice h 0 b))))
  h)

(defn stubs/index-text
  "Parse signatures, parameters, return types, and doc comments from `text` into `*stub-index*`."
  [lang path text]
  (var lang-tbl (get *stub-index* lang))
  (unless lang-tbl
    (set lang-tbl @{})
    (put *stub-index* lang lang-tbl))
  (def lines (string/split "\n" text))
  (def doc-buf @[])
  (var count 0)
  (for i 0 (length lines)
    (def raw (in lines i))
    (def trimmed (string/trim raw))
    (def doc-line (strip-doc-prefix trimmed))
    (cond
      doc-line
      (unless (or (= doc-line "*/") (= doc-line "/"))
        (array/push doc-buf doc-line))

      (or (empty? trimmed) (string/has-prefix? "#[" trimmed) (string/has-prefix? "@" trimmed))
      nil

      (do
        (var matched nil)
        (each pref fn-prefixes
          (when (string/has-prefix? pref trimmed)
            (def rest (string/slice trimmed (length pref)))
            (when-let [name (ident-prefix rest)]
              (def header (clean-header trimmed))
              (set matched {:name name :kind "function" :file path :line (+ i 1)
                            :signature header
                            :params (parse-params header)
                            :return-type (parse-return-type header)
                            :doc (if (> (length doc-buf) 0) (string/join doc-buf "\n") nil)}))
            (break)))
        (unless matched
          (each [pref kind] type-prefixes
            (when (string/has-prefix? pref trimmed)
              (def rest (string/slice trimmed (length pref)))
              (when-let [name (ident-prefix rest)]
                (set matched {:name name :kind kind :file path :line (+ i 1)
                              :signature (clean-header trimmed)
                              :params @[] :return-type nil
                              :doc (if (> (length doc-buf) 0) (string/join doc-buf "\n") nil)}))
              (break))))
        (when matched
          (put lang-tbl (get matched :name) matched)
          (++ count))
        (array/clear doc-buf))))
  count)

(defn stubs/lookup
  "Look up a stub entry {:name :kind :file :line :signature :params :return-type :doc} for `lang`."
  [lang name]
  (when-let [tbl (get *stub-index* lang)]
    (get tbl name)))

(defn stubs/index-workspace
  "Index up to 200 project files matching `lang` from `(project/files)` once per root."
  [lang]
  (def root (or (try (project/root) ([_] "")) ""))
  (def key (string lang "::" root))
  (when (and (> (length root) 0) (not (get *stub-indexed-roots* key)))
    (put *stub-indexed-roots* key true)
    (def files (or (try (project/files) ([_] @[])) @[]))
    (def lfp (get-in (curenv) ['language-for-path :value]))
    (var n 0)
    (each rel files
      (when (>= n 200) (break))
      (when (and lfp (= (lfp rel) lang))
        (def full (if (string/has-prefix? "/" rel) rel (string root "/" rel)))
        (when-let [txt (try (slurp full) ([_] nil))]
          (stubs/index-text lang rel txt)
          (++ n))))))
