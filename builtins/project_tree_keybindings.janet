# Project tree keybindings — `:project-tree` keymap layer.
#
# Active whenever the Project sidebar holds keyboard focus.  Users and plugins
# can rebind any key with `(keymap/set "<key>" "<command>" :project-tree)`.

# Navigation
(keymap/set "up"         "tree-up"          :project-tree)
(keymap/set "down"       "tree-down"        :project-tree)
(keymap/set "shift-up"   "tree-select-up"   :project-tree)
(keymap/set "shift-down" "tree-select-down" :project-tree)
(keymap/set "ctrl-a"     "tree-select-all"  :project-tree)
(keymap/set "k"          "tree-up"          :project-tree)
(keymap/set "j"          "tree-down"        :project-tree)
(keymap/set "right"  "tree-expand"   :project-tree)
(keymap/set "left"   "tree-collapse" :project-tree)
(keymap/set "l"      "tree-expand"   :project-tree)
(keymap/set "h"      "tree-collapse" :project-tree)
(keymap/set "return" "tree-open"     :project-tree)

# File operations
(keymap/set "f2"           "tree-rename"     :project-tree)
(keymap/set "shift-f6"     "tree-rename"     :project-tree)
(keymap/set "r"            "tree-rename"     :project-tree)
(keymap/set "delete"       "tree-delete"     :project-tree)
(keymap/set "backspace"    "tree-delete"     :project-tree)
(keymap/set "d"            "tree-delete"     :project-tree)
(keymap/set "a"            "tree-new-file"   :project-tree)
(keymap/set "ctrl-n"       "tree-new-file"   :project-tree)
(keymap/set "A"            "tree-new-folder" :project-tree)
(keymap/set "ctrl-shift-n" "tree-new-folder" :project-tree)
(keymap/set "y"            "tree-copy-path"  :project-tree)

# Undo / Redo file operations
(keymap/set "ctrl-z"       "tree-undo" :project-tree)
(keymap/set "u"            "tree-undo" :project-tree)
(keymap/set "ctrl-shift-z" "tree-redo" :project-tree)
(keymap/set "ctrl-r"       "tree-redo" :project-tree)

# Filter / Refresh / Escape
(keymap/set "/"      "tree-filter"  :project-tree)
(keymap/set "ctrl-f" "tree-filter"  :project-tree)
(keymap/set "f5"     "tree-refresh" :project-tree)
(keymap/set "esc"    "tree-escape"  :project-tree)

# Focus the project tree from the editor
(keymap/set "ctrl-1" "tree-focus" :editor)
