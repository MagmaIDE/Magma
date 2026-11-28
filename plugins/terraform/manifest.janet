# Terraform language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Terraform: highlighting, completion, LSP,
# major mode, formatting, and CLI toolchains.
(plugin/define
  {:name "terraform"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["terraform"]
   :extensions {"terraform" ["tf" "tfvars"]}
   :lsp {"terraform" {:markers ["*.tf" ".terraform"] :single-file true :args ["serve"]}}
   :toolchain {:id "terraform.cli"
               :language "terraform"
               :detect ["*.tf"]
               :lifecycle ["init" "check" "plan" "format" "lint"]
               :actions {"init"   {:program "terraform" :args ["init"]}
                         "check"  {:program "terraform" :args ["validate"]}
                         "plan"   {:program "terraform" :args ["plan"]}
                         "format" {:program "terraform" :args ["fmt" "-recursive"]}
                         "lint"   {:program "tflint" :args []}}
               :options [{:key "var-file" :label "Var file" :description "Variable definitions file (-var-file=...)" :kind "str" :apply {:prefix "-var-file="} :actions ["plan"]}
                         {:key "target" :label "Target resource" :description "Limit plan to a resource address (-target=...)" :kind "str" :apply {:prefix "-target="} :actions ["plan"]}
                         {:key "no-color" :label "No color" :description "Disable ANSI color output (-no-color)" :kind "bool" :default "false" :apply {:flag "-no-color"} :actions ["init" "check" "plan"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to terraform" :kind "str" :apply :split-args}]}
   # The shipped grammar is the HCL one; its C entry point keeps the
   # upstream name (see grammars.toml).
   :grammar-symbols {"terraform" "tree_sitter_hcl"}
   :capabilities [:process-execution :editor-access]})
