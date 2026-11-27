# Snippets for Erlang — LSP tab-stop syntax, registered language-scoped.

(snippet/register "mod"   "-module(${1:name}).\n-export([${2:main/0}]).\n\n${0}" "erlang" "module header")
(snippet/register "fn"    "${1:name}(${2:Args}) ->\n    ${0}." "erlang" "function")
(snippet/register "case"  "case ${1:Expr} of\n    {ok, ${2:Val}} ->\n        ${0};\n    {error, Reason} ->\n        {error, Reason}\nend" "erlang" "case")
(snippet/register "fun"   "fun(${1:X}) -> ${0} end" "erlang" "anonymous fun")
(snippet/register "rec"   "-record(${1:name}, {\n    ${2:field} :: ${3:any()}\n})." "erlang" "record")
(snippet/register "spec"  "-spec ${1:name}(${2:any()}) -> ${3:ok}.\n${0}" "erlang" "type spec")
(snippet/register "test"  "${1:example}_test() ->\n    ?assertEqual(${2:expected}, ${0})." "erlang" "EUnit test")
(snippet/register "io"    "io:format(\"${1:~p}~n\", [${0}])." "erlang" "io:format")
