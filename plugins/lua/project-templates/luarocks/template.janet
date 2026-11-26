(template/define
  {:id "lua.luarocks"
   :name "Lua Library (LuaRocks)"
   :description "A LuaRocks-packaged Lua module with a dev rockspec, busted spec suite, and luarocks make / busted test flow."
   :category "library"
   :language "lua"
   :source "."
   :variables {:lua_version {:type "choice"
                             :default "5.4"
                             :choices ["5.3" "5.4"]
                             :description "Lua version constraint in the rockspec"}}})
