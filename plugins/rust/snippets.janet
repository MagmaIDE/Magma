# Snippets for rust — LSP tab-stop syntax, registered language-scoped.
# Accepting a completion or (snippet-expand) inserts the body with live
# tab stops ($1 cycles, $0 is the final cursor position).

(snippet/register "fn"   "fn ${1:name}(${2:args}) {\n    ${0}\n}" "rust" "function")
(snippet/register "pfn"  "pub fn ${1:name}(${2:args}) -> ${3:()} {\n    ${0}\n}" "rust" "public function")
(snippet/register "afn"  "async fn ${1:name}(${2:args}) -> ${3:()} {\n    ${0}\n}" "rust" "async function")
(snippet/register "tst"  "#[test]\nfn ${1:name}() {\n    ${0}\n}" "rust" "unit test")
(snippet/register "atst" "#[tokio::test]\nasync fn ${1:name}() {\n    ${0}\n}" "rust" "async tokio test")
(snippet/register "modt" "#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn ${1:it_works}() {\n        ${0}\n    }\n}" "rust" "test module")
(snippet/register "str"  "struct ${1:Name} {\n    ${0}\n}" "rust" "struct")
(snippet/register "enm"  "enum ${1:Name} {\n    ${0}\n}" "rust" "enum")
(snippet/register "trt"  "trait ${1:Name} {\n    ${0}\n}" "rust" "trait")
(snippet/register "imp"  "impl ${1:Name} {\n    ${0}\n}" "rust" "impl block")
(snippet/register "impt" "impl ${1:Trait} for ${2:Type} {\n    ${0}\n}" "rust" "trait impl")
(snippet/register "der"  "#[derive(${1:Debug, Clone})]\n${0}" "rust" "derive attribute")
(snippet/register "mch"  "match ${1:expr} {\n    ${2:pattern} => ${0},\n}" "rust" "match")
(snippet/register "ifl"  "if let ${1:Some(val)} = ${2:expr} {\n    ${0}\n}" "rust" "if let")
(snippet/register "lete" "let ${1:Some(val)} = ${2:expr} else {\n    ${0}\n};" "rust" "let else")
(snippet/register "itr"  "for ${1:item} in ${2:iter} {\n    ${0}\n}" "rust" "for-in loop")
(snippet/register "prn"  "println!(\"${1:{:?}}\", ${0});" "rust" "println!")
(snippet/register "dbg"  "dbg!(${0});" "rust" "dbg!")
