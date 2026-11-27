# Lua language configuration.

(option/set "lua-indent-width" "2")
(option/set "lua-indent-style" "space")
(option/set "lua-comment-prefix" "-- ")
(option/set "lua-lsp-command" "lua-language-server")
(option/set "lua-lsp-init-options"
  "{\"Lua\":{\"hint\":{\"enable\":true},\"telemetry\":{\"enable\":false}}}")
(option/set "lua-max-line-length" "100")

# Format with stylua before every save of a Lua buffer
(option/set "lua-format-on-save" "false")
