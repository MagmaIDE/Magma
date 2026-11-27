# Snippets for Kotlin — LSP tab-stop syntax, registered language-scoped.
# Accepting a completion or (snippet-expand) inserts the body with live
# tab stops ($1 cycles, $0 is the final cursor position).

(snippet/register "fun"   "fun ${1:name}(${2:args}): ${3:Unit} {\n    ${0}\n}" "kotlin" "function")
(snippet/register "sfun"  "suspend fun ${1:name}(${2:args}): ${3:Unit} {\n    ${0}\n}" "kotlin" "suspend function")
(snippet/register "main"  "fun main(args: Array<String>) {\n    ${0}\n}" "kotlin" "main")
(snippet/register "cls"   "class ${1:Name}(private val ${2:dep}: ${3:String}) {\n    ${0}\n}" "kotlin" "class")
(snippet/register "dcls"  "data class ${1:Name}(\n    val ${2:name}: ${3:String}\n)" "kotlin" "data class")
(snippet/register "scls"  "sealed class ${1:Name} {\n    ${0}\n}" "kotlin" "sealed class")
(snippet/register "obj"   "object ${1:Name} {\n    ${0}\n}" "kotlin" "object")
(snippet/register "when"  "when (${1:expr}) {\n    ${2:pat} -> ${0}\n    else -> Unit\n}" "kotlin" "when expression")
(snippet/register "nul"   "if (${1:x} == null) return ${2:null}\n${0}" "kotlin" "null guard")
(snippet/register "itr"   "for (${1:item} in ${2:items}) {\n    ${0}\n}" "kotlin" "for loop")
(snippet/register "test"  "@Test\nfun ${1:shouldWork}() {\n    ${0}\n}" "kotlin" "test function")
(snippet/register "prn"   "println(${1:value})${0}" "kotlin" "println")
