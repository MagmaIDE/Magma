# Snippets for Nix — LSP tab-stop syntax, registered language-scoped.

(snippet/register "flake" "{\n  description = \"${1:Project}\";\n\n  inputs.nixpkgs.url = \"github:NixOS/nixpkgs/nixos-unstable\";\n\n  outputs = { self, nixpkgs }:\n    let\n      pkgs = nixpkgs.legacyPackages.${2:x86_64-linux};\n    in {\n      ${0}\n    };\n}" "nix" "flake.nix skeleton")
(snippet/register "let"   "let\n  ${1:x} = ${2:val};\nin\n  ${0}" "nix" "let/in")
(snippet/register "shell" "pkgs.mkShell {\n  packages = with pkgs; [\n    ${0}\n  ];\n}" "nix" "mkShell")
(snippet/register "drv"   "pkgs.stdenv.mkDerivation {\n  pname = \"${1:name}\";\n  version = \"${2:0.1.0}\";\n  src = ./.;\n  ${0}\n}" "nix" "mkDerivation")
(snippet/register "with"  "with pkgs; [ ${0} ]" "nix" "with pkgs list")
