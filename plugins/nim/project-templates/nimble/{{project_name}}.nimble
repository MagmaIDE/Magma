# Package

version       = "0.1.0"
author        = "{{author}}"
description   = "A short description of {{project_name}}."
license       = "{{license}}"
srcDir        = "src"

# Dependencies

requires "nim >= {{nim_version}}.0"

task test, "run tests":
  selfExec "r tests/t{{project_name:snake}}.nim"
