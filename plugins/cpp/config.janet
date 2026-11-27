# C++ language configuration.

(option/set "cpp-indent-width" "4")
(option/set "cpp-indent-style" "space")
(option/set "cpp-comment-prefix" "// ")
(option/set "cpp-lsp-command" "clangd")
(option/set "cpp-lsp-args" "--background-index --clang-tidy --completion-style=detailed --header-insertion=iwyu")
(option/set "cpp-compiler" "c++")
(option/set "cpp-std" "c++20")
(option/set "cpp-build-dir" "build")

# Format with clang-format before every save of a C++ buffer
(option/set "cpp-format-on-save" "false")
