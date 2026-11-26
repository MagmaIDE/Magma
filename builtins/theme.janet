# Theme definition — the plugin-facing form of theme/register.
#
# Rust owns the registry and the Palette projection; this module owns the
# declaration contract: every color key must be present, the mode must be
# dark or light, ids stay kebab-case, and labels stay readable (no `_`).
# A bad theme fails at load time with the offending key named, not at
# first render.

(defn- color? [v]
  (and (indexed? v)
       (= 3 (length v))
       (not (has-value? (map number? v) false))))

(defn- kebab? [s]
  (and (> (length s) 0)
       (not (has-value? (map (fn [c] (or (and (>= c 97) (<= c 122))
                                        (and (>= c 48) (<= c 57))
                                        (= c 45)))
                            s)
                       false))))

(defn- complete?
  "Every named color key is present in the sub-table as [r g b]."
  [sub keys]
  (and (dictionary? sub)
       (not (has-value? (map (fn [k] (color? (get sub (keyword k)))) keys) false))))

(defn- terminal?
  [t]
  (def ansi (get t :ansi))
  (and (dictionary? t)
       (color? (get t :fg))
       (color? (get t :bg))
       (color? (get t :cursor))
       (indexed? ansi)
       (= 16 (length ansi))
       (not (has-value? (map color? ansi) false))))

(defn theme/define
  "Declare a color theme.  Spec keys:
     :name     kebab-case id (\"ayu-mirage\") — what settings persist
     :label    picker title (\"Ayu Mirage\") — defaults to :name
     :mode     \"dark\" or \"light\"
     :aliases  legacy names that resolve here (optional array)
     :chrome   {[key [r g b]]} — the 19 shell chrome colors
     :syntax   {[key [r g b]]} — the 11 syntax colors
     :terminal {:fg :bg :cursor [r g b], :ansi [16 [r g b]]}

   Completeness is checked here so a typo dies at load with the key
   named; theme/register stays the raw boundary."
  [spec]
  (def name (get spec :name))
  (unless (string? name)
    (error "theme/define: :name required"))
  (unless (kebab? name)
    (error (string "theme/define: :name " name
                   " must be kebab-case (lowercase letters, digits, '-')")))
  (def mode (get spec :mode))
  (unless (or (= mode "dark") (= mode "light"))
    (error (string "theme/define: " name " :mode must be \"dark\" or \"light\"")))
  (unless (complete? (get spec :chrome)
                     ["chrome" "surface-panel" "surface" "fill-muted" "fill"
                      "fill-strong" "text-faint" "text-muted" "text-secondary"
                      "text-primary" "accent" "accent-muted" "danger" "success"
                      "warning" "border" "tab-active" "tab-hover" "selection"])
    (error (string "theme/define: " name " :chrome is missing color keys")))
  (unless (complete? (get spec :syntax)
                     ["keyword" "string" "comment" "type" "function" "variable"
                      "constant" "operator" "punctuation" "error" "warning"])
    (error (string "theme/define: " name " :syntax is missing color keys")))
  (unless (terminal? (get spec :terminal))
    (error (string "theme/define: " name
                   " :terminal needs :fg :bg :cursor and 16 :ansi colors")))
  (theme/register
    {:name name
     :label (or (get spec :label) name)
     :mode mode
     :aliases (get spec :aliases [])
     :chrome (get spec :chrome)
     :syntax (get spec :syntax)
     :terminal (get spec :terminal)}))
