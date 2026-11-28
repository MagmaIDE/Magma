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

(defn- maybe-discover-tests [buf-id]
  (when (and buf-id (number? buf-id))
    (def name (or (buffer/path buf-id) (buffer/name buf-id) ""))
    (when (or (string/find "test" name) (string/find "spec" name))
      (def mode (or (buffer/major-mode buf-id) ""))
      (def lang
        (if (string/has-suffix? "-mode" mode)
          (string/slice mode 0 (- (length mode) 5))
          mode))
      (when (> (length lang) 0)
        (test/discover-buffer buf-id lang)))))

(event/on "buffer-saved"
  (fn [data] (maybe-discover-tests (get data :buffer))))
