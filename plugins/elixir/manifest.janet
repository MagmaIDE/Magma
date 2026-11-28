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
                         "doc"    {:program "mix" :args ["docs"]}}
               :options [{:key "mix-env" :label "MIX_ENV" :description "Mix environment (dev, test, prod)" :kind "enum" :default "dev" :choices ["dev" "test" "prod"] :omit-default true :apply {:env "MIX_ENV"} :actions ["build" "test" "run"]}
                         {:key "trace" :label "Trace tests" :description "Run ExUnit tests with detailed trace (--trace)" :kind "bool" :default "false" :apply {:flag "--trace"} :actions ["test"]}
                         {:key "test-filter" :label "Test file/line" :description "Specific test file or path:line" :kind "str" :apply :positional :actions ["test"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to mix" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
