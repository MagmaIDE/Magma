# TypeScript language configuration.

(option/set "typescript-indent-width" "2")
(option/set "typescript-indent-style" "space")
(option/set "typescript-comment-prefix" "// ")
(option/set "typescript-lsp-command" "typescript-language-server")
(option/set "typescript-lsp-args" "--stdio")
(option/set "typescript-lsp-init-options"
  (string "{\"preferences\":{"
          "\"includeInlayParameterNameHints\":\"all\","
          "\"includeInlayFunctionLikeReturnTypeHints\":true,"
          "\"includeInlayVariableTypeHints\":true,"
          "\"includeInlayPropertyDeclarationTypeHints\":true}}"))

# Format with prettier before every save of a TypeScript buffer
(option/set "typescript-format-on-save" "false")
