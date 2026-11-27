# Snippets for Java — LSP tab-stop syntax, registered language-scoped.
# Accepting a completion or (snippet-expand) inserts the body with live
# tab stops ($1 cycles, $0 is the final cursor position).

(snippet/register "main"  "public static void main(String[] args) {\n    ${0}\n}" "java" "main method")
(snippet/register "cls"   "public class ${1:Name} {\n    ${0}\n}" "java" "class")
(snippet/register "rec"   "public record ${1:Name}(${2:String field}) {\n    ${0}\n}" "java" "record")
(snippet/register "int"   "public interface ${1:Name} {\n    ${0}\n}" "java" "interface")
(snippet/register "enm"   "public enum ${1:Name} {\n    ${0}\n}" "java" "enum")
(snippet/register "fn"    "public ${1:void} ${2:name}(${3:args}) {\n    ${0}\n}" "java" "method")
(snippet/register "sop"   "System.out.println(${1:value});${0}" "java" "println")
(snippet/register "fori"  "for (int ${1:i} = 0; ${1:i} < ${2:n}; ${1:i}++) {\n    ${0}\n}" "java" "for loop")
(snippet/register "fore"  "for (${1:var} ${2:item} : ${3:items}) {\n    ${0}\n}" "java" "for-each loop")
(snippet/register "try"   "try {\n    ${1}\n} catch (${2:Exception} ${3:e}) {\n    ${0}\n}" "java" "try/catch")
(snippet/register "test"  "@Test\nvoid ${1:shouldWork}() {\n    ${0}\n}" "java" "JUnit test")
(snippet/register "sw"    "switch (${1:expr}) {\n    case ${2:VAL} -> ${0};\n    default -> throw new IllegalStateException();\n}" "java" "switch expression")
