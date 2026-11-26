# {{project_name}}

A Lua module distributed through LuaRocks (Lua >= {{lua_version}}).

## Build locally

```sh
luarocks make {{project_name}}-dev-1.rockspec
```

## Test

```sh
luarocks test {{project_name}}-dev-1.rockspec
```

or directly with busted:

```sh
busted spec
```
