# Elixir language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Elixir: highlighting, completion, LSP,
# major mode, formatting, toolchains, and project templates.
(plugin/define
  {:name "elixir"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["elixir"]
   :extensions {"elixir" ["ex" "exs"]}
   :lsp {"elixir" {:markers ["mix.exs"] :single-file true}}
   :toolchain {:id "elixir.mix"
               :language "elixir"
               :detect ["mix.exs"]
               :lifecycle ["deps" "clean" "build" "test" "run" "lint" "format" "doc"]
               :actions {"deps"   {:program "mix" :args ["deps.get"]}
                         "build"  {:program "mix" :args ["compile"]}
                         "test"   {:program "mix" :args ["test"]}
                         "run"    {:program "mix" :args ["run"]}
                         "clean"  {:program "mix" :args ["clean"]}
                         "lint"   {:program "mix" :args ["credo"]}
                         "format" {:program "mix" :args ["format"]}
                         "doc"    {:program "mix" :args ["docs"]}}}
   :capabilities [:process-execution :editor-access]})
