# Top-level definition extraction from CST forms.

# LSP SymbolKind numbers: Function=12, Variable=13, Constant=14, Macro/Struct=23
(def- def-forms
  {"defn"      {:kind :function :lsp-kind 12 :comp-kind 3 :private false :has-params true}
   "defn-"     {:kind :function :lsp-kind 12 :comp-kind 3 :private true  :has-params true}
   "varfn"     {:kind :function :lsp-kind 12 :comp-kind 3 :private false :has-params true}
   "defmacro"  {:kind :macro    :lsp-kind 12 :comp-kind 14 :private false :has-params true}
   "defmacro-" {:kind :macro    :lsp-kind 12 :comp-kind 14 :private true  :has-params true}
   "def"       {:kind :constant :lsp-kind 14 :comp-kind 21 :private false :has-params false}
   "def-"      {:kind :constant :lsp-kind 14 :comp-kind 21 :private true  :has-params false}
   "var"       {:kind :variable :lsp-kind 13 :comp-kind 6  :private false :has-params false}
   "var-"      {:kind :variable :lsp-kind 13 :comp-kind 6  :private true  :has-params false}
   "defglobal" {:kind :constant :lsp-kind 14 :comp-kind 21 :private false :has-params false}
   "varglobal" {:kind :variable :lsp-kind 13 :comp-kind 6  :private false :has-params false}
   "defdyn"    {:kind :variable :lsp-kind 13 :comp-kind 6  :private false :has-params false}})

(defn- format-params [node]
  (when (and node (or (= (node :kind) :tuple) (= (node :kind) :array)))
    (def parts (map (fn [c]
                      (cond
                        (get c :value) (string (c :value))
                        (= (c :kind) :tuple) "[...]"
                        (= (c :kind) :struct) "{...}"
                        "_"))
                    (get node :children @[])))
    (string "[" (string/join parts " ") "]")))

(defn- extract-meta [children has-params]
  (var docstring nil)
  (var params nil)
  (var i 2)
  (def n (length children))
  (while (< i n)
    (def c (in children i))
    (cond
      (and (= (c :kind) :str) (nil? docstring) (nil? params) (< (+ i 1) n))
      (set docstring (c :value))
      (= (c :kind) :kwd) nil
      (and has-params (nil? params) (or (= (c :kind) :tuple) (= (c :kind) :array)))
      (do (set params (format-params c)) (break))
      (break))
    (++ i))
  [docstring params])

(defn extract-defs
  "Extract top-level definitions from parsed CST `forms`."
  [forms]
  (def out @[])
  (each form forms
    (when (= (form :kind) :list)
      (def ch (get form :children @[]))
      (when (>= (length ch) 2)
        (def head (in ch 0))
        (def name-node (in ch 1))
        (when (and (= (head :kind) :sym)
                   (or (= (name-node :kind) :sym) (= (name-node :kind) :kwd)))
          (when-let [info (get def-forms (head :value))]
            (def [docstring params] (extract-meta ch (info :has-params)))
            (def name (name-node :value))
            (def inner-params (when params (string/slice params 1 -2)))
            (def detail (cond
                          (and inner-params (> (length inner-params) 0))
                          (string "(" name " " inner-params ")")
                          params (string "(" name ")")
                          (head :value)))
            (array/push out
                        {:name name
                         :form (head :value)
                         :kind (info :kind)
                         :lsp-kind (info :lsp-kind)
                         :comp-kind (info :comp-kind)
                         :private (info :private)
                         :doc docstring
                         :params params
                         :detail detail
                         :start (form :start)
                         :end (form :end)
                         :name-start (name-node :start)
                         :name-end (name-node :end)}))))))
  out)

(defn find-def
  "Return the definition matching `name` in `defs`, or nil."
  [defs name]
  (find |(= ($ :name) name) defs))
