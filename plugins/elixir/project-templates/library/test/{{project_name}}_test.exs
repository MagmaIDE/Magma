defmodule {{module_name}}Test do
  use ExUnit.Case, async: true

  alias {{module_name}}

  test "greets by name" do
    assert {{module_name}}.greet("world") == "Hello, world!"
  end
end
