# Nix language configuration.

(option/set "nix-indent-width" "2")
(option/set "nix-indent-style" "space")
(option/set "nix-comment-prefix" "# ")
(option/set "nix-lsp-command" "nil")
(option/set "nix-lsp-init-options"
  "{\"nil\":{\"formatting\":{\"command\":[\"nixpkgs-fmt\"]},\"nix\":{\"flake\":{\"autoArchive\":true}}}}")

# Format with nixpkgs-fmt before every save of a Nix buffer
(option/set "nix-format-on-save" "false")
