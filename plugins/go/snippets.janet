# Snippets for go — LSP tab-stop syntax, registered language-scoped.
# Accepting a completion or (snippet-expand) inserts the body with live
# tab stops ($1 cycles, $0 is the final cursor position).

(snippet/register "fnc"   "func ${1:name}(${2:args}) ${3:error} {\n\t${0}\n}" "go" "function")
(snippet/register "meth"  "func (${1:r} *${2:Receiver}) ${3:Name}(${4:args}) ${5:error} {\n\t${0}\n}" "go" "method")
(snippet/register "main"  "func main() {\n\t${0}\n}" "go" "main")
(snippet/register "tst"   "func Test${1:Name}(t *testing.T) {\n\t${0}\n}" "go" "test")
(snippet/register "ttst"  "func Test${1:Name}(t *testing.T) {\n\ttests := []struct {\n\t\tname string\n\t}{\n\t\t{name: \"${2:case}\"},\n\t}\n\tfor _, tt := range tests {\n\t\tt.Run(tt.name, func(t *testing.T) {\n\t\t\t${0}\n\t\t})\n\t}\n}" "go" "table-driven test")
(snippet/register "bench" "func Benchmark${1:Name}(b *testing.B) {\n\tfor i := 0; i < b.N; i++ {\n\t\t${0}\n\t}\n}" "go" "benchmark")
(snippet/register "err"   "if err != nil {\n\treturn ${1:nil}, err\n}\n${0}" "go" "error return")
(snippet/register "iferr" "if ${1:err} != nil {\n\t${0}\n}" "go" "if err")
(snippet/register "str"   "type ${1:Name} struct {\n\t${0}\n}" "go" "struct")
(snippet/register "iface" "type ${1:Name} interface {\n\t${0}\n}" "go" "interface")
(snippet/register "itr"   "for ${1:i}, ${2:v} := range ${3:xs} {\n\t${0}\n}" "go" "range loop")
(snippet/register "fori"  "for ${1:i} := 0; ${1:i} < ${2:n}; ${1:i}++ {\n\t${0}\n}" "go" "for loop")
(snippet/register "go"    "go func() {\n\t${0}\n}()" "go" "goroutine")
(snippet/register "sel"   "select {\ncase ${1:v} := <-${2:ch}:\n\t${0}\n}" "go" "select")
(snippet/register "def"   "defer ${1:f.Close}()\n${0}" "go" "defer")
(snippet/register "json"  "`json:\"${1:field}\"`${0}" "go" "json struct tag")
(snippet/register "fmtp"  "fmt.Printf(\"${1:%+v}\\n\", ${0})" "go" "fmt.Printf")
(snippet/register "fmte"  "fmt.Errorf(\"${1:failed}: %w\", ${0:err})" "go" "fmt.Errorf wrap")
