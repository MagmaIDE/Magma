# Rust plugin defaults.  Users override these in their init.janet.

# Indentation
(option/set "rust-indent-width" "4")
(option/set "rust-indent-style" "space")

# Comment prefix for line comments
(option/set "rust-comment-prefix" "// ")

# LSP server executable
(option/set "rust-lsp-command" "rust-analyzer")

# rust-analyzer startup options (JSON): index eagerly, run build scripts and
# proc macros so generated code resolves, prime caches, `cargo check` for
# diagnostics, and rich inlay hints.  Override in init.janet.
(option/set "rust-lsp-init-options"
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
(option/set "rust-formatter-edition" "")

# Maximum line length used by format hints
(option/set "rust-max-line-length" "100")

# Format with rustfmt before every save of a Rust buffer
(option/set "rust-format-on-save" "false")
