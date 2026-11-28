# LSP refactoring & formatting: rename, codeAction, and document formatting.

(import ./rpc)
(import ./reader)
(import ./features)

(defn- find-ref-at [document line col]
  (find |(reader/pos-in-range? line col ($ :start) ($ :end))
        ((document :analysis) :refs)))

(defn- find-binding-at [document line col]
  (find |(reader/pos-in-range? line col ($ :start) ($ :end))
        ((document :analysis) :bindings)))

(defn handle-rename [srv id params]
  (def uri (get-in params ["textDocument" "uri"]))
  (def pos (get params "position"))
  (def new-name (get params "newName"))
  (def document (get (srv :docs) uri))
  (var result nil)
  (when (and document pos new-name (> (length new-name) 0))
    (def line (get pos "line" 0)) (def col (get pos "character" 0))
    (def ref (find-ref-at document line col))
    (def binding (or (when ref (ref :target)) (find-binding-at document line col)))
    (when binding
      (def edits @[@{"range" (features/lsp-range (binding :start) (binding :end))
                     "newText" new-name}])
      (each r ((document :analysis) :refs)
        (when (= (r :target) binding)
          (array/push edits @{"range" (features/lsp-range (r :start) (r :end))
                              "newText" new-name})))
      (set result @{"changes" @{uri edits}})))
  (rpc/send-response id result))

(defn- ranges-overlap? [a b]
  (def a-s (get a "start")) (def a-e (get a "end"))
  (def b-s (get b "start")) (def b-e (get b "end"))
  (and (or (< (get a-s "line") (get b-e "line"))
           (and (= (get a-s "line") (get b-e "line"))
                (<= (get a-s "character") (get b-e "character"))))
       (or (< (get b-s "line") (get a-e "line"))
           (and (= (get b-s "line") (get a-e "line"))
                (<= (get b-s "character") (get a-e "character"))))))

(defn handle-code-action [srv id params]
  (def uri (get-in params ["textDocument" "uri"]))
  (def range (get params "range"))
  (def diags (get-in params ["context" "diagnostics"] @[]))
  (def actions @[])
  (each d diags
    (def msg (get d "message" ""))
    (def dr (get d "range"))
    (when (and dr (or (nil? range) (ranges-overlap? range dr)))
      (when (or (string/has-prefix? "unused local '" msg)
                (string/has-prefix? "unused private definition '" msg))
        (def q1 (string/find "'" msg))
        (def q2 (when q1 (string/find "'" msg (+ q1 1))))
        (when (and q1 q2)
          (def name (string/slice msg (+ q1 1) q2))
          (array/push actions
                      @{"title" (string "Prefix '" name "' with '_'")
                        "kind" "quickfix"
                        "edit" @{"changes" @{uri @[@{"range" dr "newText" (string "_" name)}]}}})))))
  (rpc/send-response id actions))

# ── Indentation-aware Janet formatter ─────────────────────────────────────────

(defn- count-indent-delta [line stack]
  (var in-str false)
  (var esc false)
  (def n (length line))
  (for i 0 n
    (def b (in line i))
    (cond
      esc (set esc false)
      in-str (cond (= b (chr "\\")) (set esc true)
                   (= b (chr "\"")) (set in-str false))
      (= b (chr "#")) (break)
      (= b (chr "\"")) (set in-str true)
      (or (= b (chr "(")) (= b (chr "[")) (= b (chr "{")))
      (array/push stack {:open b :col i})
      (or (= b (chr ")")) (= b (chr "]")) (= b (chr "}")))
      (when (> (length stack) 0) (array/pop stack)))))

(defn format-source
  "Format Janet source text with consistent 2-space Lisp indentation."
  [text &opt tab-width]
  (def step (or tab-width 2))
  (def raw-lines (string/split "\n" text))
  (def out @[])
  (def stack @[])
  (each raw raw-lines
    (def trimmed (string/trim raw))
    (if (= trimmed "")
      (array/push out "")
      (do
        (def indent (if (> (length stack) 0)
                      (+ ((last stack) :col)
                         (if (= ((last stack) :open) (chr "(")) step 1))
                      0))
        (def line (string (string/repeat " " indent) trimmed))
        (array/push out line)
        (count-indent-delta line stack))))
  # Normalize trailing newline.
  (while (and (> (length out) 1) (= (last out) ""))
    (array/pop out))
  (string (string/join out "\n") "\n"))

(defn handle-formatting [srv id params]
  (def uri (get-in params ["textDocument" "uri"]))
  (def tab-size (get-in params ["options" "tabSize"] 2))
  (def document (get (srv :docs) uri))
  (def edits @[])
  (when document
    (def old (document :text))
    (def formatted (format-source old tab-size))
    (when (not= old formatted)
      (def lines (string/split "\n" old))
      (def end-line (length lines))
      (array/push edits
                  @{"range" (features/lsp-range [0 0] [end-line 0])
                    "newText" formatted})))
  (rpc/send-response id edits))
