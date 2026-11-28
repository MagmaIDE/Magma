# Gruvbox — the six official flavors from morhetz/gruvbox: dark and light,
# each with hard, medium, and soft backgrounds.  Dark syntax uses the
# bright (bold) ramp; light syntax uses the faded one, as upstream does.
# "gruvbox" alone resolves to the dark medium flavor.

(theme/define
  {:name "gruvbox-dark" :label "Gruvbox Dark" :mode "dark"
   :aliases ["gruvbox" "gruvbox-dark-medium"]
   :chrome {:chrome [29 32 33] :surface-panel [50 48 47] :surface [40 40 40]
            :fill-muted [60 56 54] :fill [80 73 69] :fill-strong [102 92 84]
            :text-faint [124 111 100] :text-muted [146 131 116]
            :text-secondary [168 153 132] :text-primary [235 219 178]
            :accent [254 128 25] :accent-muted [214 93 14]
            :danger [251 73 52] :success [184 187 38] :warning [250 189 47]
            :border [60 56 54] :tab-active [50 48 47] :tab-hover [40 40 40]
            :selection [80 73 69]}
   :syntax {:keyword [251 73 52] :string [184 187 38] :comment [146 131 116]
            :type [250 189 47] :function [142 192 124] :variable [235 219 178]
            :constant [211 134 155] :operator [254 128 25]
            :punctuation [168 153 132] :error [251 73 52] :warning [250 189 47]}
   :terminal {:fg [235 219 178] :bg [40 40 40] :cursor [235 219 178]
              :ansi [[40 40 40] [204 36 29] [152 151 26] [215 153 33]
                     [69 133 136] [177 98 134] [104 157 106] [168 153 132]
                     [146 131 116] [251 73 52] [184 187 38] [250 189 47]
                     [131 165 152] [211 134 155] [142 192 124] [235 219 178]]}})

(theme/define
  {:name "gruvbox-dark-hard" :label "Gruvbox Dark Hard" :mode "dark"
   :chrome {:chrome [29 32 33] :surface-panel [40 40 40] :surface [29 32 33]
            :fill-muted [60 56 54] :fill [80 73 69] :fill-strong [102 92 84]
            :text-faint [124 111 100] :text-muted [146 131 116]
            :text-secondary [168 153 132] :text-primary [235 219 178]
            :accent [254 128 25] :accent-muted [214 93 14]
            :danger [251 73 52] :success [184 187 38] :warning [250 189 47]
            :border [60 56 54] :tab-active [40 40 40] :tab-hover [29 32 33]
            :selection [80 73 69]}
   :syntax {:keyword [251 73 52] :string [184 187 38] :comment [146 131 116]
            :type [250 189 47] :function [142 192 124] :variable [235 219 178]
            :constant [211 134 155] :operator [254 128 25]
            :punctuation [168 153 132] :error [251 73 52] :warning [250 189 47]}
   :terminal {:fg [235 219 178] :bg [29 32 33] :cursor [235 219 178]
              :ansi [[40 40 40] [204 36 29] [152 151 26] [215 153 33]
                     [69 133 136] [177 98 134] [104 157 106] [168 153 132]
                     [146 131 116] [251 73 52] [184 187 38] [250 189 47]
                     [131 165 152] [211 134 155] [142 192 124] [235 219 178]]}})

(theme/define
  {:name "gruvbox-dark-soft" :label "Gruvbox Dark Soft" :mode "dark"
   :chrome {:chrome [29 32 33] :surface-panel [60 56 54] :surface [50 48 47]
            :fill-muted [60 56 54] :fill [80 73 69] :fill-strong [102 92 84]
            :text-faint [124 111 100] :text-muted [146 131 116]
            :text-secondary [168 153 132] :text-primary [235 219 178]
            :accent [254 128 25] :accent-muted [214 93 14]
            :danger [251 73 52] :success [184 187 38] :warning [250 189 47]
            :border [60 56 54] :tab-active [60 56 54] :tab-hover [50 48 47]
            :selection [80 73 69]}
   :syntax {:keyword [251 73 52] :string [184 187 38] :comment [146 131 116]
            :type [250 189 47] :function [142 192 124] :variable [235 219 178]
            :constant [211 134 155] :operator [254 128 25]
            :punctuation [168 153 132] :error [251 73 52] :warning [250 189 47]}
   :terminal {:fg [235 219 178] :bg [50 48 47] :cursor [235 219 178]
              :ansi [[40 40 40] [204 36 29] [152 151 26] [215 153 33]
                     [69 133 136] [177 98 134] [104 157 106] [168 153 132]
                     [146 131 116] [251 73 52] [184 187 38] [250 189 47]
                     [131 165 152] [211 134 155] [142 192 124] [235 219 178]]}})

