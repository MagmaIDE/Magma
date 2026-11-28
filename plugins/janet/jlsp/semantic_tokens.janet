# Full semantic tokens provider matching Magma's LSP token legend.

(import ./rpc)

(def legend
  @{"tokenTypes"     @["keyword" "macro" "function" "parameter" "variable" "number" "string" "namespace"]
    "tokenModifiers" @["declaration" "definition" "defaultLibrary" "mutable" "unreferenced"]})

(def- tt-keyword 0)
(def- tt-macro 1)
(def- tt-function 2)
(def- tt-parameter 3)
(def- tt-variable 4)
(def- tt-number 5)

(def- mod-decl 1)
(def- mod-def 2)
(def- mod-default-lib 4)
(def- mod-mutable 8)
(def- mod-unreferenced 16)

(defn- kind->type [kind]
  (case kind
    :keyword tt-keyword
    :macro tt-macro
    :function tt-function
    :param tt-parameter
    tt-variable))

(defn- classify-ref [srv document ref]
  (def target (ref :target))
  (def name (ref :name))
  (cond
    target
    [(kind->type (target :kind))
     (if (= (target :kind) :variable) mod-mutable 0)]
    (get (document :imported) name)
    [(kind->type ((get (document :imported) name) :kind)) 0]
    (and (document :magma?) (get (srv :magma-api) name))
    [tt-function mod-default-lib]
    (get (srv :stdlib) name)
    [(kind->type ((get (srv :stdlib) name) :kind)) mod-default-lib]
    nil))

(defn- collect-tokens [srv document]
  (def raw @[])
  (def analysis (document :analysis))
  (defn push-tok [start end ttype mods]
    (def [sl sc] start) (def [el ec] end)
    (when (and (= sl el) (> ec sc))
      (array/push raw @[sl sc (- ec sc) ttype mods])))

  # 1. Declarations (bindings)
  (each b (analysis :bindings)
    (var mods (bor mod-decl (if (b :top-level) mod-def 0)))
    (when (= (b :kind) :variable) (set mods (bor mods mod-mutable)))
    (when (and (not (b :used)) (not (string/has-prefix? "_" (b :name))))
      (set mods (bor mods mod-unreferenced)))
    (push-tok (b :start) (b :end) (kind->type (b :kind)) mods))

  # 2. Symbol references
  (each r (analysis :refs)
    (when-let [[tt mods] (classify-ref srv document r)]
      (push-tok (r :start) (r :end) tt mods)))

  # 3. Keywords and numbers from CST
  (defn walk [node]
    (case (node :kind)
      :kwd (push-tok (node :start) (node :end) tt-keyword 0)
      :num (push-tok (node :start) (node :end) tt-number 0)
      (each c (get node :children @[]) (walk c))))
  (each f (document :forms) (walk f))

  # Sort by (line, col) and deduplicate identical start positions.
  (sort raw (fn [a b]
              (if (= (in a 0) (in b 0))
                (< (in a 1) (in b 1))
                (< (in a 0) (in b 0)))))
  (def data @[])
  (var prev-line 0)
  (var prev-col 0)
  (var last-key nil)
  (each tok raw
    (def [line col len tt mods] tok)
    (def key [line col])
    (unless (= key last-key)
      (set last-key key)
      (def dline (- line prev-line))
      (def dcol (if (= dline 0) (- col prev-col) col))
      (array/push data dline dcol len tt mods)
      (set prev-line line)
      (set prev-col col)))
  data)

(defn handle [srv id params]
  (def uri (get-in params ["textDocument" "uri"]))
  (def document (get (srv :docs) uri))
  (def data (if document (collect-tokens srv document) @[]))
  (rpc/send-response id @{"data" data}))
