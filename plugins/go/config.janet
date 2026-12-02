# Go language configuration.  Users override these in their init.janet.

(option/set-default "go-indent-width" "4")
(option/set-default "go-indent-style" "tab")
(option/set-default "go-comment-prefix" "// ")
(option/set-default "go-lsp-command" "gopls")

# gopls startup options (JSON): enable semantic tokens, inlay hints,
# staticcheck, placeholders, and common static analyses.
(option/set-default "go-lsp-init-options"
  (string "{\"semanticTokens\":true,"
          "\"staticcheck\":true,"
          "\"usePlaceholders\":true,"
          "\"analyses\":{\"unusedparams\":true,\"nilness\":true,\"shadow\":true,\"unusedwrite\":true},"
          "\"hints\":{\"assignVariableTypes\":true,"
          "\"compositeLiteralFields\":true,"
          "\"compositeLiteralTypes\":true,"
          "\"constantValues\":true,"
          "\"functionTypeParameters\":true,"
          "\"parameterNames\":true,"
          "\"rangeVariableTypes\":true}}"))

# Format with goimports/gofmt before every save of a Go buffer
(option/set-default "go-format-on-save" "false")
