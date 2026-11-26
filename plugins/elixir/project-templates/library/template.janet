(template/define
  {:id "elixir.library"
   :name "Elixir Library (Mix)"
   :description "A Mix library package with ExUnit suite and mix compile/test wired up. Module names derive from the project name (CamelCase)."
   :category "library"
   :language "elixir"
   :source "."
   :toolchain "elixir.mix"
   :variables {:elixir_version {:type "choice"
                                :default "1.18"
                                :choices ["1.16" "1.17" "1.18"]
                                :description "Elixir version constraint"}}})
