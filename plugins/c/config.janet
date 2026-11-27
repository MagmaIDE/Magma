# C plugin defaults.  Users override these in their init.janet.

# Indentation
(option/set "c-indent-width" "4")
(option/set "c-indent-style" "space")

# Comment prefix for line comments
(option/set "c-comment-prefix" "// ")

# LSP server executable and flags
(option/set "c-lsp-command" "clangd")
(option/set "c-lsp-args"
  "--background-index --clang-tidy --completion-style=detailed --header-insertion=iwyu --compile-commands-dir=build")

# Default C compiler for single-file compile command
(option/set "c-compiler" "cc")

# Directory the CMake run configurations configure, build, and test in
(option/set "c-build-dir" "build")

# Format with clang-format before every save of a C buffer
(option/set "c-format-on-save" "false")
