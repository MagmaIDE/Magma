local M = dofile("src/main.lua")

local function check(label, got, want)
  if got ~= want then
    print(("FAIL %s: got %q, want %q"):format(label, tostring(got), tostring(want)))
    os.exit(1)
  end
end

check("greet", M.greet("world"), "Hello, world!")

print("all tests passed")
