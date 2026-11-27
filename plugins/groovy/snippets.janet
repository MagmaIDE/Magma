# Snippets for Groovy — LSP tab-stop syntax, registered language-scoped.

(snippet/register "def"   "def ${1:name}(${2:args}) {\n    ${0}\n}" "groovy" "method")
(snippet/register "cls"   "class ${1:Name} {\n    ${0}\n}" "groovy" "class")
(snippet/register "each"  "${1:items}.each { ${2:item} ->\n    ${0}\n}" "groovy" "each closure")
(snippet/register "try"   "try {\n    ${1}\n} catch (Exception e) {\n    ${0}\n}" "groovy" "try/catch")
(snippet/register "pipe"  "pipeline {\n    agent any\n    stages {\n        stage('${1:Build}') {\n            steps {\n                ${0}\n            }\n        }\n    }\n}" "groovy" "Jenkinsfile pipeline")
(snippet/register "prn"   "println ${1:value}${0}" "groovy" "println")
