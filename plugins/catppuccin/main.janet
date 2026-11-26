# Catppuccin — the four official flavors.  The short names (mocha, latte,
# …) ride along as aliases so settings written before the ids settled keep
# resolving.

(theme/define
  {:name "catppuccin-mocha" :label "Catppuccin Mocha" :mode "dark" :aliases ["mocha"]
   :chrome {:chrome [17 17 27] :surface-panel [24 24 37] :surface [30 30 46]
            :fill-muted [49 50 68] :fill [69 71 90] :fill-strong [88 91 112]
            :text-faint [108 112 134] :text-muted [166 173 200]
            :text-secondary [186 194 222] :text-primary [205 214 244]
            :accent [137 180 250] :accent-muted [180 190 254]
            :danger [243 139 168] :success [166 227 161] :warning [250 179 135]
            :border [49 50 68] :tab-active [42 42 55] :tab-hover [35 35 48]
            :selection [49 50 68]}
   :syntax {:keyword [203 166 247] :string [166 227 161] :comment [108 112 134]
            :type [137 180 250] :function [250 179 135] :variable [205 214 244]
            :constant [249 226 175] :operator [137 220 235]
            :punctuation [166 173 200] :error [243 139 168] :warning [250 179 135]}
   :terminal {:fg [205 214 244] :bg [30 30 46] :cursor [205 214 244]
              :ansi [[69 71 90] [243 139 168] [166 227 161] [249 226 175]
                     [137 180 250] [245 194 231] [148 226 213] [186 194 222]
                     [88 91 112] [243 139 168] [166 227 161] [249 226 175]
                     [137 180 250] [245 194 231] [148 226 213] [166 173 200]]}})

(theme/define
  {:name "catppuccin-macchiato" :label "Catppuccin Macchiato" :mode "dark" :aliases ["macchiato"]
   :chrome {:chrome [24 25 38] :surface-panel [30 32 48] :surface [36 39 58]
            :fill-muted [54 58 79] :fill [73 77 100] :fill-strong [91 96 120]
            :text-faint [110 115 141] :text-muted [165 173 203]
            :text-secondary [184 192 224] :text-primary [202 211 245]
            :accent [138 173 244] :accent-muted [183 189 248]
            :danger [237 135 150] :success [166 218 149] :warning [238 212 159]
            :border [54 58 79] :tab-active [30 32 48] :tab-hover [24 25 38]
            :selection [54 58 79]}
   :syntax {:keyword [198 160 246] :string [166 218 149] :comment [110 115 141]
            :type [138 173 244] :function [245 169 127] :variable [202 211 245]
            :constant [238 212 159] :operator [145 215 227]
            :punctuation [165 173 203] :error [237 135 150] :warning [245 169 127]}
   :terminal {:fg [202 211 245] :bg [36 39 58] :cursor [202 211 245]
              :ansi [[54 58 79] [237 135 150] [166 218 149] [238 212 159]
                     [138 173 244] [198 160 246] [139 213 202] [202 211 245]
                     [110 115 141] [237 135 150] [166 218 149] [238 212 159]
                     [138 173 244] [198 160 246] [139 213 202] [202 211 245]]}})

(theme/define
  {:name "catppuccin-frappe" :label "Catppuccin Frappe" :mode "dark" :aliases ["frappe"]
   :chrome {:chrome [35 38 52] :surface-panel [41 44 60] :surface [48 52 70]
            :fill-muted [65 69 89] :fill [81 87 109] :fill-strong [98 104 128]
            :text-faint [115 121 148] :text-muted [165 173 206]
            :text-secondary [181 191 226] :text-primary [198 208 245]
            :accent [140 170 238] :accent-muted [186 187 241]
            :danger [231 130 132] :success [166 209 137] :warning [229 200 144]
            :border [65 69 89] :tab-active [41 44 60] :tab-hover [35 38 52]
            :selection [65 69 89]}
   :syntax {:keyword [202 158 230] :string [166 209 137] :comment [115 121 148]
            :type [140 170 238] :function [239 159 118] :variable [198 208 245]
            :constant [229 200 144] :operator [153 209 219]
            :punctuation [165 173 206] :error [231 130 132] :warning [239 159 118]}
   :terminal {:fg [198 208 245] :bg [48 52 70] :cursor [198 208 245]
              :ansi [[65 69 89] [231 130 132] [166 209 137] [229 200 144]
                     [140 170 238] [202 158 230] [129 200 190] [198 208 245]
                     [115 121 148] [231 130 132] [166 209 137] [229 200 144]
                     [140 170 238] [202 158 230] [129 200 190] [198 208 245]]}})

(theme/define
  {:name "catppuccin-latte" :label "Catppuccin Latte" :mode "light" :aliases ["latte"]
   :chrome {:chrome [220 224 235] :surface-panel [204 208 218] :surface [239 241 245]
            :fill-muted [188 192 204] :fill [172 176 190] :fill-strong [150 155 170]
            :text-faint [140 143 161] :text-muted [92 95 119]
            :text-secondary [76 79 105] :text-primary [48 52 70]
            :accent [30 102 245] :accent-muted [114 135 253]
            :danger [210 15 57] :success [64 160 43] :warning [223 142 29]
            :border [188 192 204] :tab-active [230 233 239] :tab-hover [220 224 232]
            :selection [188 202 226]}
   :syntax {:keyword [136 57 239] :string [64 160 43] :comment [140 143 161]
            :type [30 102 245] :function [254 100 11] :variable [76 79 105]
            :constant [223 142 29] :operator [4 165 229]
            :punctuation [92 95 119] :error [210 15 57] :warning [254 100 11]}
   :terminal {:fg [76 79 105] :bg [239 241 245] :cursor [76 79 105]
              :ansi [[92 95 119] [210 15 57] [64 160 43] [223 142 29]
                     [30 102 245] [234 118 203] [23 146 153] [172 176 190]
                     [108 111 133] [210 15 57] [64 160 43] [223 142 29]
                     [30 102 245] [234 118 203] [23 146 153] [188 192 204]]}})
