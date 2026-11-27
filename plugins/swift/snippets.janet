# Snippets for Swift — LSP tab-stop syntax, registered language-scoped.

(snippet/register "fn"    "func ${1:name}(${2:args}) -> ${3:Void} {\n    ${0}\n}" "swift" "function")
(snippet/register "afn"   "func ${1:name}(${2:args}) async throws -> ${3:Void} {\n    ${0}\n}" "swift" "async throws function")
(snippet/register "str"   "struct ${1:Name}: ${2:Sendable} {\n    ${0}\n}" "swift" "struct")
(snippet/register "cls"   "final class ${1:Name} {\n    ${0}\n}" "swift" "final class")
(snippet/register "enm"   "enum ${1:Name} {\n    case ${0}\n}" "swift" "enum")
(snippet/register "prot"  "protocol ${1:Name} {\n    ${0}\n}" "swift" "protocol")
(snippet/register "ext"   "extension ${1:Type} {\n    ${0}\n}" "swift" "extension")
(snippet/register "grd"   "guard let ${1:val} = ${2:opt} else {\n    ${0}\n}" "swift" "guard let")
(snippet/register "sw"    "switch ${1:expr} {\ncase ${2:pat}:\n    ${0}\ndefault:\n    break\n}" "swift" "switch")
(snippet/register "test"  "@Test func ${1:example}() async throws {\n    ${0}\n}" "swift" "Swift Testing test")
(snippet/register "prn"   "print(${1:value})${0}" "swift" "print")
