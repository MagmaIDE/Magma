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
                         "format" {:program "stylua" :args ["."]}}}
   :capabilities [:process-execution :editor-access]})
