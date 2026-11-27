# Snippets for Nim — LSP tab-stop syntax, registered language-scoped.

(snippet/register "proc"  "proc ${1:name}(${2:args}): ${3:void} =\n  ${0}" "nim" "proc")
(snippet/register "func"  "func ${1:name}(${2:args}): ${3:void} =\n  ${0}" "nim" "pure func")
(snippet/register "obj"   "type\n  ${1:Name} = object\n    ${2:field}: ${3:string}\n${0}" "nim" "object type")
(snippet/register "main"  "when isMainModule:\n  ${0}" "nim" "main guard")
(snippet/register "for"   "for ${1:item} in ${2:items}:\n  ${0}" "nim" "for loop")
(snippet/register "case"  "case ${1:expr}\nof ${2:val}:\n  ${0}\nelse:\n  discard" "nim" "case")
(snippet/register "test"  "test \"${1:description}\":\n  ${0}" "nim" "unittest block")
(snippet/register "echo"  "echo ${1:value}${0}" "nim" "echo")
