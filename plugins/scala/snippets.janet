# Snippets for Scala — LSP tab-stop syntax, registered language-scoped.

(snippet/register "main"  "@main def ${1:run}(): Unit =\n  ${0}" "scala" "@main entry point")
(snippet/register "def"   "def ${1:name}(${2:args}): ${3:Unit} =\n  ${0}" "scala" "method")
(snippet/register "ccls"  "final case class ${1:Name}(${2:field}: ${3:String})${0}" "scala" "case class")
(snippet/register "obj"   "object ${1:Name}:\n  ${0}" "scala" "object")
(snippet/register "trt"   "trait ${1:Name}:\n  ${0}" "scala" "trait")
(snippet/register "enm"   "enum ${1:Name}:\n  case ${0}" "scala" "enum")
(snippet/register "mat"   "${1:expr} match\n  case ${2:pat} => ${0}\n  case _ => ()" "scala" "match expression")
(snippet/register "for"   "for\n  ${1:x} <- ${2:xs}\nyield ${0}" "scala" "for comprehension")
(snippet/register "test"  "test(\"${1:description}\"):\n  ${0}" "scala" "test case")
(snippet/register "prn"   "println(${1:value})${0}" "scala" "println")
