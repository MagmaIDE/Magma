(template/define
  {:id "lua.application"
   :name "Lua Application"
   :description "A plain Lua application with a Makefile driving run and test targets, interpreter configurable via the LUA variable."
   :category "application"
   :language "lua"
   :source "."
   :variables {:lua_binary {:type "text"
                            :default "lua"
                            :description "Lua interpreter used by the Makefile (lua, lua5.4, luajit …)"}
               :lua_version {:type "choice"
                             :default "5.4"
                             :choices ["5.3" "5.4" "luajit"]
                             :description "Target Lua dialect, documented in the README"}}})
