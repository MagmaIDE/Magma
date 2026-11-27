# Snippets for Terraform — LSP tab-stop syntax, registered language-scoped.

(snippet/register "res"   "resource \"${1:aws_instance}\" \"${2:main}\" {\n  ${0}\n}" "terraform" "resource block")
(snippet/register "data"  "data \"${1:aws_ami}\" \"${2:main}\" {\n  ${0}\n}" "terraform" "data source")
(snippet/register "var"   "variable \"${1:name}\" {\n  type        = ${2:string}\n  description = \"${3:}\"\n  default     = ${0}\n}" "terraform" "variable")
(snippet/register "out"   "output \"${1:name}\" {\n  value       = ${0}\n  description = \"${2:}\"\n}" "terraform" "output")
(snippet/register "mod"   "module \"${1:name}\" {\n  source = \"${2:./modules/name}\"\n  ${0}\n}" "terraform" "module")
(snippet/register "loc"   "locals {\n  ${1:key} = ${0}\n}" "terraform" "locals")
(snippet/register "prov"  "provider \"${1:aws}\" {\n  region = \"${2:us-east-1}\"\n  ${0}\n}" "terraform" "provider")
