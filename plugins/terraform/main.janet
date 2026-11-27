# Terraform plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "terraform" "treesitter")
(semantic/register-provider "terraform" "lsp")

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "terraform-mode"
  {:parent "prog"
   :layers [:terraform-mode]
   :setup (fn []
            (def width (option/get "terraform-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "terraform" {:command "terraform" :args @["fmt" "-"]})

# ── Terraform IDE commands ───────────────────────────────────────────────────

(command/define "terraform-validate"
  (fn [&]
    (task/run "terraform validate" "terraform" @["validate"])))

(command/define "terraform-plan"
  (fn [&]
    (task/run "terraform plan" "terraform" @["plan"])))

(command/define "terraform-init"
  (fn [&]
    (task/run "terraform init" "terraform" @["init"])))

(command/define "terraform-doctor"
  (fn [&]
    (def tools ["terraform" "tofu" "terraform-ls" "tflint"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Terraform doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "space c c" "terraform-validate" :terraform-mode)
(keymap/set "space c p" "terraform-plan" :terraform-mode)
(keymap/set "space c i" "terraform-init" :terraform-mode)
