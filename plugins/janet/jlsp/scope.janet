# Lexical scope, destructuring, binding/reference, and import analyzer.

(def- param-markers
  {"&" true "&opt" true "&keys" true "&named" true "&args" true})

(def- def-heads
  {"def" :constant "def-" :constant "var" :variable "var-" :variable
   "defglobal" :constant "varglobal" :variable "defdyn" :variable})

(def- fn-def-heads
  {"defn" :function "defn-" :function "varfn" :function
   "defmacro" :macro "defmacro-" :macro})

(defn- make-ctx []
  @{:next-id 1 :bindings @[] :refs @[] :imports @[]})

(defn- new-scope [ctx parent]
  (def id (ctx :next-id))
  (put ctx :next-id (+ id 1))
  @{:id id :parent parent :names @{}})

(defn- bind! [ctx scope node kind &opt extra]
  (when (and node (= (node :kind) :sym))
    (def name (node :value))
    (unless (or (= name "_") (get param-markers name))
      (def b (merge @{:name name :kind kind :start (node :start) :end (node :end)
                      :scope-id (scope :id) :used false}
                    (or extra @{})))
      (put (scope :names) name b)
      (array/push (ctx :bindings) b)
      b)))

(defn- lookup [scope name]
  (var s scope)
  (var found nil)
  (while s
    (when-let [b (get (s :names) name)]
      (set found b)
      (break))
    (set s (s :parent)))
  found)

(defn- bind-pattern! [ctx scope node kind]
  (when node
    (def k (node :kind))
    (cond
      (= k :sym) (bind! ctx scope node kind)
      (or (= k :tuple) (= k :array))
      (each c (get node :children @[]) (bind-pattern! ctx scope c kind))
      (or (= k :struct) (= k :table))
      (let [ch (get node :children @[])]
        (var i 0)
        (while (< (+ i 1) (length ch))
          (bind-pattern! ctx scope (in ch (+ i 1)) kind)
          (+= i 2))))))

(defn- record-import! [ctx form ch use?]
  (when (>= (length ch) 2)
    (def spec-node (in ch 1))
    (def spec (when (or (= (spec-node :kind) :sym) (= (spec-node :kind) :str))
                (spec-node :value)))
    (when spec
      (def entry @{:spec spec :use? use? :as nil :prefix nil
                   :only nil :except nil :start (spec-node :start) :end (spec-node :end)})
      (var i 2)
      (while (< (+ i 1) (length ch))
        (def k (in ch i))
        (def v (in ch (+ i 1)))
        (when (= (k :kind) :kwd)
          (case (k :value)
            ":as" (when (or (= (v :kind) :sym) (= (v :kind) :str)) (put entry :as (v :value)))
            ":prefix" (when (= (v :kind) :str) (put entry :prefix (v :value)))
            ":only" (put entry :only (map |($ :value) (filter |(= ($ :kind) :sym) (get v :children @[]))))
            ":except" (put entry :except (map |($ :value) (filter |(= ($ :kind) :sym) (get v :children @[]))))))
        (+= i 2))
      (array/push (ctx :imports) entry))))

(varfn walk-node [ctx scope node] nil)

(defn- walk-pair-bindings [ctx scope pairs-node body-nodes]
  (def inner (new-scope ctx scope))
  (def ch (get pairs-node :children @[]))
  (var i 0)
  (while (< (+ i 1) (length ch))
    (walk-node ctx inner (in ch (+ i 1)))
    (bind-pattern! ctx inner (in ch i) :local)
    (+= i 2))
  (each b body-nodes (walk-node ctx inner b)))

(defn- walk-fn-def [ctx scope ch head-name]
  (bind! ctx scope (get ch 1) (get fn-def-heads head-name)
         {:top-level true :private (string/has-suffix? "-" head-name)})
  (def inner (new-scope ctx scope))
  (var params-bound false)
  (for i 2 (length ch)
    (def c (in ch i))
    (cond
      (and (not params-bound) (or (= (c :kind) :str) (= (c :kind) :kwd))) nil
      (and (not params-bound) (or (= (c :kind) :tuple) (= (c :kind) :array)))
      (do (bind-pattern! ctx inner c :param) (set params-bound true))
      (walk-node ctx inner c))))

(defn- walk-fn [ctx scope ch]
  (def inner (new-scope ctx scope))
  (var i 1)
  (when (and (< i (length ch)) (= ((in ch i) :kind) :sym))
    (bind! ctx inner (in ch i) :local) (++ i))
  (when (and (< i (length ch)) (or (= ((in ch i) :kind) :tuple) (= ((in ch i) :kind) :array)))
    (bind-pattern! ctx inner (in ch i) :param) (++ i))
  (for j i (length ch) (walk-node ctx inner (in ch j))))

