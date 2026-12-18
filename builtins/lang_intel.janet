# Pure-Janet Language Intelligence Engine (JetBrains-style).
#
# One declarative registration `(lang-intel/define lang spec)` wires
# zero-external-tool IDE features directly into Magma's kernel:
#   - :keywords     language keywords for completion
#   - :completions  (fn [ctx] -> [{:label :kind :detail :insert :docs} ...])
#   - :hover        (fn [word buf-id] -> [[kind text] ...])
#   - :analyze      (fn [buf-id path text] -> {:symbols :references :dependencies :diagnostics})
#   - :formatter    (fn [text &opt opts] -> formatted-text)
#   - :inspections  array of inspection specs
#   - :intentions   array of intention specs

(var *lang-intel* @{})

(defn lang-intel/define
  "Register pure-Janet language intelligence for `lang`."
  [lang spec]
  (put *lang-intel* lang spec)
  (when-let [fmt (get spec :formatter)]
    (builtin/ensure "formatter")
    (when-let [reg (get-in (curenv) ['formatter/register :value])]
      (reg lang (if (function? fmt) {:fn fmt} fmt))))
  (each insp (get spec :inspections @[])
    (def id (or (get insp :id) (string lang "." (gensym))))
    (inspection/register id (merge {:languages [lang]} insp)))
  (each intent (get spec :intentions @[])
    (def id (or (get intent :id) (string lang "." (gensym))))
    (intention/register id (merge {:languages [lang]} intent)))
  spec)

(defn lang-intel/get [lang] (get *lang-intel* lang))

(defn- intel-buf-lang [buf-id path]
  (def mode (try (buffer/major-mode buf-id) ([_] nil)))
  (def from-mode
    (when (and mode (not= mode "fundamental-mode") (string/has-suffix? "-mode" mode))
      (string/slice mode 0 (- (length mode) 5))))
  (or from-mode
      (when (and path (> (length path) 0) (get-in (curenv) ['language-for-path :value]))
        ((get-in (curenv) ['language-for-path :value]) path))))

(defn lang-intel/analyze-buffer
  "Run the language's pure-Janet analyzer (if registered) and inspections on `buf-id`."
  [buf-id]
  (def path (or (try (buffer/path buf-id) ([_] nil))
                (try (buffer/name buf-id) ([_] nil))))
  (def lang (intel-buf-lang buf-id path))
  (when (and path (> (length path) 0) lang)
    (when-let [spec (get *lang-intel* lang)]
      (def text (buffer/slice buf-id 0 (buffer/len buf-id)))
      (stubs/index-workspace lang)
      (stubs/index-text lang path text)
      (when-let [analyze (get spec :analyze)]
        (def res (try (analyze buf-id path text) ([_] nil)))
        (when (dictionary? res)
          (when-let [syms (get res :symbols)]
            (semantic/publish-symbols path lang syms))
          (when-let [refs (get res :references)]
            (semantic/publish-references path refs))
          (when-let [deps (get res :dependencies)]
            (semantic/publish-dependencies path deps))
          (when-let [diags (get res :diagnostics)]
            (semantic/publish-diagnostics (string "janet-" lang) path diags))))
      (when (not (get *lsp-servers* lang))
        (status/set-segment "lsp" (string "Janet:" lang))
        (unless (= (option/get "inlay-hints") "false")
          (def hints-fn (get spec :inlay-hints))
          (def hints (if (function? hints-fn)
                       (or (try (hints-fn buf-id path text) ([_] @[])) @[])
                       (janet-intel/default-inlay-hints lang text)))
          (buffer/decor-clear-layer buf-id "lsp-inlay")
          (each h hints
            (buffer/decor-set-inline buf-id "lsp-inlay" (in h 0) (in h 1) (in h 2) "comment-face"))))))
  (inspection/run-buffer buf-id))

(defn lang-intel/hover-at-cursor
  "Show pure-Janet hover info for the symbol under cursor in `buf-id`."
  [buf-id]
  (def word (try (buffer/word-under-cursor buf-id) ([_] nil)))
  (def path (or (try (buffer/path buf-id) ([_] nil))
                (try (buffer/name buf-id) ([_] nil))))
  (def lang (intel-buf-lang buf-id path))
  (when (and word (> (length word) 0))
    (def lines @[])
    (when-let [spec (and lang (get *lang-intel* lang))
               hover-fn (get spec :hover)]
      (each item (or (try (hover-fn word buf-id) ([_] @[])) @[])
        (array/push lines (in item 1))))
    (when-let [doc (semantic/documentation word)]
      (when (> (length doc) 0) (array/push lines doc)))
    (if (> (length lines) 0)
      (do (editor/echo (string/join lines " — ")) true)
      false)))

(defn lang-intel/format-buffer
  "Format `buf-id` with its pure-Janet `:formatter` if registered."
  [buf-id]
  (def path (or (try (buffer/path buf-id) ([_] nil))
                (try (buffer/name buf-id) ([_] nil))))
  (when-let [lang (intel-buf-lang buf-id path)
             spec (get *lang-intel* lang)
             fmt (get spec :formatter)]
    (def text (buffer/slice buf-id 0 (buffer/len buf-id)))
    (def formatted (if (function? fmt) (fmt text {:language lang}) text))
    (when (and (string? formatted) (not= formatted text))
      (buffer/delete buf-id 0 (buffer/len buf-id))
      (buffer/insert buf-id 0 formatted)
      true)))

(put *janet-ide-hooks* :hover lang-intel/hover-at-cursor)
(put *janet-ide-hooks* :format lang-intel/format-buffer)

(event/on "completion-requested"
  (fn [ev]
    (def lang (get ev :language))
    (def prefix (or (get ev :prefix) ""))
    (def buf-id (when-let [s (get ev :buffer-id)] (scan-number s)))
    (when-let [spec (and lang (get *lang-intel* lang))]
      (def items @[])
      (def lp (string/ascii-lower prefix))
      (each kw (get spec :keywords @[])
        (when (or (empty? lp) (string/has-prefix? lp (string/ascii-lower kw)))
          (array/push items {:label kw :kind "keyword" :insert kw})))
      (when-let [comp-fn (get spec :completions)]
        (def extra (try (comp-fn {:buffer-id buf-id :language lang :prefix prefix}) ([_] @[])))
        (each item (or extra @[])
          (array/push items item)))
      (when (> (length items) 0)
        (completion/publish items prefix)))))

(event/on "hover-card"
  (fn [ev]
    (def word (get ev :word))
    (def buf-id (or (when-let [s (get ev :buffer-id)] (scan-number s))
                    (buffer/current)))
    (def path (or (get ev :path)
                  (when buf-id (try (buffer/path buf-id) ([_] nil)))))
    (when (and word buf-id)
      (def lang (intel-buf-lang buf-id path))
      (when-let [spec (and lang (get *lang-intel* lang))]
        (when-let [hover-fn (get spec :hover)]
          (each line (or (try (hover-fn word buf-id ev) ([_] @[])) @[])
            (hover/attach word (in line 0) (in line 1)))))
      (when-let [doc (semantic/documentation word)]
        (when (> (length doc) 0)
          (hover/attach word "text" doc))))))

(event/on "buffer-created"
  (fn [ev]
    (when-let [buf-id (when-let [s (get ev :buffer-id)] (scan-number s))]
      (lang-intel/analyze-buffer buf-id))))

(event/on "buffer-focused"
  (fn [ev]
    (when-let [buf-id (when-let [s (get ev :buffer-id)] (scan-number s))]
      (lang-intel/analyze-buffer buf-id))))

(event/on "buffer-after-save"
  (fn [ev]
    (when-let [buf-id (when-let [s (get ev :buffer-id)] (scan-number s))]
      (lang-intel/analyze-buffer buf-id))))

(event/on "ts-tree-updated"
  (fn [ev]
    (when-let [buf-id (when-let [s (get ev :buffer-id)] (scan-number s))]
      (lang-intel/analyze-buffer buf-id))))

(event/on "file-indexed"
  (fn [_]
    (when-let [buf-id (buffer/current)]
      (lang-intel/analyze-buffer buf-id))))

(event/on "language-unregistered"
  (fn [data]
    (def lang (get data :name))
    (when lang
      (when-let [spec (get *lang-intel* lang)]
        (each insp (get spec :inspections @[])
          (when-let [id (get insp :id)] (inspection/unregister id)))
        (each intent (get spec :intentions @[])
          (when-let [id (get intent :id)] (intention/unregister id))))
      (put *lang-intel* lang nil))))

(command/define "rename-symbol"
  (fn [new-name]
    (def buf (buffer/current))
    (unless buf (break))
    (def sym (buffer/word-under-cursor buf))
    (when (or (nil? sym) (empty? sym) (nil? new-name) (empty? new-name))
      (editor/echo "Usage: rename-symbol <new-name>" "error")
      (break))
    (def text (buffer/slice buf 0 (buffer/len buf)))
    (def updated (string/replace-all sym new-name text))
    (unless (= updated text)
      (buffer/delete buf 0 (buffer/len buf))
      (buffer/insert buf 0 updated)
      (lang-intel/analyze-buffer buf)
      (editor/echo (string "Renamed " sym " → " new-name)))))
