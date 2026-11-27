# Scala language configuration.

(option/set "scala-indent-width" "2")
(option/set "scala-indent-style" "space")
(option/set "scala-comment-prefix" "// ")
(option/set "scala-lsp-command" "metals")
(option/set "scala-lsp-init-options"
  "{\"isHttpEnabled\":true,\"statusBarProvider\":\"on\"}")
(option/set "scala-max-line-length" "100")

# Format with scalafmt before every save of a Scala buffer
(option/set "scala-format-on-save" "false")
