# Snippets for Lua — LSP tab-stop syntax, registered language-scoped.

(snippet/register "fn"    "local function ${1:name}(${2:args})\n  ${0}\nend" "lua" "local function")
(snippet/register "mfn"   "function ${1:M}.${2:name}(${3:args})\n  ${0}\nend" "lua" "module function")
(snippet/register "mod"   "local M = {}\n\n${0}\n\nreturn M" "lua" "module skeleton")
(snippet/register "fori"  "for ${1:i} = 1, ${2:#tbl} do\n  ${0}\nend" "lua" "numeric for")
(snippet/register "forp"  "for ${1:k}, ${2:v} in pairs(${3:tbl}) do\n  ${0}\nend" "lua" "pairs loop")
(snippet/register "forip" "for ${1:i}, ${2:v} in ipairs(${3:tbl}) do\n  ${0}\nend" "lua" "ipairs loop")
(snippet/register "if"    "if ${1:cond} then\n  ${0}\nend" "lua" "if block")
(snippet/register "req"   "local ${1:mod} = require(\"${2:mod}\")${0}" "lua" "require")
(snippet/register "desc"  "describe(\"${1:suite}\", function()\n  it(\"${2:works}\", function()\n    ${0}\n  end)\nend)" "lua" "busted spec")
(snippet/register "prn"   "print(${1:value})${0}" "lua" "print")
