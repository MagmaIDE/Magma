# Snippets for JavaScript — LSP tab-stop syntax, registered language-scoped.
# Accepting a completion or (snippet-expand) inserts the body with live
# tab stops ($1 cycles, $0 is the final cursor position).

(snippet/register "fn"    "function ${1:name}(${2:args}) {\n  ${0}\n}" "javascript" "function")
(snippet/register "afn"   "const ${1:name} = (${2:args}) => {\n  ${0}\n};" "javascript" "arrow function")
(snippet/register "asfn"  "async function ${1:name}(${2:args}) {\n  ${0}\n}" "javascript" "async function")
(snippet/register "cls"   "export class ${1:Name} {\n  constructor(${2:args}) {\n    ${0}\n  }\n}" "javascript" "class")
(snippet/register "forof" "for (const ${1:item} of ${2:iter}) {\n  ${0}\n}" "javascript" "for-of loop")
(snippet/register "tryc"  "try {\n  ${1}\n} catch (${2:err}) {\n  ${0}\n}" "javascript" "try/catch")
(snippet/register "imp"   "import { ${1:name} } from \"${2:module}\";${0}" "javascript" "named import")
(snippet/register "exp"   "export const ${1:name} = ${0};" "javascript" "named export")
(snippet/register "desc"  "describe(\"${1:suite}\", () => {\n  it(\"${2:does something}\", () => {\n    ${0}\n  });\n});" "javascript" "describe/it block")
(snippet/register "test"  "test(\"${1:description}\", () => {\n  ${0}\n});" "javascript" "test case")
(snippet/register "log"   "console.log(${1:value});${0}" "javascript" "console.log")
(snippet/register "prom"  "new Promise((resolve, reject) => {\n  ${0}\n})" "javascript" "Promise")
