# Snippets for TypeScript — LSP tab-stop syntax, registered language-scoped.
# Accepting a completion or (snippet-expand) inserts the body with live
# tab stops ($1 cycles, $0 is the final cursor position).

(snippet/register "fn"    "function ${1:name}(${2:args}): ${3:void} {\n  ${0}\n}" "typescript" "function")
(snippet/register "afn"   "const ${1:name} = (${2:args}): ${3:void} => {\n  ${0}\n};" "typescript" "arrow function")
(snippet/register "asfn"  "async function ${1:name}(${2:args}): Promise<${3:void}> {\n  ${0}\n}" "typescript" "async function")
(snippet/register "cls"   "export class ${1:Name} {\n  constructor(private readonly ${2:dep}: ${3:Dep}) {}\n  ${0}\n}" "typescript" "class")
(snippet/register "int"   "export interface ${1:Name} {\n  ${2:field}: ${3:string};\n}" "typescript" "interface")
(snippet/register "typ"   "export type ${1:Name} = {\n  ${2:field}: ${3:string};\n};" "typescript" "type alias")
(snippet/register "enm"   "export enum ${1:Name} {\n  ${0}\n}" "typescript" "enum")
(snippet/register "forof" "for (const ${1:item} of ${2:iter}) {\n  ${0}\n}" "typescript" "for-of loop")
(snippet/register "tryc"  "try {\n  ${1}\n} catch (${2:err}) {\n  ${0}\n}" "typescript" "try/catch")
(snippet/register "imp"   "import { ${1:name} } from \"${2:module}\";${0}" "typescript" "named import")
(snippet/register "desc"  "describe(\"${1:suite}\", () => {\n  it(\"${2:does something}\", () => {\n    ${0}\n  });\n});" "typescript" "describe/it block")
(snippet/register "test"  "test(\"${1:description}\", () => {\n  ${0}\n});" "typescript" "test case")
(snippet/register "log"   "console.log(${1:value});${0}" "typescript" "console.log")
