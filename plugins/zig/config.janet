# Zig language configuration.

(option/set "zig-indent-width" "4")
(option/set "zig-indent-style" "space")
(option/set "zig-comment-prefix" "// ")
(option/set "zig-lsp-command" "zls")
(option/set "zig-lsp-init-options"
  "{\"enable_inlay_hints\":true,\"inlay_hints_show_parameter_name\":true,\"inlay_hints_show_variable_type_hints\":true}")
(option/set "zig-max-line-length" "100")

# Format with zig fmt before every save of a Zig buffer
(option/set "zig-format-on-save" "false")
