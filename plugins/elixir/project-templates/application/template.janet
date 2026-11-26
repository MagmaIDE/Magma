(template/define
  {:id "elixir.application"
   :name "Elixir Application (Mix)"
   :description "A supervised Mix application: application module, ExUnit suite, and mix compile/test/run wired up."
   :category "application"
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
