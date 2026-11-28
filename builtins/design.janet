# Design token inspection, inline color scanning, and .env profile commands.

(command/define "design-inspect-colors"
  (fn [&]
    (def buf (buffer/current))
    (if (nil? buf)
      (editor/log-message "Design: no active buffer")
      (do
        (def colors (design/scan-colors buf))
        (editor/log-message
          (string "Found " (length colors) " color literal(s) in " (buffer/name buf)))))))

(command/define "design-inspect-tokens"
  (fn [&]
    (def buf (buffer/current))
    (if (nil? buf)
      (editor/log-message "Design: no active buffer")
      (do
        (def raw (buffer/slice buf 0 (buffer/len buf)))
        (def tokens (design/parse-tokens raw))
        (editor/log-message
          (string "Parsed " (length tokens) " design token(s)"))))))
