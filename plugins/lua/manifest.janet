# Lua language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Lua: highlighting, completion, LSP,
# major mode, formatting, toolchains, and project templates.
(plugin/define
  {:name "lua"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["lua"]
   :extensions {"lua" ["lua"]}
   :lsp {"lua" {:markers [".luarc.json" ".luarc.jsonc" ".stylua.toml" "stylua.toml"] :single-file true}}
   :toolchain {:id "lua.toolchain"
               :language "lua"
               :detect [".luarc.json" ".luarc.jsonc" ".busted" "rockspec"]
               :lifecycle ["test" "run" "lint" "format"]
               :actions {"test"   {:program "busted" :args []}
                         "run"    {:program "lua" :args ["main.lua"]}
                         "lint"   {:program "luacheck" :args ["."]}
                         "format" {:program "stylua" :args ["."]}}
               :options [{:key "verbose" :label "Verbose tests" :description "Show detailed busted test output (--verbose)" :kind "bool" :default "false" :apply {:flag "--verbose"} :actions ["test"]}
                         {:key "filter" :label "Test pattern" :description "Filter busted tests by pattern (--filter)" :kind "str" :apply {:flag-value "--filter"} :actions ["test"]}
                         {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to lua/busted" :kind "str" :apply :split-args}]}
   :capabilities [:process-execution :editor-access]})
