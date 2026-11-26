# Tokyo Night — the four official flavors.  The "tokyonight*" spellings
# from the upstream theme ride along as aliases.

(theme/define
  {:name "tokyo-night" :label "Tokyo Night" :mode "dark"
   :aliases ["tokyonight" "tokyo-night-night"]
   :chrome {:chrome [22 22 30] :surface-panel [31 35 53] :surface [26 27 38]
            :fill-muted [36 40 59] :fill [41 46 66] :fill-strong [59 66 97]
            :text-faint [86 95 137] :text-muted [115 122 162]
            :text-secondary [169 177 214] :text-primary [192 202 245]
            :accent [122 162 247] :accent-muted [157 124 216]
            :danger [247 118 142] :success [158 206 106] :warning [224 175 104]
            :border [36 40 59] :tab-active [31 35 53] :tab-hover [26 27 38]
            :selection [51 70 124]}
   :syntax {:keyword [187 154 247] :string [158 206 106] :comment [86 95 137]
            :type [42 195 222] :function [122 162 247] :variable [169 177 214]
            :constant [255 158 100] :operator [137 221 255]
            :punctuation [169 177 214] :error [247 118 142] :warning [224 175 104]}
   :terminal {:fg [169 177 214] :bg [26 27 38] :cursor [192 202 245]
              :ansi [[65 72 104] [247 118 142] [158 206 106] [224 175 104]
                     [122 162 247] [187 154 247] [125 207 255] [169 177 214]
                     [65 72 104] [247 118 142] [158 206 106] [224 175 104]
                     [122 162 247] [187 154 247] [125 207 255] [192 202 245]]}})

(theme/define
  {:name "tokyo-night-storm" :label "Tokyo Night Storm" :mode "dark"
   :aliases ["tokyonight-storm"]
   :chrome {:chrome [28 31 48] :surface-panel [36 40 59] :surface [36 40 59]
            :fill-muted [47 51 77] :fill [53 59 88] :fill-strong [65 72 104]
            :text-faint [86 95 137] :text-muted [115 122 162]
            :text-secondary [169 177 214] :text-primary [192 202 245]
            :accent [122 162 247] :accent-muted [157 124 216]
            :danger [247 118 142] :success [158 206 106] :warning [224 175 104]
            :border [47 51 77] :tab-active [41 46 66] :tab-hover [36 40 59]
            :selection [51 70 124]}
   :syntax {:keyword [187 154 247] :string [158 206 106] :comment [86 95 137]
            :type [42 195 222] :function [122 162 247] :variable [169 177 214]
            :constant [255 158 100] :operator [137 221 255]
            :punctuation [169 177 214] :error [247 118 142] :warning [224 175 104]}
   :terminal {:fg [169 177 214] :bg [36 40 59] :cursor [192 202 245]
              :ansi [[65 72 104] [247 118 142] [158 206 106] [224 175 104]
                     [122 162 247] [187 154 247] [125 207 255] [169 177 214]
                     [65 72 104] [247 118 142] [158 206 106] [224 175 104]
                     [122 162 247] [187 154 247] [125 207 255] [192 202 245]]}})

(theme/define
  {:name "tokyo-night-moon" :label "Tokyo Night Moon" :mode "dark"
   :aliases ["tokyonight-moon"]
   :chrome {:chrome [26 28 42] :surface-panel [41 44 69] :surface [34 36 54]
            :fill-muted [47 51 77] :fill [59 66 97] :fill-strong [68 74 115]
            :text-faint [99 109 166] :text-muted [130 139 184]
            :text-secondary [130 139 184] :text-primary [200 211 245]
            :accent [130 170 255] :accent-muted [192 153 255]
            :danger [255 117 127] :success [195 232 141] :warning [255 199 119]
            :border [47 51 77] :tab-active [41 44 69] :tab-hover [34 36 54]
            :selection [68 74 115]}
   :syntax {:keyword [192 153 255] :string [195 232 141] :comment [99 109 166]
            :type [134 225 252] :function [130 170 255] :variable [130 139 184]
            :constant [255 150 108] :operator [137 221 255]
            :punctuation [130 139 184] :error [255 117 127] :warning [255 199 119]}
   :terminal {:fg [200 211 245] :bg [34 36 54] :cursor [200 211 245]
              :ansi [[68 74 115] [255 117 127] [195 232 141] [255 199 119]
                     [130 170 255] [192 153 255] [134 225 252] [130 139 184]
                     [68 74 115] [255 117 127] [195 232 141] [255 199 119]
                     [130 170 255] [192 153 255] [134 225 252] [200 211 245]]}})

(theme/define
  {:name "tokyo-night-light" :label "Tokyo Night Light" :mode "light"
   :aliases ["tokyo-night-day" "tokyonight-light" "tokyonight-day"]
   :chrome {:chrome [214 216 223] :surface-panel [214 216 223] :surface [230 231 237]
            :fill-muted [200 202 212] :fill [188 190 204] :fill-strong [170 173 190]
            :text-faint [108 110 117] :text-muted [85 90 110]
            :text-secondary [60 65 90] :text-primary [52 59 88]
            :accent [41 89 170] :accent-muted [101 53 157]
            :danger [140 67 81] :success [56 95 13] :warning [143 94 21]
            :border [200 202 212] :tab-active [230 231 237] :tab-hover [220 222 230]
            :selection [188 190 204]}
   :syntax {:keyword [101 53 157] :string [56 95 13] :comment [108 110 117]
            :type [41 89 170] :function [41 89 170] :variable [52 59 88]
            :constant [143 94 21] :operator [52 59 88]
            :punctuation [52 59 88] :error [140 67 81] :warning [143 94 21]}
   :terminal {:fg [52 59 88] :bg [214 216 223] :cursor [52 59 88]
              :ansi [[52 59 88] [140 67 81] [51 99 92] [143 94 21]
                     [41 89 170] [123 67 186] [0 108 134] [112 114 128]
                     [52 59 88] [140 67 81] [51 99 92] [143 94 21]
                     [41 89 170] [123 67 186] [0 108 134] [52 59 88]]}})
