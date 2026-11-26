(template/define
  {:id "elixir.application"
   :name "Elixir Application (Mix)"
   :description "A supervised Mix application: application module, ExUnit suite, and mix compile/test/run wired up. Module names derive from the project name (CamelCase)."
   :category "application"
   :language "elixir"
   :source "."
   :toolchain "elixir.mix"
   :variables {:elixir_version {:type "choice"
                                :default "1.18"
                                :choices ["1.16" "1.17" "1.18"]
                                :description "Elixir version constraint"}}})
