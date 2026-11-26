# Ayu — the official ayu-colors palette, all three variants.  Colors are
# the resolved values from the ayu spec (keyword #ff8f40-family syntax,
# layered surfaces, 25% selection tint); the legacy "ayu" name rides along
# as an alias of the dark variant.

(theme/define
  {:name "ayu-dark" :label "Ayu Dark" :mode "dark" :aliases ["ayu"]
   :chrome {:chrome [1 1 2] :surface-panel [13 16 23] :surface [16 20 28]
            :fill-muted [22 26 36] :fill [29 36 47] :fill-strong [37 51 64]
            :text-faint [65 73 90] :text-muted [128 138 148]
            :text-secondary [166 172 182] :text-primary [191 189 182]
            :accent [255 180 84] :accent-muted [89 194 255]
            :danger [240 113 120] :success [170 217 76] :warning [255 143 64]
            :border [22 26 36] :tab-active [19 23 32] :tab-hover [16 20 28]
            :selection [25 49 85]}
   :syntax {:keyword [255 143 64] :string [170 217 76] :comment [90 102 115]
            :type [89 194 255] :function [255 180 84] :variable [191 189 182]
            :constant [210 166 255] :operator [242 150 104]
            :punctuation [166 172 182] :error [217 87 87] :warning [255 180 84]}
   :terminal {:fg [191 189 182] :bg [16 20 28] :cursor [255 180 84]
              :ansi [[16 20 28] [240 113 120] [170 217 76] [255 180 84]
                     [89 194 255] [210 166 255] [149 230 203] [191 189 182]
                     [90 102 115] [242 150 104] [213 255 128] [255 205 102]
                     [92 207 230] [223 191 255] [149 230 203] [252 248 236]]}})

(theme/define
  {:name "ayu-mirage" :label "Ayu Mirage" :mode "dark"
   :chrome {:chrome [24 28 38] :surface-panel [31 36 48] :surface [36 41 54]
            :fill-muted [45 52 66] :fill [54 62 76] :fill-strong [63 72 87]
            :text-faint [75 82 98] :text-muted [128 140 155]
            :text-secondary [166 175 188] :text-primary [204 202 194]
            :accent [255 204 102] :accent-muted [92 207 230]
            :danger [242 135 121] :success [135 217 108] :warning [255 166 89]
            :border [45 52 66] :tab-active [40 46 60] :tab-hover [31 36 48]
            :selection [43 71 104]}
   :syntax {:keyword [255 166 89] :string [213 255 128] :comment [110 124 143]
            :type [92 207 230] :function [255 205 102] :variable [204 202 194]
            :constant [223 191 255] :operator [242 158 116]
            :punctuation [166 175 188] :error [255 102 102] :warning [255 166 89]}
   :terminal {:fg [204 202 194] :bg [36 41 54] :cursor [255 204 102]
              :ansi [[36 41 54] [242 135 121] [213 255 128] [255 205 102]
                     [92 207 230] [223 191 255] [149 230 203] [204 202 194]
                     [110 124 143] [242 135 121] [213 255 128] [255 205 102]
                     [92 207 230] [223 191 255] [149 230 203] [254 250 236]]}})

(theme/define
  {:name "ayu-light" :label "Ayu Light" :mode "light"
   :chrome {:chrome [235 238 240] :surface-panel [248 249 250] :surface [252 252 252]
            :fill-muted [239 241 243] :fill [226 229 232] :fill-strong [210 214 218]
            :text-faint [204 209 215] :text-muted [155 160 166]
            :text-secondary [100 106 112] :text-primary [92 97 102]
            :accent [250 133 50] :accent-muted [85 180 212]
            :danger [240 113 113] :success [134 179 0] :warning [235 164 0]
            :border [226 229 232] :tab-active [252 252 252] :tab-hover [246 247 249]
            :selection [215 228 246]}
   :syntax {:keyword [250 133 50] :string [134 179 0] :comment [173 174 177]
            :type [34 164 230] :function [235 164 0] :variable [92 97 102]
            :constant [163 122 204] :operator [242 161 145]
            :punctuation [100 106 112] :error [240 113 113] :warning [235 164 0]}
   :terminal {:fg [92 97 102] :bg [252 252 252] :cursor [250 133 50]
              :ansi [[68 69 71] [240 113 113] [134 179 0] [235 164 0]
                     [34 164 230] [163 122 204] [76 191 153] [92 97 102]
                     [173 174 177] [215 90 90] [134 179 0] [235 164 0]
                     [34 164 230] [163 122 204] [76 191 153] [39 40 42]]}})
