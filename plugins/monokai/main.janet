# Monokai — the classic dark palette plus a light companion that keeps the
# signature hues (pink, green, cyan, purple) readable on a bright chrome.

(theme/define
  {:name "monokai" :label "Monokai" :mode "dark" :aliases ["monokai-dark"]
   :chrome {:chrome [27 28 24] :surface-panel [39 40 34] :surface [39 40 34]
            :fill-muted [62 61 50] :fill [73 72 62] :fill-strong [88 87 77]
            :text-faint [117 113 94] :text-muted [160 158 140]
            :text-secondary [210 208 195] :text-primary [248 248 242]
            :accent [102 217 239] :accent-muted [174 129 255]
            :danger [249 38 114] :success [166 226 46] :warning [253 151 31]
            :border [62 61 50] :tab-active [49 50 42] :tab-hover [44 45 38]
            :selection [73 72 62]}
   :syntax {:keyword [249 38 114] :string [230 219 116] :comment [117 113 94]
            :type [102 217 239] :function [166 226 46] :variable [248 248 242]
            :constant [174 129 255] :operator [248 248 242]
            :punctuation [248 248 242] :error [249 38 114] :warning [253 151 31]}
   :terminal {:fg [248 248 242] :bg [39 40 34] :cursor [166 226 46]
              :ansi [[39 40 34] [249 38 114] [166 226 46] [253 151 31]
                     [102 217 239] [174 129 255] [102 217 239] [248 248 242]
                     [117 113 94] [249 38 114] [166 226 46] [230 219 116]
                     [102 217 239] [174 129 255] [102 217 239] [248 248 242]]}})

(theme/define
  {:name "monokai-light" :label "Monokai Light" :mode "light"
   :chrome {:chrome [240 240 236] :surface-panel [248 248 245] :surface [255 255 252]
            :fill-muted [229 229 224] :fill [215 215 208] :fill-strong [198 198 190]
            :text-faint [148 147 138] :text-muted [110 109 100]
            :text-secondary [68 67 60] :text-primary [39 40 34]
            :accent [102 153 170] :accent-muted [110 90 165]
            :danger [214 45 90] :success [98 170 20] :warning [199 116 10]
            :border [215 215 208] :tab-active [255 255 252] :tab-hover [250 250 247]
            :selection [205 220 225]}
   :syntax {:keyword [188 22 92] :string [113 140 0] :comment [148 147 138]
            :type [0 140 165] :function [98 170 20] :variable [39 40 34]
            :constant [120 60 190] :operator [39 40 34]
            :punctuation [68 67 60] :error [214 45 90] :warning [199 116 10]}
   :terminal {:fg [39 40 34] :bg [255 255 252] :cursor [39 40 34]
              :ansi [[68 67 60] [214 45 90] [98 170 20] [199 116 10]
                     [0 140 165] [120 60 190] [0 140 165] [68 67 60]
                     [148 147 138] [214 45 90] [98 170 20] [113 140 0]
                     [0 140 165] [120 60 190] [0 140 165] [39 40 34]]}})
