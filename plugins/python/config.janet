# Python language configuration.

(option/set-default "python-indent-width" "4")
(option/set-default "python-indent-style" "space")
(option/set-default "python-comment-prefix" "# ")
(option/set-default "python-lsp-command" "pylsp")
(option/set-default "python-lsp-init-options"
  "{\"pylsp\":{\"plugins\":{\"pycodestyle\":{\"enabled\":false},\"pyflakes\":{\"enabled\":true},\"mccabe\":{\"enabled\":false}}}}")
(option/set-default "python-interpreter" "python3")
(option/set-default "python-max-line-length" "88")

# Format with black before every save of a Python buffer
(option/set-default "python-format-on-save" "false")
