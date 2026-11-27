# Kotlin language configuration.

(option/set "kotlin-indent-width" "4")
(option/set "kotlin-indent-style" "space")
(option/set "kotlin-comment-prefix" "// ")
(option/set "kotlin-lsp-command" "kotlin-language-server")
(option/set "kotlin-lsp-init-options"
  "{\"inlayHints\":{\"typeHints\":true,\"parameterHints\":true,\"chainedHints\":true}}")
(option/set "kotlin-max-line-length" "120")

# Format with ktlint before every save of a Kotlin buffer
(option/set "kotlin-format-on-save" "false")
