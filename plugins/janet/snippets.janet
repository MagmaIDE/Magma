# Snippets for Janet — LSP tab-stop syntax, registered language-scoped.

(snippet/register "defn"  "(defn ${1:name} [${2:args}]\n  ${0})" "janet" "function")
(snippet/register "defnp" "(defn- ${1:name} [${2:args}]\n  ${0})" "janet" "private function")
(snippet/register "defm"  "(defmacro ${1:name} [${2:args}]\n  ${0})" "janet" "macro")
(snippet/register "let"   "(let [${1:x} ${2:val}]\n  ${0})" "janet" "let binding")
(snippet/register "cond"  "(cond\n  ${1:test} ${2:expr}\n  ${0})" "janet" "cond")
(snippet/register "each"  "(each ${1:item} ${2:items}\n  ${0})" "janet" "each loop")
(snippet/register "try"   "(try\n  ${1}\n  ([err]\n    ${0}))" "janet" "try/catch")
(snippet/register "prn"   "(print ${1:value})${0}" "janet" "print")
