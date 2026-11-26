local M = {}

function M.greet(name)
  return "Hello, " .. name .. "!"
end

-- Run only when executed directly (`make run`), not when loaded by tests.
if arg and arg[0] and arg[0]:match("main%.lua$") and not arg[0]:match("main_test") then
  print(M.greet(arg[1] or "{{project_name}}"))
end

return M