(defn- walk-loop [ctx scope ch]
  (def inner (new-scope ctx scope))
  (when (>= (length ch) 2)
    (def hdr (get (in ch 1) :children @[]))
    (var i 0)
    (while (< i (length hdr))
      (def cur (in hdr i))
      (cond
        (and (< (+ i 2) (length hdr)) (= ((in hdr (+ i 1)) :kind) :kwd))
        (do
          (walk-node ctx inner (in hdr (+ i 2)))
          (bind-pattern! ctx inner cur :local)
          (+= i 3))
        (and (= (cur :kind) :kwd) (= (cur :value) ":let") (< (+ i 1) (length hdr)))
        (do
          (walk-pair-bindings ctx inner (in hdr (+ i 1)) @[])
          (+= i 2))
        (do (walk-node ctx inner cur) (++ i)))))
  (for i 2 (length ch) (walk-node ctx inner (in ch i))))

(defn- walk-list [ctx scope node]
  (def ch (get node :children @[]))
  (when (> (length ch) 0)
    (def hval (when (= ((in ch 0) :kind) :sym) ((in ch 0) :value)))
    (cond
      (or (= hval "quote") (= hval "quasiquote")) nil
      (= hval "import") (record-import! ctx node ch false)
      (= hval "use") (record-import! ctx node ch true)
      (get fn-def-heads hval) (walk-fn-def ctx scope ch hval)
      (get def-heads hval)
      (do (for i 2 (length ch) (walk-node ctx scope (in ch i)))
          (when (>= (length ch) 2) (bind-pattern! ctx scope (in ch 1) (get def-heads hval))))
      (= hval "fn") (walk-fn ctx scope ch)
      (or (= hval "let") (= hval "if-let") (= hval "when-let")
          (= hval "with") (= hval "if-with") (= hval "when-with") (= hval "with-syms"))
      (when (>= (length ch) 2) (walk-pair-bindings ctx scope (in ch 1) (array/slice ch 2)))
      (or (= hval "each") (= hval "eachp") (= hval "eachk"))
      (when (>= (length ch) 3)
        (walk-node ctx scope (in ch 2))
        (def inner (new-scope ctx scope))
        (bind-pattern! ctx inner (in ch 1) :local)
        (for i 3 (length ch) (walk-node ctx inner (in ch i))))
      (or (= hval "for") (= hval "forv"))
      (when (>= (length ch) 4)
        (walk-node ctx scope (in ch 2)) (walk-node ctx scope (in ch 3))
        (def inner (new-scope ctx scope))
        (bind-pattern! ctx inner (in ch 1) :local)
        (for i 4 (length ch) (walk-node ctx inner (in ch i))))
      (= hval "loop") (walk-loop ctx scope ch)
      (= hval "try")
      (when (>= (length ch) 3)
        (walk-node ctx scope (in ch 1))
        (def catch-ch (get (in ch 2) :children @[]))
        (when (>= (length catch-ch) 1)
          (def inner (new-scope ctx scope))
          (bind-pattern! ctx inner (in catch-ch 0) :local)
          (for i 1 (length catch-ch) (walk-node ctx inner (in catch-ch i)))))
      (each c ch (walk-node ctx scope c)))))

(set walk-node
  (fn [ctx scope node]
    (when node
      (case (node :kind)
        :sym
        (let [name (node :value)
              target (lookup scope name)]
          (when target (put target :used true))
          (array/push (ctx :refs)
                      @{:name name :start (node :start) :end (node :end) :target target}))
        :list (walk-list ctx scope node)
        :prefix (unless (or (= (node :op) "'") (= (node :op) "~"))
                  (def inner (if (= (node :op) "|") (new-scope ctx scope) scope))
                  (each c (get node :children @[]) (walk-node ctx inner c)))
        (each c (get node :children @[]) (walk-node ctx scope c))))))

(defn analyze
  "Analyze lexical scopes, bindings, references, and imports for CST `forms`."
  [forms]
  (def ctx (make-ctx))
  (def root (new-scope ctx nil))
  # Pre-register top-level defs so forward references within the file resolve.
  (each f forms
    (when (= (f :kind) :list)
      (def ch (get f :children @[]))
      (when (>= (length ch) 2)
        (def hval (when (= ((in ch 0) :kind) :sym) ((in ch 0) :value)))
        (when (or (get fn-def-heads hval) (get def-heads hval))
          (def priv (string/has-suffix? "-" hval))
          (def kind (or (get fn-def-heads hval) (get def-heads hval)))
          (when (= ((in ch 1) :kind) :sym)
            (bind! ctx root (in ch 1) kind {:top-level true :private priv}))))))
  (each f forms (walk-node ctx root f))
  {:bindings (ctx :bindings) :refs (ctx :refs) :imports (ctx :imports)})