(theme/define
  {:name "gruvbox-light" :label "Gruvbox Light" :mode "light"
   :aliases ["gruvbox-light-medium"]
   :chrome {:chrome [235 219 178] :surface-panel [235 219 178] :surface [251 241 199]
            :fill-muted [213 196 161] :fill [189 174 147] :fill-strong [168 153 132]
            :text-faint [146 131 116] :text-muted [124 111 100]
            :text-secondary [102 92 84] :text-primary [60 56 54]
            :accent [175 58 3] :accent-muted [214 93 14]
            :danger [157 0 6] :success [121 116 14] :warning [181 118 20]
            :border [213 196 161] :tab-active [235 219 178] :tab-hover [251 241 199]
            :selection [213 196 161]}
   :syntax {:keyword [157 0 6] :string [121 116 14] :comment [146 131 116]
            :type [181 118 20] :function [66 123 88] :variable [60 56 54]
            :constant [143 63 113] :operator [175 58 3]
            :punctuation [124 111 100] :error [157 0 6] :warning [181 118 20]}
   :terminal {:fg [60 56 54] :bg [251 241 199] :cursor [60 56 54]
              :ansi [[251 241 199] [204 36 29] [152 151 26] [215 153 33]
                     [69 133 136] [177 98 134] [104 157 106] [124 111 100]
                     [146 131 116] [157 0 6] [121 116 14] [181 118 20]
                     [7 102 120] [143 63 113] [66 123 88] [60 56 54]]}})

(theme/define
  {:name "gruvbox-light-hard" :label "Gruvbox Light Hard" :mode "light"
   :chrome {:chrome [235 219 178] :surface-panel [235 219 178] :surface [249 245 215]
            :fill-muted [213 196 161] :fill [189 174 147] :fill-strong [168 153 132]
            :text-faint [146 131 116] :text-muted [124 111 100]
            :text-secondary [102 92 84] :text-primary [60 56 54]
            :accent [175 58 3] :accent-muted [214 93 14]
            :danger [157 0 6] :success [121 116 14] :warning [181 118 20]
            :border [213 196 161] :tab-active [235 219 178] :tab-hover [249 245 215]
            :selection [213 196 161]}
   :syntax {:keyword [157 0 6] :string [121 116 14] :comment [146 131 116]
            :type [181 118 20] :function [66 123 88] :variable [60 56 54]
            :constant [143 63 113] :operator [175 58 3]
            :punctuation [124 111 100] :error [157 0 6] :warning [181 118 20]}
   :terminal {:fg [60 56 54] :bg [249 245 215] :cursor [60 56 54]
              :ansi [[251 241 199] [204 36 29] [152 151 26] [215 153 33]
                     [69 133 136] [177 98 134] [104 157 106] [124 111 100]
                     [146 131 116] [157 0 6] [121 116 14] [181 118 20]
                     [7 102 120] [143 63 113] [66 123 88] [60 56 54]]}})

(theme/define
  {:name "gruvbox-light-soft" :label "Gruvbox Light Soft" :mode "light"
   :chrome {:chrome [235 219 178] :surface-panel [235 219 178] :surface [242 229 188]
            :fill-muted [213 196 161] :fill [189 174 147] :fill-strong [168 153 132]
            :text-faint [146 131 116] :text-muted [124 111 100]
            :text-secondary [102 92 84] :text-primary [60 56 54]
            :accent [175 58 3] :accent-muted [214 93 14]
            :danger [157 0 6] :success [121 116 14] :warning [181 118 20]
            :border [213 196 161] :tab-active [235 219 178] :tab-hover [242 229 188]
            :selection [213 196 161]}
   :syntax {:keyword [157 0 6] :string [121 116 14] :comment [146 131 116]
            :type [181 118 20] :function [66 123 88] :variable [60 56 54]
            :constant [143 63 113] :operator [175 58 3]
            :punctuation [124 111 100] :error [157 0 6] :warning [181 118 20]}
   :terminal {:fg [60 56 54] :bg [242 229 188] :cursor [60 56 54]
              :ansi [[251 241 199] [204 36 29] [152 151 26] [215 153 33]
                     [69 133 136] [177 98 134] [104 157 106] [124 111 100]
                     [146 131 116] [157 0 6] [121 116 14] [181 118 20]
                     [7 102 120] [143 63 113] [66 123 88] [60 56 54]]}})
