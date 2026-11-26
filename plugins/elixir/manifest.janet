# Elixir language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about elixir: highlighting, completion,
# major mode and formatting.
(plugin/define
  {:name "elixir"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["elixir"]
   :extensions {"elixir" ["ex" "exs"]}
   :lsp {"elixir" {:markers ["mix.exs"]}}
   :toolchain {:id "elixir.mix"
               :language "elixir"
               :detect ["mix.exs"]
               :actions {"build"  {:program "mix" :args ["compile"]}
                         "test"   {:program "mix" :args ["test"]}
                         "run"    {:program "mix" :args ["run"]}
                         "clean"  {:program "mix" :args ["clean"]}
                         "format" {:program "mix" :args ["format"]}}}
   :capabilities [:process-execution :editor-access]})
