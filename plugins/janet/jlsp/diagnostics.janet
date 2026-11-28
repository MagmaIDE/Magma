# Static diagnostics: syntax errors, unused bindings, and undefined symbols.

(def- short-fn-syms
  {"$" true "$&" true "$0" true "$1" true "$2" true "$3" true
   "$4" true "$5" true "$6" true "$7" true "$8" true "$9" true})

(defn- ignored-name? [name]
  (or (string/has-prefix? "_" name) (get short-fn-syms name)))

(defn- make-diag [start end severity message &opt tags]
  (def d @{:line (in start 0) :col (in start 1)
           :end-line (in end 0) :end-col (in end 1)
           :severity severity :message message})
  (when tags (put d :tags tags))
  d)

(defn- collect-magma-builtins [ws]
  (def out @{})
  (eachp [path finfo] (ws :files)
    (when (string/find "/builtins/" path)
      (each d (finfo :defs)
        (unless (d :private)
          (put out (d :name) d)))))
  out)

(defn compute
  "Compute diagnostics for `document` using syntax errors, scope, imports, stdlib, and Magma API."
  [srv document]
  (def out (array/slice (document :errors)))
  (def analysis (document :analysis))
  (def imports (document :imported))
  (def magma? (document :magma?))
  (def magma-builtins (when magma? (collect-magma-builtins (srv :workspace))))

  # 1. Unused local and private top-level bindings.
  (each b (analysis :bindings)
    (unless (or (b :used) (ignored-name? (b :name)))
      (cond
        (and (b :top-level) (b :private))
        (array/push out
                    (make-diag (b :start) (b :end) 2
                               (string "unused private definition '" (b :name) "'")
                               @[1]))
        (not (b :top-level))
        (array/push out
                    (make-diag (b :start) (b :end) 4
                               (string "unused local '" (b :name) "'")
                               @[1])))))

  # 2. Undefined symbol warnings (skip dotted/special/macro-injected names).
  (each r (analysis :refs)
    (def name (r :name))
    (unless (or (r :target)
                (ignored-name? name)
                (get (srv :stdlib) name)
                (get imports name)
                (and magma? (or (get (srv :magma-api) name)
                                (get magma-builtins name))))
      (array/push out
                  (make-diag (r :start) (r :end) 2
                             (string "undefined symbol '" name "'")))))
  out)
