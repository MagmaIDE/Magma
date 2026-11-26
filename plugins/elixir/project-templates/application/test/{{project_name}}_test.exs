defmodule {{project_name:pascal}}Test do
  use ExUnit.Case, async: true

  alias {{project_name:pascal}}

  test "greets by name" do
    assert {{project_name:pascal}}.greet("world") == "Hello, world!"
  end
end
