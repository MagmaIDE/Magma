# Java language configuration.

(option/set "java-indent-width" "4")
(option/set "java-indent-style" "space")
(option/set "java-comment-prefix" "// ")
(option/set "java-lsp-command" "jdtls")
(option/set "java-lsp-init-options"
  "{\"settings\":{\"java\":{\"inlayHints\":{\"parameterNames\":{\"enabled\":\"all\"}},\"signatureHelp\":{\"enabled\":true}}}}")
(option/set "java-max-line-length" "120")

# Format with google-java-format before every save of a Java buffer
(option/set "java-format-on-save" "false")
