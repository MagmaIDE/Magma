# Haskell language configuration.

(option/set "haskell-indent-width" "2")
(option/set "haskell-indent-style" "space")
(option/set "haskell-comment-prefix" "-- ")
(option/set "haskell-lsp-command" "haskell-language-server-wrapper")
(option/set "haskell-lsp-args" "--lsp")
(option/set "haskell-lsp-init-options"
  "{\"haskell\":{\"formattingProvider\":\"fourmolu\",\"plugin\":{\"hlint\":{\"diagnosticsOn\":true}}}}")
(option/set "haskell-max-line-length" "80")

# Format with fourmolu before every save of a Haskell buffer
(option/set "haskell-format-on-save" "false")
