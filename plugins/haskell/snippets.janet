# Snippets for Haskell — LSP tab-stop syntax, registered language-scoped.

(snippet/register "mod"   "module ${1:Main} where\n\n${0}" "haskell" "module header")
(snippet/register "main"  "main :: IO ()\nmain = do\n  ${0}" "haskell" "main IO")
(snippet/register "fn"    "${1:name} :: ${2:a -> b}\n${1:name} ${3:x} = ${0}" "haskell" "typed function")
(snippet/register "data"  "data ${1:Name} = ${2:Ctor}\n  deriving (Show, Eq)${0}" "haskell" "data type")
(snippet/register "newt"  "newtype ${1:Name} = ${1:Name} { un${1:Name} :: ${2:Int} }\n  deriving (Show, Eq)${0}" "haskell" "newtype")
(snippet/register "case"  "case ${1:expr} of\n  ${2:Pat} -> ${0}" "haskell" "case expression")
(snippet/register "inst"  "instance ${1:Class} ${2:Type} where\n  ${0}" "haskell" "typeclass instance")
(snippet/register "imp"   "import qualified ${1:Data.Text} as ${2:T}${0}" "haskell" "qualified import")
(snippet/register "spec"  "describe \"${1:suite}\" $\n  it \"${2:works}\" $\n    ${0}" "haskell" "HSpec block")
(snippet/register "lang"  "{-# LANGUAGE ${1:OverloadedStrings} #-}\n${0}" "haskell" "LANGUAGE pragma")
