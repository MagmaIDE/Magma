# Noctis — all eleven variants derive from five base colors each, the same
# derivation the Rust palettes used before the migration: chrome and fill
# steps come from the background, the accent is the cursor color, and the
# syntax hues are shared across the family.

(defn- hx
  "Parse \"#rrggbb\" into [r g b]."
  [s]
  (def t (if (= "#" (string/slice s 0 1)) (string/slice s 1) s))
  [(scan-number (string "0x" (string/slice t 0 2)))
   (scan-number (string "0x" (string/slice t 2 4)))
   (scan-number (string "0x" (string/slice t 4 6)))])

(defn- darken [c n] [(max 0 (- (c 0) n)) (max 0 (- (c 1) n)) (max 0 (- (c 2) n))])

(defn- lighten [c n] [(min 255 (+ (c 0) n)) (min 255 (+ (c 1) n)) (min 255 (+ (c 2) n))])

(defn- mid
  [a b]
  [(math/floor (/ (+ (a 0) (b 0)) 2))
   (math/floor (/ (+ (a 1) (b 1)) 2))
   (math/floor (/ (+ (a 2) (b 2)) 2))])

(defn- build
  "Derive one Noctis theme spec.  `light` flips the fill steps from
   lighten-on-dark to darken-on-light; everything else is shared."
  [name label light bg fg cursor line-num term-bg term-fg]
  (def bgc (hx bg))
  (def fgc (hx fg))
  (def cursorc (hx cursor))
  (def lnc (hx line-num))
  (def fill-m (if light (darken bgc 6) (lighten bgc 12)))
  @{:name name :label label :mode (if light "light" "dark")
   :chrome {:chrome (if light (darken bgc 18) (darken bgc 8))
            :surface-panel (if light (darken bgc 10) (darken bgc 4))
            :surface bgc
            :fill-muted fill-m
            :fill (if light (darken bgc 12) (lighten bgc 22))
            :fill-strong (if light (darken bgc 20) (lighten bgc 32))
            :text-faint lnc
            :text-muted (mid lnc fgc)
            :text-secondary (mid (mid lnc fgc) fgc)
            :text-primary fgc
            :accent cursorc
            :accent-muted (mid cursorc fgc)
            :danger [227 78 28] :success [73 233 166] :warning [230 149 51]
            :border fill-m
            :tab-active (if light bgc (lighten bgc 6))
            :tab-hover (if light (darken bgc 4) (lighten bgc 3))
            :selection (if light (darken bgc 20) (lighten bgc 32))}
   :syntax {:keyword [223 118 155] :string [73 233 166] :comment [91 133 139]
            :type [214 126 92] :function [22 163 182] :variable [228 183 129]
            :constant [213 151 26] :operator fgc
            :punctuation fgc :error [227 78 28] :warning [230 149 51]}
   :terminal {:fg (hx term-fg) :bg (hx term-bg) :cursor cursorc
              :ansi [[50 74 77] [230 101 51] [73 233 166] [228 183 129]
                     [73 172 233] [223 118 155] [73 214 233] [178 202 205]
                     [71 104 108] [233 119 73] [96 235 177] [230 149 51]
                     [96 182 235] [231 152 179] [96 219 235] [193 212 215]]}})

(each v
  [["noctis" "Noctis" false "#052529" "#b2cacd" "#85efff" "#4e6b6e" "#03191b" "#b2cacd"]
   ["noctis-azureus" "Noctis Azureus" false "#07273b" "#becfda" "#b3e2ff" "#4d6c80" "#051b29" "#becfda"]
   ["noctis-bordo" "Noctis Bordo" false "#322a2d" "#cbbec2" "#ffb3cd" "#715b63" "#272022" "#cbbec2"]
   ["noctis-hibernus" "Noctis Hibernus" true "#f4f6f6" "#005661" "#0092a8" "#a0abac" "#e1eeef" "#005661"]
   ["noctis-lilac" "Noctis Lilac" true "#f2f1f8" "#0c006b" "#5c49e9" "#9d9ab1" "#e9e7f3" "#0c006b"]
   ["noctis-lux" "Noctis Lux" true "#fef8ec" "#005661" "#0092a8" "#a0abac" "#f6edda" "#005661"]
   ["noctis-minimus" "Noctis Minimus" false "#1b2932" "#c5cdd3" "#b3d2e6" "#5d6e79" "#0e1920" "#c5cdd3"]
   ["noctis-obscuro" "Noctis Obscuro" false "#031417" "#b2cacd" "#85efff" "#4e6b6e" "#020c0e" "#b2cacd"]
   ["noctis-sereno" "Noctis Sereno" false "#062e32" "#b2cacd" "#85efff" "#4e6b6e" "#041d20" "#b2cacd"]
   ["noctis-uva" "Noctis Uva" false "#292640" "#c5c2d6" "#bbb3ff" "#5c5973" "#1f1d30" "#c5c2d6"]
   ["noctis-viola" "Noctis Viola" false "#30243d" "#ccbfd9" "#d9b3ff" "#665973" "#291d35" "#ccbfd9"]]
  # The old one-word names (azureus, lux, …) stay resolvable.
  (def spec (build ;v))
  (def name (get spec :name))
  (when (> (length name) 7)
    (put spec :aliases [(string/slice name 7)]))
  (theme/define spec))
