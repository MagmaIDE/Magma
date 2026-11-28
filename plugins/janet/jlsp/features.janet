# LSP feature handlers: hover, definition, references, signatureHelp, symbols, completion.

(import ./rpc)
(import ./reader)
(import ./symbols)
(import ./workspace)

(defn lsp-range [start end]
  @{"start" @{"line" (in start 0) "character" (in start 1)}
    "end"   @{"line" (in end 0)   "character" (in end 1)}})

(defn- format-hover [entry]
  (def header (string "```janet\n" (or (entry :detail) (entry :name)) "\n```"))
  (def docstring (get entry :doc))
  (if (and docstring (> (length docstring) 0))
    (string header "\n\n" docstring)
    header))

(defn- find-ref-at [document line col]
  (find |(reader/pos-in-range? line col ($ :start) ($ :end))
        ((document :analysis) :refs)))

(defn- find-binding-at [document line col]
  (find |(reader/pos-in-range? line col ($ :start) ($ :end))
        ((document :analysis) :bindings)))

(defn- find-import-at [document line col]
  (find |(reader/pos-in-range? line col ($ :start) ($ :end))
        ((document :analysis) :imports)))

(defn- lookup-symbol [srv document name &opt ref]
  (def target (when ref (ref :target)))
  (cond
    (and target (not (target :top-level)))
    {:name (target :name) :detail (string (target :kind) " " (target :name)) :doc nil}
    (symbols/find-def (document :defs) name)
    (symbols/find-def (document :defs) name)
    (get (document :imported) name)
    (get (document :imported) name)
    (and (document :magma?) (get (srv :magma-api) name))
    (get (srv :magma-api) name)
    (get (srv :stdlib) name)))

(defn handle-hover [srv id params]
  (def uri (get-in params ["textDocument" "uri"]))
  (def pos (get params "position"))
  (def document (get (srv :docs) uri))
  (def line (get pos "line" 0)) (def col (get pos "character" 0))
  (def node (when (and document pos) (reader/node-at (document :forms) line col)))
  (def ref (when (and document pos) (find-ref-at document line col)))
  (def entry (when (and node (= (node :kind) :sym))
               (lookup-symbol srv document (node :value) ref)))
  (if entry
    (rpc/send-response
      id
      @{"contents" @{"kind" "markdown" "value" (format-hover entry)}
        "range" (lsp-range (node :start) (node :end))})
    (rpc/send-response id nil)))

(defn handle-definition [srv id params]
  (def uri (get-in params ["textDocument" "uri"]))
  (def pos (get params "position"))
  (def document (get (srv :docs) uri))
  (def line (get pos "line" 0)) (def col (get pos "character" 0))
  (var result nil)
  (when (and document pos)
    (if-let [imp (find-import-at document line col)]
      (when-let [path (workspace/resolve-import-path (srv :workspace) (document :path) (imp :spec))]
        (set result @{"uri" (workspace/path->uri path) "range" (lsp-range [0 0] [0 0])}))
      (let [ref (find-ref-at document line col)
            node (reader/node-at (document :forms) line col)]
        (cond
          (and ref (ref :target))
          (let [t (ref :target)]
            (set result @{"uri" uri "range" (lsp-range (t :start) (t :end))}))
          (and node (= (node :kind) :sym))
          (let [name (node :value)]
            (if-let [local-def (symbols/find-def (document :defs) name)]
              (set result @{"uri" uri "range" (lsp-range (local-def :name-start) (local-def :name-end))})
              (when-let [imp-def (get (document :imported) name)]
                (set result @{"uri" (imp-def :uri)
                              "range" (lsp-range (imp-def :name-start) (imp-def :name-end))}))))))))
  (rpc/send-response id result))

