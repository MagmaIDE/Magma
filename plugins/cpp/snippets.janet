# Snippets for C++ — LSP tab-stop syntax, registered language-scoped.
# Accepting a completion or (snippet-expand) inserts the body with live
# tab stops ($1 cycles, $0 is the final cursor position).

(snippet/register "main"  "int main(int argc, char** argv) {\n    ${0}\n    return 0;\n}" "cpp" "main function")
(snippet/register "fn"    "${1:void} ${2:name}(${3:args}) {\n    ${0}\n}" "cpp" "function")
(snippet/register "mfn"   "${1:void} ${2:Class}::${3:name}(${4:args}) {\n    ${0}\n}" "cpp" "member function")
(snippet/register "cls"   "class ${1:Name} {\npublic:\n    ${1:Name}();\n    ~${1:Name}() = default;\n\nprivate:\n    ${0}\n};" "cpp" "class")
(snippet/register "str"   "struct ${1:Name} {\n    ${0}\n};" "cpp" "struct")
(snippet/register "enm"   "enum class ${1:Name} {\n    ${0}\n};" "cpp" "enum class")
(snippet/register "tpl"   "template <typename ${1:T}>\n${0}" "cpp" "template")
(snippet/register "fori"  "for (std::size_t ${1:i} = 0; ${1:i} < ${2:n}; ++${1:i}) {\n    ${0}\n}" "cpp" "for loop")
(snippet/register "forr"  "for (const auto& ${1:item} : ${2:container}) {\n    ${0}\n}" "cpp" "range-for")
(snippet/register "ns"    "namespace ${1:name} {\n${0}\n}  // namespace ${1:name}" "cpp" "namespace")
(snippet/register "lam"   "[${1:&}](${2:args}) {\n    ${0}\n}" "cpp" "lambda")
(snippet/register "once"  "#pragma once\n\n${0}" "cpp" "pragma once")
(snippet/register "inc"   "#include <${1:iostream}>\n" "cpp" "system include")
(snippet/register "incq"  "#include \"${1:header.hpp}\"\n" "cpp" "local include")
(snippet/register "cout"  "std::cout << ${1:value} << '\\n';${0}" "cpp" "std::cout")
(snippet/register "test"  "TEST(${1:Suite}, ${2:Case}) {\n    ${0}\n}" "cpp" "GoogleTest case")
