# Snippets for R — LSP tab-stop syntax, registered language-scoped.

(snippet/register "fn"    "${1:name} <- function(${2:x}) {\n  ${0}\n}" "r" "function")
(snippet/register "for"   "for (${1:i} in ${2:seq_along(x)}) {\n  ${0}\n}" "r" "for loop")
(snippet/register "if"    "if (${1:cond}) {\n  ${0}\n}" "r" "if block")
(snippet/register "try"   "tryCatch({\n  ${1}\n}, error = function(e) {\n  ${0}\n})" "r" "tryCatch")
(snippet/register "test"  "test_that(\"${1:description}\", {\n  ${0}\n})" "r" "testthat test")
(snippet/register "lib"   "library(${1:pkg})${0}" "r" "library")
