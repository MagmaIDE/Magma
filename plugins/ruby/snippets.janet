# Snippets for Ruby — LSP tab-stop syntax, registered language-scoped.

(snippet/register "def"   "def ${1:name}(${2:args})\n  ${0}\nend" "ruby" "method")
(snippet/register "cls"   "class ${1:Name}\n  def initialize(${2:args})\n    ${0}\n  end\nend" "ruby" "class")
(snippet/register "mod"   "module ${1:Name}\n  ${0}\nend" "ruby" "module")
(snippet/register "do"    "do |${1:item}|\n  ${0}\nend" "ruby" "block")
(snippet/register "each"  "${1:items}.each do |${2:item}|\n  ${0}\nend" "ruby" "each loop")
(snippet/register "beg"   "begin\n  ${1}\nrescue ${2:StandardError} => ${3:e}\n  ${0}\nend" "ruby" "begin/rescue")
(snippet/register "case"  "case ${1:expr}\nwhen ${2:val}\n  ${0}\nelse\n  nil\nend" "ruby" "case")
(snippet/register "desc"  "RSpec.describe ${1:Subject} do\n  it \"${2:does something}\" do\n    ${0}\n  end\nend" "ruby" "RSpec describe")
(snippet/register "test"  "def test_${1:name}\n  ${0}\nend" "ruby" "Minitest method")
(snippet/register "puts"  "puts ${1:value}${0}" "ruby" "puts")
