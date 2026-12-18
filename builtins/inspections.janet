# Pure-Janet Inspections, Intentions, and Quick-Fixes (JetBrains-style).
#
# Plugins register inspections and intentions in pure Janet — no external
# linters or LSP servers needed.  Tree-sitter syntax errors run automatically
# for every buffer with a loaded grammar, and findings publish into Magma's
# unified diagnostic store.

(var *inspections* @{})
(var *intentions* @{})
(var *buffer-findings* @{})
(var *active-actions* @{})

(defn- buf-language [buf-id]
  (def mode (try (buffer/major-mode buf-id) ([_] nil)))
  (def from-mode
    (when (and mode (not= mode "fundamental-mode") (string/has-suffix? "-mode" mode))
      (string/slice mode 0 (- (length mode) 5))))
  (or from-mode
      (when-let [path (try (buffer/path buf-id) ([_] nil))]
        (when (and (> (length path) 0) (get-in (curenv) ['language-for-path :value]))
          ((get-in (curenv) ['language-for-path :value]) path)))))

(defn- matches-lang? [langs lang]
  (or (nil? langs) (empty? langs) (and lang (has-value? langs lang))))

(defn inspection/register
  "Register a pure-Janet inspection.
   Spec keys: :languages (array, empty = all), :severity (default \"warning\"),
   :check (fn [buf-id path lang] -> [[line col end-line end-col msg &opt fix-title] ...]),
   :fix (optional (fn [buf-id finding] ...))."
  [id spec]
  (put *inspections* id (merge {:id id :severity "warning"} spec)))

(defn inspection/unregister [id]
  (put *inspections* id nil))

(defn intention/register
  "Register a pure-Janet cursor intention action.
   Spec keys: :languages (array, empty = all), :title (string),
   :when (fn [buf-id offset] -> truthy), :apply (fn [buf-id offset] ...)."
  [id spec]
  (put *intentions* id (merge {:id id :kind "refactor"} spec)))

(defn intention/unregister [id]
  (put *intentions* id nil))

(defn inspection/run-buffer
  "Run Tree-sitter syntax checks and all matching Janet inspections on `buf-id`,
   publishing diagnostics into the unified semantic store."
  [buf-id]
  (def path (or (try (buffer/path buf-id) ([_] nil))
                (try (buffer/name buf-id) ([_] nil))))
  (when (and path (> (length path) 0))
    (def lang (buf-language buf-id))
    (when lang
      (try (ts/ensure-language buf-id (string lang "-mode")) ([_] nil)))
    (def diags @[])
    (def findings @[])

    (each err (ts/syntax-errors buf-id)
      (def line (in err 0))
      (def col (in err 1))
      (def msg (in err 4))
      (array/push diags [line col "error" msg]))

    (eachp [id insp] *inspections*
      (when (matches-lang? (get insp :languages) lang)
        (def sev (get insp :severity "warning"))
        (def check-fn (get insp :check))
        (when (function? check-fn)
          (def res (try (check-fn buf-id path lang) ([_] @[])))
          (each f (or res @[])
            (def line (in f 0))
            (def col (in f 1))
            (def msg (in f 4))
            (def fix-title (when (> (length f) 5) (in f 5)))
            (array/push diags [line col sev (string "[" id "] " msg)])
            (array/push findings {:inspection-id id
                                  :line line :col col
                                  :end-line (in f 2) :end-col (in f 3)
                                  :message msg
                                  :fix-title fix-title})))))

    (put *buffer-findings* buf-id findings)
    (semantic/publish-diagnostics "janet-ide" path diags)
    (length diags)))

(defn quickfix/for-cursor
  "Collect Janet quick-fixes and intentions at the cursor in `buf-id` and open
   the native quick-fix picker.  Returns the number of actions opened."
  [buf-id]
  (def lang (buf-language buf-id))
  (def offset (or (try (buffer/cursor buf-id) ([_] 0)) 0))
  (def cursor-line (+ 1 (or (try (buffer/line-of buf-id offset) ([_] 0)) 0)))
  (def actions @[])
  (def handlers @{})
  (var seq 0)

  (each f (get *buffer-findings* buf-id @[])
    (when (= (get f :line) cursor-line)
      (def insp (get *inspections* (get f :inspection-id)))
      (when (and insp (function? (get insp :fix)))
        (def aid (string "insp:" (get f :inspection-id) ":" (++ seq)))
        (def title (or (get f :fix-title)
                       (string "Fix: " (get f :message))))
        (array/push actions {:id aid :title title :kind "quickfix"})
        (put handlers aid (fn [b] ((get insp :fix) b f))))))

  (eachp [id intent] *intentions*
    (when (matches-lang? (get intent :languages) lang)
      (def pred (get intent :when))
      (def apply-fn (get intent :apply))
      (when (and (function? apply-fn)
                 (or (nil? pred) (try (pred buf-id offset) ([_] false))))
        (def aid (string "intent:" id ":" (++ seq)))
        (array/push actions {:id aid
                             :title (get intent :title id)
                             :kind (get intent :kind "refactor")})
        (put handlers aid (fn [b] (apply-fn b offset))))))

  (put *active-actions* buf-id handlers)
  (if (> (length actions) 0)
    (quickfix/open buf-id actions)
    0))

(event/on "quickfix-accepted"
  (fn [ev]
    (def buf-id (when-let [s (get ev :buffer-id)] (scan-number s)))
    (def aid (get ev :action-id))
    (when (and buf-id aid)
      (when-let [f (get-in *active-actions* [buf-id aid])]
        (f buf-id)
        (inspection/run-buffer buf-id)))))

(put *janet-ide-hooks* :code-actions quickfix/for-cursor)

(command/define "code-actions"
  (fn []
    (when-let [buf (buffer/current)]
      (when (= 0 (quickfix/for-cursor buf))
        (when-let [lang (buf-language buf)]
          (when (get *lsp-servers* lang)
            (lsp/code-actions lang)))))))
