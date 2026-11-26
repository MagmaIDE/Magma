import std/unittest
import {{project_name}}

suite "{{project_name}}":
  test "greets by name":
    check greet("world") == "Hello, world!"
