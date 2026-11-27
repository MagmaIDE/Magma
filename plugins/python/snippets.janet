# Snippets for Python — LSP tab-stop syntax, registered language-scoped.
# Accepting a completion or (snippet-expand) inserts the body with live
# tab stops ($1 cycles, $0 is the final cursor position).

(snippet/register "dfn"   "def ${1:name}(${2:args}) -> ${3:None}:\n    ${0}" "python" "typed function")
(snippet/register "adfn"  "async def ${1:name}(${2:args}) -> ${3:None}:\n    ${0}" "python" "async function")
(snippet/register "dcls"  "def ${1:name}(${2:args}):\n    \"\"\"${3:docstring}\"\"\"\n    ${0}" "python" "function with docstring")
(snippet/register "cls"   "class ${1:Name}:\n    def __init__(self${2:, args}) -> None:\n        ${0}" "python" "class")
(snippet/register "dclass" "@dataclass\nclass ${1:Name}:\n    ${2:field}: ${3:str}\n    ${0}" "python" "dataclass")
(snippet/register "main"  "def main() -> None:\n    ${0}\n\n\nif __name__ == \"__main__\":\n    main()" "python" "entry point")
(snippet/register "ifm"   "if __name__ == \"__main__\":\n    ${0}" "python" "main guard")
(snippet/register "try"   "try:\n    ${1}\nexcept ${2:Exception} as ${3:e}:\n    ${0}" "python" "try/except")
(snippet/register "with"  "with ${1:expr} as ${2:var}:\n    ${0}" "python" "context manager")
(snippet/register "forr"  "for ${1:item} in ${2:iterable}:\n    ${0}" "python" "for loop")
(snippet/register "comp"  "[${1:expr} for ${2:item} in ${3:iterable}]${0}" "python" "list comprehension")
(snippet/register "test"  "def test_${1:name}() -> None:\n    ${0}\n    assert True" "python" "pytest function")
(snippet/register "prn"   "print(f\"${1:value}\")${0}" "python" "f-string print")
(snippet/register "imp"   "from ${1:module} import ${0}" "python" "from import")
