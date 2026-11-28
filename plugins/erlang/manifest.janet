# Erlang language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Erlang: highlighting, completion, LSP,
# major mode, formatting, toolchains, and project templates.
(plugin/define
  {:name "erlang"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["erlang"]
   :extensions {"erlang" ["erl" "hrl"]}
   :lsp {"erlang" {:markers ["rebar.config" "erlang.mk"] :single-file true}}
   :toolchain {:id "erlang.rebar3"
               :language "erlang"
               :detect ["rebar.config"]
               :lifecycle ["clean" "build" "test" "ct" "lint" "format" "run"]
               :actions {"build"  {:program "rebar3" :args ["compile"]}
                         "test"   {:program "rebar3" :args ["eunit"]}
                         "ct"     {:program "rebar3" :args ["ct"]}
                         "lint"   {:program "rebar3" :args ["dialyzer"]}
                         "format" {:program "rebar3" :args ["fmt" "-w"]}
                         "run"    {:program "rebar3" :args ["shell"]}
                         "clean"  {:program "rebar3" :args ["clean"]}}
               :options [{:key "verbose" :label "Verbose tests" :description "Verbose test output (-v)" :kind "bool" :default "false" :apply {:flag "-v"} :actions ["test" "ct"]}
                         {:key "suite" :label "Test suite" :description "Specific EUnit module or CT suite" :kind "str" :apply {:flag-value "--suite"} :actions ["ct"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional flags passed to rebar3" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
