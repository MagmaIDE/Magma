# Snippets for Elixir — LSP tab-stop syntax, registered language-scoped.

(snippet/register "defm"  "defmodule ${1:MyModule} do\n  ${0}\nend" "elixir" "defmodule")
(snippet/register "def"   "def ${1:name}(${2:args}) do\n  ${0}\nend" "elixir" "def")
(snippet/register "defp"  "defp ${1:name}(${2:args}) do\n  ${0}\nend" "elixir" "defp")
(snippet/register "case"  "case ${1:expr} do\n  {:ok, ${2:val}} ->\n    ${0}\n  {:error, reason} ->\n    {:error, reason}\nend" "elixir" "case")
(snippet/register "with"  "with {:ok, ${1:val}} <- ${2:expr} do\n  ${0}\nend" "elixir" "with")
(snippet/register "cond"  "cond do\n  ${1:cond} ->\n    ${0}\n  true ->\n    :ok\nend" "elixir" "cond")
(snippet/register "test"  "test \"${1:description}\" do\n  ${0}\nend" "elixir" "ExUnit test")
(snippet/register "doc"   "@doc \"\"\"\n${1:Description}\n\"\"\"\n${0}" "elixir" "@doc")
(snippet/register "spec"  "@spec ${1:name}(${2:any()}) :: ${3:any()}\n${0}" "elixir" "@spec")
(snippet/register "io"    "IO.inspect(${1:value}, label: \"${2:dbg}\")${0}" "elixir" "IO.inspect")
