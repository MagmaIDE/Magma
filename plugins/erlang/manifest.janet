# Erlang language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about erlang: highlighting, completion,
# major mode.
(plugin/define
  {:name "erlang"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["erlang"]
   :extensions {"erlang" ["erl" "hrl"]}
   :lsp {"erlang" {:markers ["rebar.config"]}}
   :toolchain {:id "erlang.rebar3"
               :language "erlang"
               :detect ["rebar.config"]
               :actions {"build" {:program "rebar3" :args ["compile"]}
                         "test"  {:program "rebar3" :args ["eunit"]}
                         "run"   {:program "rebar3" :args ["shell"]}
                         "clean" {:program "rebar3" :args ["clean"]}}}
   :capabilities [:process-execution :editor-access]})
