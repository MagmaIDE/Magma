# Snippets for OCaml — LSP tab-stop syntax, registered language-scoped.

(snippet/register "let"   "let ${1:name} ${2:args} =\n  ${0}" "ocaml" "let binding")
(snippet/register "letr"  "let rec ${1:name} ${2:args} =\n  ${0}" "ocaml" "recursive let")
(snippet/register "mat"   "match ${1:expr} with\n| ${2:Pat} -> ${0}\n| _ -> ()" "ocaml" "match expression")
(snippet/register "typ"   "type ${1:t} =\n  | ${2:Ctor}\n  ${0}" "ocaml" "variant type")
(snippet/register "rec"   "type ${1:t} = {\n  ${2:field} : ${3:string};\n}" "ocaml" "record type")
(snippet/register "mod"   "module ${1:Name} = struct\n  ${0}\nend" "ocaml" "module")
(snippet/register "sig"   "module type ${1:NAME} = sig\n  ${0}\nend" "ocaml" "module type")
(snippet/register "fun"   "fun ${1:x} -> ${0}" "ocaml" "anonymous function")
(snippet/register "test"  "let%test \"${1:name}\" =\n  ${0}" "ocaml" "ppx_inline_test")
(snippet/register "prn"   "Printf.printf \"${1:%s}\\n\" ${0}" "ocaml" "Printf.printf")
