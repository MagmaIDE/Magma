# Snippets for Perl — LSP tab-stop syntax, registered language-scoped.

(snippet/register "head"  "#!/usr/bin/env perl\nuse strict;\nuse warnings;\nuse feature 'say';\n\n${0}" "perl" "script header")
(snippet/register "pkg"   "package ${1:My::Module};\nuse strict;\nuse warnings;\n\n${0}\n\n1;" "perl" "package")
(snippet/register "sub"   "sub ${1:name} {\n    my (${2:$self}) = @_;\n    ${0}\n}" "perl" "subroutine")
(snippet/register "fore"  "for my $${1:item} (@${2:items}) {\n    ${0}\n}" "perl" "for loop")
(snippet/register "if"    "if (${1:cond}) {\n    ${0}\n}" "perl" "if block")
(snippet/register "eval"  "eval {\n    ${1}\n};\nif ($@) {\n    ${0}\n}" "perl" "eval error check")
(snippet/register "test"  "use Test::More;\n\n${0}\n\ndone_testing();" "perl" "Test::More file")
(snippet/register "say"   "say ${1:value};${0}" "perl" "say")
