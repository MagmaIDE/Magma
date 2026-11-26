# Bluloco — the official palette (uloco/bluloco.nvim): syntax hues and the
# 16-slot terminal colors come straight from the upstream theme; the chrome
# ramp derives from its editor/float/selection surfaces.  Operators share
# the punctuation purple, as upstream styles them.

(theme/define
  {:name "bluloco-dark" :label "Bluloco Dark" :mode "dark"
   :chrome {:chrome [33 36 45] :surface-panel [33 36 45] :surface [40 44 52]
            :fill-muted [44 49 60] :fill [53 59 71] :fill-strong [62 68 82]
            :text-faint [90 99 117] :text-muted [122 132 148]
            :text-secondary [152 160 174] :text-primary [185 192 203]
            :accent [54 145 255] :accent-muted [122 130 218]
            :danger [252 47 82] :success [37 164 92] :warning [255 147 106]
            :border [58 63 75] :tab-active [44 49 60] :tab-hover [40 44 52]
            :selection [39 70 112]}
   :syntax {:keyword [16 177 254] :string [249 200 89] :comment [99 109 131]
            :type [255 100 128] :function [63 197 107] :variable [171 178 191]
            :constant [159 126 254] :operator [122 130 218]
            :punctuation [122 130 218] :error [255 46 63] :warning [218 122 67]}
   :terminal {:fg [185 192 203] :bg [40 44 52] :cursor [255 204 0]
              :ansi [[65 68 77] [252 47 82] [37 164 92] [255 147 106]
                     [52 118 255] [122 130 218] [68 131 170] [205 212 224]
                     [143 154 174] [255 100 128] [63 197 107] [249 200 89]
                     [16 177 254] [255 120 248] [95 185 188] [255 255 255]]}})

(theme/define
  {:name "bluloco-light" :label "Bluloco Light" :mode "light"
   :chrome {:chrome [236 237 238] :surface-panel [236 237 238] :surface [249 249 249]
            :fill-muted [236 237 238] :fill [226 228 231] :fill-strong [214 217 221]
            :text-faint [180 183 188] :text-muted [120 124 131]
            :text-secondary [86 90 97] :text-primary [56 58 66]
            :accent [0 153 225] :accent-muted [122 130 218]
            :danger [213 39 83] :success [35 151 74] :warning [255 143 58]
            :border [218 221 225] :tab-active [249 249 249] :tab-hover [242 243 244]
            :selection [210 236 255]}
   :syntax {:keyword [0 152 221] :string [197 163 50] :comment [160 161 167]
            :type [213 39 83] :function [35 151 74] :variable [56 58 66]
            :constant [130 63 241] :operator [122 130 218]
            :punctuation [122 130 218] :error [255 0 0] :warning [255 143 58]}
   :terminal {:fg [55 58 65] :bg [249 249 249] :cursor [243 20 89]
              :ansi [[55 58 65] [213 39 83] [35 151 74] [223 99 28]
                     [39 95 228] [130 63 241] [39 97 141] [186 187 194]
                     [103 106 119] [255 100 128] [60 188 102] [197 163 50]
                     [0 153 225] [206 51 192] [109 147 187] [211 211 211]]}})
