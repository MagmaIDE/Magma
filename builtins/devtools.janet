# Executable .http client and Test Explorer commands.

(command/define "http-run-at-cursor"
  (fn [&]
    (def buf (buffer/current))
    (if (nil? buf)
      (editor/log-message "HTTP: no active buffer")
      (do
        (def raw (buffer/slice buf 0 (buffer/len buf)))
        (def line (buffer/line-of buf (buffer/cursor buf)))
        (def req (http/request-at-line raw line))
        (if (nil? req)
          (editor/log-message "HTTP: no request found at cursor")
          (do
            (def method (get req :method "GET"))
            (def url (get req :url ""))
            (editor/log-message (string "HTTP " method " " url))
            (if (= method "POST")
              (net/http-post url (get req :body ""))
              (net/http-get url))))))))

(command/define "test-discover-current"
  (fn [&]
    (def buf (buffer/current))
    (if (nil? buf)
      (editor/log-message "Tests: no active buffer")
      (do
        (def items (test/discover-buffer buf))
        (editor/log-message
          (string "Discovered " (length items) " test(s) in " (buffer/name buf)))))))
