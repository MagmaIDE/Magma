# TypeScript language configuration.

(option/set-default "typescript-indent-width" "2")
(option/set-default "typescript-indent-style" "space")
(option/set-default "typescript-comment-prefix" "// ")
(option/set-default "typescript-lsp-command" "typescript-language-server")
(option/set-default "typescript-lsp-args" "--stdio")
(option/set-default "typescript-lsp-init-options"
  (string "{\"preferences\":{"
          "\"includeInlayParameterNameHints\":\"all\","
          "\"includeInlayFunctionLikeReturnTypeHints\":true,"
          "\"includeInlayVariableTypeHints\":true,"
          "\"includeInlayPropertyDeclarationTypeHints\":true}}"))

# Format with prettier before every save of a TypeScript buffer
(option/set-default "typescript-format-on-save" "false")
