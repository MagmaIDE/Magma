# Rust plugin defaults.  Users override these in their init.janet.

# Indentation
(option/set-default "rust-indent-width" "4")
(option/set-default "rust-indent-style" "space")

# Comment prefix for line comments
(option/set-default "rust-comment-prefix" "// ")

# LSP server executable
(option/set-default "rust-lsp-command" "rust-analyzer")

# rust-analyzer startup options (JSON): index eagerly, run build scripts and
# proc macros so generated code resolves, prime caches, `cargo check` for
# diagnostics, and rich inlay hints.  Override in init.janet.
(option/set-default "rust-lsp-init-options"
  (string "{\"cargo\":{\"buildScripts\":{\"enable\":true}},"
          "\"procMacro\":{\"enable\":true},"
          "\"cachePriming\":{\"enable\":true},"
          "\"checkOnSave\":true,"
          "\"check\":{\"command\":\"check\",\"allTargets\":true},"
          "\"inlayHints\":{\"typeHints\":{\"enable\":true},"
          "\"parameterHints\":{\"enable\":true},"
          "\"chainingHints\":{\"enable\":true},"
          "\"closingBraceHints\":{\"enable\":true}}}"))

# Optional rustfmt --edition override; empty lets rustfmt / rustfmt.toml decide
(option/set-default "rust-formatter-edition" "")

# Maximum line length used by format hints
(option/set-default "rust-max-line-length" "100")

# Format with rustfmt before every save of a Rust buffer
(option/set-default "rust-format-on-save" "false")
