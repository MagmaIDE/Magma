rockspec_format = "3.0"

package = "{{project_name}}"
version = "dev-1"

source = {
  url = "git+https://github.com/example/{{project_name}}.git"
}

dependencies = {
  "lua >= {{lua_version}}"
}

test_dependencies = {
  "busted"
}

build = {
  type = "builtin",
  modules = {
    ["{{project_name}}"] = "src/{{project_name}}.lua"
  }
}