(defn handle-references [srv id params]
  (def uri (get-in params ["textDocument" "uri"]))
  (def pos (get params "position"))
  (def document (get (srv :docs) uri))
  (def include-decl (get-in params ["context" "includeDeclaration"] true))
  (def locs @[])
  (when (and document pos)
    (def line (get pos "line" 0)) (def col (get pos "character" 0))
    (def ref (find-ref-at document line col))
    (def binding (or (when ref (ref :target)) (find-binding-at document line col)))
    (when binding
      (when include-decl
        (array/push locs @{"uri" uri "range" (lsp-range (binding :start) (binding :end))}))
      (each r ((document :analysis) :refs)
        (when (= (r :target) binding)
          (array/push locs @{"uri" uri "range" (lsp-range (r :start) (r :end))})))))
  (rpc/send-response id locs))

(defn- enclosing-call [forms line col]
  (var best nil)
  (defn walk [node]
    (when (reader/pos-in-range? line col (node :start) (node :end))
      (when (= (node :kind) :list)
        (def ch (get node :children @[]))
        (when (and (> (length ch) 0) (= ((in ch 0) :kind) :sym))
          (set best node)))
      (each c (get node :children @[]) (walk c))))
  (each f forms (walk f))
  best)

(defn- active-arg-index [call-node line col]
  (def ch (get call-node :children @[]))
  (var idx 0)
  (for i 1 (length ch)
    (def [el ec] ((in ch i) :end))
    (when (or (> line el) (and (= line el) (> col ec)))
      (set idx i)))
  idx)

(defn handle-signature-help [srv id params]
  (def uri (get-in params ["textDocument" "uri"]))
  (def pos (get params "position"))
  (def document (get (srv :docs) uri))
  (var result nil)
  (when (and document pos)
    (def line (get pos "line" 0)) (def col (get pos "character" 0))
    (when-let [call (enclosing-call (document :forms) line col)]
      (def callee ((in (call :children) 0) :value))
      (when-let [entry (lookup-symbol srv document callee)]
        (def sig-label (or (entry :detail) (string "(" callee " ...)")))
        (def sig @{"label" sig-label})
        (when (and (entry :doc) (> (length (entry :doc)) 0))
          (put sig "documentation" @{"kind" "markdown" "value" (entry :doc)}))
        (set result @{"signatures" @[sig]
                      "activeSignature" 0
                      "activeParameter" (active-arg-index call line col)}))))
  (rpc/send-response id result))

(defn handle-document-symbols [srv id params]
  (def uri (get-in params ["textDocument" "uri"]))
  (def document (get (srv :docs) uri))
  (def items
    (if document
      (map (fn [d]
             @{"name" (d :name)
               "detail" (or (d :params) (d :form))
               "kind" (d :lsp-kind)
               "range" (lsp-range (d :start) (d :end))
               "selectionRange" (lsp-range (d :name-start) (d :name-end))})
           (document :defs))
      @[]))
  (rpc/send-response id items))

(defn- prefix-at [document line col]
  (def node (reader/node-at (document :forms) line (max 0 (- col 1))))
  (if (and node (= (node :kind) :sym)) (node :value) ""))

(defn handle-completion [srv id params]
  (def uri (get-in params ["textDocument" "uri"]))
  (def pos (get params "position"))
  (def document (get (srv :docs) uri))
  (def items @[])
  (when (and document pos)
    (def prefix (prefix-at document (get pos "line" 0) (get pos "character" 0)))
    (def seen @{})
    (defn add-item [entry]
      (def name (entry :name))
      (when (and (not (get seen name))
                 (or (= prefix "") (string/has-prefix? prefix name)))
        (put seen name true)
        (def item @{"label" name "kind" (or (entry :comp-kind) 6)})
        (when (entry :detail) (put item "detail" (entry :detail)))
        (when (and (entry :doc) (> (length (entry :doc)) 0))
          (put item "documentation" @{"kind" "markdown" "value" (entry :doc)}))
        (array/push items item)))
    (each b ((document :analysis) :bindings)
      (unless (b :top-level)
        (add-item {:name (b :name) :comp-kind 6 :detail (string (b :kind))})))
    (each d (document :defs) (add-item d))
    (eachp [_ e] (document :imported) (add-item e))
    (when (document :magma?)
      (eachp [_ e] (srv :magma-api) (add-item e)))
    (eachp [_ e] (srv :stdlib) (add-item e)))
  (rpc/send-response id items))
