local M = require("{{project_name}}")

describe("greet", function()
  it("greets by name", function()
    assert.equals("Hello, world!", M.greet("world"))
  end)
end)
