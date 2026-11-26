(template/define
  {:id "elixir.library"
   :name "Elixir Library (Mix)"
   :description "A Mix library package with ExUnit suite and mix compile/test wired up."
   :category "library"
   :language "elixir"
   :source "."
   :toolchain "elixir.mix"
   :variables {:elixir_version {:type "choice"
                                :default "1.18"
                                :choices ["1.16" "1.17" "1.18"]
                                :description "Elixir version constraint"}
               :module_name {:type "text"
                             :default "DemoApp"
                             :required true
                             :description "Elixir module alias (CamelCase, no dashes)"}}})
