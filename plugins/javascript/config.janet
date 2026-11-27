# JavaScript language configuration.

(option/set "javascript-indent-width" "2")
(option/set "javascript-indent-style" "space")
(option/set "javascript-comment-prefix" "// ")
(option/set "javascript-lsp-command" "typescript-language-server")
(option/set "javascript-lsp-args" "--stdio")
(option/set "javascript-lsp-init-options"
  "{\"preferences\":{\"includeInlayParameterNameHints\":\"literals\",\"includeInlayFunctionLikeReturnTypeHints\":true}}")

# Format with prettier before every save of a JavaScript buffer
(option/set "javascript-format-on-save" "false")
