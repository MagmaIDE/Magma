# Core Janet stdlib introspection + context-aware Magma API index.

(def- special-forms
  {"def"       "Bind a constant value to a symbol or destructuring pattern."
   "var"       "Bind a mutable variable to a symbol or destructuring pattern."
   "fn"        "Create an anonymous function: (fn [args...] body...)."
   "do"        "Evaluate forms sequentially and return the last value."
   "quote"     "Return a form unevaluated."
   "if"        "Conditional branch: (if cond then &opt else)."
   "splice"    "Splice an indexed collection into the enclosing call or literal."
   "while"     "Loop while condition is truthy: (while cond body...)."
   "break"     "Break out of the innermost loop, returning an optional value."
   "set"       "Mutate a var or table/array slot: (set target val)."
   "quasiquote" "Template a form, evaluating unquoted subforms."
   "unquote"   "Evaluate a form inside a quasiquote."
   "upscope"   "Evaluate forms in the enclosing lexical scope."})

(defn- classify-binding [entry]
  (cond
    (get entry :macro) [:macro 14]
    (function? (get entry :value)) [:function 3]
    (cfunction? (get entry :value)) [:function 3]
    [:variable 6]))

(defn- first-line [text]
  (when (and text (> (length text) 0))
    (def idx (string/find "\n" text))
    (if idx (string/slice text 0 idx) text)))

(defn load-stdlib
  "Introspect Janet's root-env into a table of name -> symbol metadata."
  []
  (def syms @{})
  (eachp [name docstring] special-forms
    (put syms name {:name name :kind :keyword :comp-kind 14
                    :detail "special form" :doc docstring :source :stdlib}))
  (eachp [sym entry] root-env
    (when (and (symbol? sym) (table? entry))
      (def name (string sym))
      (def [kind comp-kind] (classify-binding entry))
      (def docstring (get entry :doc))
      (put syms name {:name name
                      :kind kind
                      :comp-kind comp-kind
                      :detail (or (first-line docstring) (string kind))
                      :doc docstring
                      :source :stdlib})))
  syms)

# ── Magma API loader ──────────────────────────────────────────────────────────
# Parses docs/api/janet-api.md headings of the form:
#   ### `(module/fn arg ...)` → return-type

(defn- parse-api-md [text]
  (def syms @{})
  (def lines (string/split "\n" text))
  (var cur nil)
  (var doc-buf @"")
  (defn flush []
    (when cur
      (put cur :doc (string/trim (string doc-buf)))
      (put syms (cur :name) cur)
      (set cur nil)
      (buffer/clear doc-buf)))
  (each line lines
    (cond
      (string/has-prefix? "### `(" line)
      (do
        (flush)
        (def close (string/find ")`" line))
        (when close
          (def sig (string/slice line 5 (+ close 1)))
          (def inner (string/slice line 6 close))
          (def sp (string/find " " inner))
          (def name (if sp (string/slice inner 0 sp) inner))
          (def ret (string/trim (string/slice line (+ close 2))))
          (set cur @{:name name
                     :kind :function
                     :comp-kind 3
                     :detail (if (> (length ret) 0) (string sig " " ret) sig)
                     :doc ""
                     :source :magma})))
      (or (string/has-prefix? "## " line) (string/has-prefix? "---" line))
      (flush)
      cur
      (do
        (when (> (length doc-buf) 0) (buffer/push-string doc-buf "\n"))
        (buffer/push-string doc-buf line))))
  (flush)
  syms)

(defn- file-exists? [path]
  (truthy? (try (os/stat path) ([_] nil))))

(defn- find-api-doc [root plugin-dir]
  (def candidates @[])
  (when root (array/push candidates (string root "/docs/api/janet-api.md")))
  (when plugin-dir
    # plugins/janet/lsp -> repo root is 3 levels up
    (array/push candidates (string plugin-dir "/../../../docs/api/janet-api.md"))
    (array/push candidates (string plugin-dir "/magma_api.jdn")))
  (find file-exists? candidates))

(defn load-magma-api
  "Load Magma C-API symbols from docs/api/janet-api.md or magma_api.jdn."
  [root plugin-dir]
  (if-let [path (find-api-doc root plugin-dir)]
    (try
      (let [raw (slurp path)]
        (if (string/has-suffix? ".jdn" path)
          (parse raw)
          (parse-api-md raw)))
      ([_] @{}))
    @{}))

(defn magma-workspace?
  "True when `root` or `file-path` looks like a Magma plugin, builtin, or config."
  [root file-path mode]
  (cond
    (= mode true) true
    (= mode false) false
    (or (and root (or (file-exists? (string root "/builtins/init.janet"))
                      (file-exists? (string root "/manifest.janet"))
                      (file-exists? (string root "/.magma"))))
        (and file-path (or (string/find "/plugins/" file-path)
                           (string/find "/builtins/" file-path)
                           (string/find "/.magma/" file-path)
                           (string/has-suffix? "manifest.janet" file-path))))))
