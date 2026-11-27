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
                         "lint"   {:program "tflint" :args []}}}
   # The shipped grammar is the HCL one; its C entry point keeps the
   # upstream name (see grammars.toml).
   :grammar-symbols {"terraform" "tree_sitter_hcl"}
   :capabilities [:process-execution :editor-access]})
