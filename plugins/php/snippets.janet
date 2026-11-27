# Snippets for PHP — LSP tab-stop syntax, registered language-scoped.

(snippet/register "php"   "<?php\n\ndeclare(strict_types=1);\n\n${0}" "php" "PHP strict header")
(snippet/register "fn"    "function ${1:name}(${2:args}): ${3:void}\n{\n    ${0}\n}" "php" "function")
(snippet/register "pubf"  "public function ${1:name}(${2:args}): ${3:void}\n{\n    ${0}\n}" "php" "public method")
(snippet/register "cls"   "class ${1:Name}\n{\n    public function __construct(${2:})\n    {\n        ${0}\n    }\n}" "php" "class")
(snippet/register "int"   "interface ${1:Name}\n{\n    ${0}\n}" "php" "interface")
(snippet/register "fore"  "foreach ($${1:items} as $${2:item}) {\n    ${0}\n}" "php" "foreach loop")
(snippet/register "try"   "try {\n    ${1}\n} catch (\\Throwable $e) {\n    ${0}\n}" "php" "try/catch")
(snippet/register "mat"   "match ($${1:expr}) {\n    ${2:val} => ${0},\n    default => null,\n};" "php" "match expression")
(snippet/register "test"  "public function test${1:Example}(): void\n{\n    ${0}\n}" "php" "PHPUnit test")
(snippet/register "echo"  "echo ${1:value} . PHP_EOL;${0}" "php" "echo")
