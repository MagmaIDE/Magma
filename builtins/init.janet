# Magma built-in initialization
# editor_keybindings.janet and theme.janet are loaded before this file.

# --- Default themes (Magma Dark & Magma Light) ----------------------------

(def magma-dark
  {:name "magma-dark" :label "Magma Dark" :mode "dark"
   :chrome {:chrome [24 25 28] :surface-panel [37 39 43] :surface [30 31 34]
            :fill-muted [57 59 64] :fill [67 69 74] :fill-strong [78 81 87]
            :text-faint [111 115 122] :text-muted [157 160 168]
            :text-secondary [206 208 214] :text-primary [223 225 229]
            :accent [234 88 50] :accent-muted [200 120 90]
            :danger [247 84 100] :success [84 145 89] :warning [214 174 88]
            :border [57 59 64] :tab-active [44 44 47] :tab-hover [37 38 42]
            :selection [46 67 110]}
   :syntax {:keyword [207 142 109] :string [106 171 115] :comment [122 126 133]
            :type [185 188 209] :function [86 168 245] :variable [188 190 196]
            :constant [42 172 184] :operator [169 183 198]
            :punctuation [169 183 198] :error [247 84 100] :warning [214 174 88]}
   :terminal {:fg [223 225 229] :bg [30 31 34] :cursor [234 88 50]
              :ansi [[0 0 0] [250 83 85] [18 110 0] [194 195 0]
                     [69 129 235] [250 84 255] [51 194 193] [173 173 173]
                     [85 85 85] [251 113 114] [103 255 79] [255 255 0]
                     [109 157 252] [251 130 255] [96 212 213] [238 238 238]]}})

(def magma-light
  {:name "magma-light" :label "Magma Light" :mode "light"
   :chrome {:chrome [247 248 250] :surface-panel [240 241 244] :surface [255 255 255]
            :fill-muted [235 236 240] :fill [223 225 229] :fill-strong [207 209 214]
            :text-faint [140 140 140] :text-muted [108 112 126]
            :text-secondary [56 58 66] :text-primary [30 31 34]
            :accent [214 46 1] :accent-muted [230 120 90]
            :danger [219 59 75] :success [32 138 60] :warning [194 125 0]
            :border [209 209 209] :tab-active [252 252 253] :tab-hover [249 250 252]
            :selection [207 224 255]}
   :syntax {:keyword [0 51 179] :string [6 125 23] :comment [140 140 140]
            :type [0 98 122] :function [0 98 122] :variable [30 31 34]
            :constant [23 80 235] :operator [30 31 34]
            :punctuation [30 31 34] :error [219 59 75] :warning [194 125 0]}
   :terminal {:fg [30 31 34] :bg [255 255 255] :cursor [214 46 1]
              :ansi [[0 0 0] [219 59 75] [32 138 60] [194 125 0]
                     [53 116 240] [166 38 190] [0 135 175] [108 112 126]
                     [140 140 140] [229 80 95] [60 168 88] [214 152 32]
                     [90 140 240] [190 90 210] [36 160 200] [30 31 34]]}})

(theme/define magma-dark)
(theme/define magma-light)

# --- Default faces (Magma Dark) -------------------------------------------
# Users override these via (face/define) in their init.janet.

(let [bg (get-in magma-dark [:chrome :surface])
      s  (magma-dark :syntax)
      def-face (fn [name fg &opt bold italic strike]
                 (face/define name
                   {:fg fg :bg bg
                    :bold (truthy? bold) :italic (truthy? italic)
                    :underline false :strikethrough (truthy? strike) :dim false}))]
  (def-face "keyword-face"        (s :keyword))
  (def-face "string-face"         (s :string))
  (def-face "comment-face"        (s :comment) false true)
  (def-face "type-face"           (s :type))
  (def-face "function-face"       (s :function))
  (def-face "variable-face"       (s :variable))
  (def-face "constant-face"       (s :constant))
  (def-face "operator-face"       (s :operator))
  (def-face "punctuation-face"    (s :punctuation))
  (def-face "macro-face"          (s :function))
  (def-face "lifetime-face"       (s :constant))
  (def-face "type-parameter-face" (s :type))
  (def-face "declaration-face"    (s :variable) true)
  (def-face "mutable-face"        (s :variable) true)
  (def-face "parameter-face"      (s :variable) false true)
  (def-face "trait-face"          (s :type) false true)
  (def-face "field-face"          (s :variable))
  (def-face "unsafe-face"         (s :error))
  (def-face "error-face"          (s :error) true)
  (def-face "warning-face"        (s :warning))
  (def-face "unused-face"         (s :comment))
  (def-face "deprecated-face"     (s :comment) false false true))
