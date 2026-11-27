# Elixir language configuration.

(option/set "elixir-indent-width" "2")
(option/set "elixir-indent-style" "space")
(option/set "elixir-comment-prefix" "# ")
(option/set "elixir-lsp-command" "elixir-ls")
(option/set "elixir-lsp-init-options"
  "{\"elixirLS\":{\"dialyzerEnabled\":true,\"fetchDeps\":false,\"suggestSpecs\":true}}")
(option/set "elixir-max-line-length" "98")

# Format with mix format before every save of an Elixir buffer
(option/set "elixir-format-on-save" "false")
