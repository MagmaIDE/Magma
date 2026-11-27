# Snippets for Dart — LSP tab-stop syntax, registered language-scoped.

(snippet/register "main"  "void main(List<String> args) {\n  ${0}\n}" "dart" "main function")
(snippet/register "fn"    "${1:void} ${2:name}(${3:args}) {\n  ${0}\n}" "dart" "function")
(snippet/register "afn"   "Future<${1:void}> ${2:name}(${3:args}) async {\n  ${0}\n}" "dart" "async function")
(snippet/register "cls"   "class ${1:Name} {\n  const ${1:Name}();\n  ${0}\n}" "dart" "class")
(snippet/register "test"  "test('${1:description}', () {\n  ${0}\n});" "dart" "test case")
(snippet/register "grp"   "group('${1:suite}', () {\n  test('${2:case}', () {\n    ${0}\n  });\n});" "dart" "test group")
(snippet/register "try"   "try {\n  ${1}\n} catch (${2:e}) {\n  ${0}\n}" "dart" "try/catch")
(snippet/register "prn"   "print(${1:value});${0}" "dart" "print")
