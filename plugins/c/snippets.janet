# Snippets for c — LSP tab-stop syntax, registered language-scoped.
# Accepting a completion or (snippet-expand) inserts the body with live
# tab stops ($1 cycles, $0 is the final cursor position).

(snippet/register "main"  "int main(int argc, char **argv) {\n    ${0}\n    return 0;\n}" "c" "main function")
(snippet/register "fn"    "${1:int} ${2:name}(${3:void}) {\n    ${0}\n}" "c" "function")
(snippet/register "fori"  "for (size_t ${1:i} = 0; ${1:i} < ${2:n}; ${1:i}++) {\n    ${0}\n}" "c" "for loop")
(snippet/register "whi"   "while (${1:cond}) {\n    ${0}\n}" "c" "while loop")
(snippet/register "sw"    "switch (${1:expr}) {\ncase ${2:VAL}:\n    ${0}\n    break;\ndefault:\n    break;\n}" "c" "switch")
(snippet/register "str"   "struct ${1:name} {\n    ${0}\n};" "c" "struct")
(snippet/register "tstr"  "typedef struct {\n    ${0}\n} ${1:Name};" "c" "typedef struct")
(snippet/register "enm"   "typedef enum {\n    ${0}\n} ${1:Name};" "c" "typedef enum")
(snippet/register "ifr"   "if (${1:ptr} == NULL) {\n    return ${2:-1};\n}\n${0}" "c" "null check")
(snippet/register "mal"   "${1:T} *${2:ptr} = malloc(sizeof(*${2:ptr}) * ${3:n});\nif (!${2:ptr}) {\n    return ${4:NULL};\n}\n${0}" "c" "malloc with null check")
(snippet/register "guard" "#ifndef ${1:HEADER_H}\n#define ${1:HEADER_H}\n\n${0}\n\n#endif /* ${1:HEADER_H} */" "c" "header include guard")
(snippet/register "once"  "#pragma once\n\n${0}" "c" "pragma once")
(snippet/register "inc"   "#include <${1:stdio.h}>\n" "c" "system include")
(snippet/register "incq"  "#include \"${1:header.h}\"\n" "c" "local include")
(snippet/register "prn"   "printf(\"${1:%s}\\n\", ${0});" "c" "printf")
(snippet/register "errf"  "fprintf(stderr, \"${1:error: %s}\\n\", ${0});" "c" "fprintf stderr")
