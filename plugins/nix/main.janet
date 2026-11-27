# Nix plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "nix" "treesitter")
(semantic/register-provider "nix" "lsp")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "nix-mode"
  {:parent "prog"
   :layers [:nix-mode]
   :setup (fn []
            (def width (option/get "nix-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "nix" {:command "nixpkgs-fmt" :args @[]})

# ── Nix IDE commands ─────────────────────────────────────────────────────────

(command/define "nix-flake-check"
  (fn [&]
    (task/run "nix flake check" "nix" @["flake" "check"])))

(command/define "nix-flake-update"
  (fn [&]
    (task/run "nix flake update" "nix" @["flake" "update"])))

(command/define "nix-doctor"
  (fn [&]
    (def tools ["nix" "nil" "nixd" "nixpkgs-fmt" "alejandra" "statix"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Nix doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :nix-mode)
(keymap/set "space c c" "nix-flake-check" :nix-mode)
(keymap/set "space c u" "nix-flake-update" :nix-mode)
