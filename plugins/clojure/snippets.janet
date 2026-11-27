# Snippets for Clojure — LSP tab-stop syntax, registered language-scoped.

(snippet/register "ns"    "(ns ${1:my.app}\n  (:require [${2:clojure.string} :as ${3:str}]))\n\n${0}" "clojure" "namespace")
(snippet/register "defn"  "(defn ${1:name}\n  \"${2:docstring}\"\n  [${3:args}]\n  ${0})" "clojure" "function")
(snippet/register "defnp" "(defn- ${1:name}\n  [${2:args}]\n  ${0})" "clojure" "private function")
(snippet/register "let"   "(let [${1:x} ${2:val}]\n  ${0})" "clojure" "let binding")
(snippet/register "cond"  "(cond\n  ${1:test} ${2:expr}\n  :else ${0})" "clojure" "cond")
(snippet/register "case"  "(case ${1:expr}\n  ${2:val} ${3:res}\n  ${0})" "clojure" "case")
(snippet/register "try"   "(try\n  ${1}\n  (catch Exception e\n    ${0}))" "clojure" "try/catch")
(snippet/register "test"  "(deftest ${1:example}-test\n  (testing \"${2:description}\"\n    (is (= ${3:expected} ${0}))))" "clojure" "deftest")
(snippet/register "prn"   "(println ${1:value})${0}" "clojure" "println")
