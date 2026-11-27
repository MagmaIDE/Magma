# Snippets for Zig — LSP tab-stop syntax, registered language-scoped.

(snippet/register "main"   "pub fn main() !void {\n    ${0}\n}" "zig" "main function")
(snippet/register "fn"     "fn ${1:name}(${2:args}) ${3:void} {\n    ${0}\n}" "zig" "function")
(snippet/register "pfn"    "pub fn ${1:name}(${2:args}) ${3:void} {\n    ${0}\n}" "zig" "public function")
(snippet/register "str"    "const ${1:Name} = struct {\n    ${0}\n};" "zig" "struct")
(snippet/register "enm"    "const ${1:Name} = enum {\n    ${0}\n};" "zig" "enum")
(snippet/register "uni"    "const ${1:Name} = union(enum) {\n    ${0}\n};" "zig" "tagged union")
(snippet/register "err"    "const ${1:Error} = error{\n    ${0}\n};" "zig" "error set")
(snippet/register "test"   "test \"${1:description}\" {\n    ${0}\n}" "zig" "test block")
(snippet/register "for"    "for (${1:items}) |${2:item}| {\n    ${0}\n}" "zig" "for loop")
(snippet/register "sw"     "switch (${1:val}) {\n    ${2:pat} => ${0},\n    else => unreachable,\n}" "zig" "switch")
(snippet/register "dbg"    "std.debug.print(\"${1:{any}}\\n\", .{${0}});" "zig" "std.debug.print")
(snippet/register "imp"    "const ${1:std} = @import(\"${2:std}\");${0}" "zig" "import")
