# Live preview panes, custom file viewers, and dev-server URL detection.

(var *last-dev-server-url* nil)

(command/define "preview-current-file"
  (fn [&]
    (def buf (buffer/current))
    (if (nil? buf)
      (editor/log-message "Preview: no active buffer")
      (do
        (def path (or (buffer/path buf) (buffer/name buf)))
        (def viewer (preview/viewer-for-path path))
        (if (nil? viewer)
          (editor/log-message (string "Preview: no viewer registered for " path))
          (do
            (def kind (get viewer :kind "markdown"))
            (def raw (buffer/slice buf 0 (buffer/len buf)))
            (def content
              (if (= kind "markdown")
                (preview/render-markdown raw)
                raw))
            (def id (preview/open {:kind kind
                                   :title (string (get viewer :title "Preview") " — " (buffer/name buf))
                                   :path path
                                   :content content}))
            (editor/log-message (string "Opened preview #" id " (" kind ")"))))))))

(command/define "preview-web"
  (fn [& args]
    (def url (or (first args) *last-dev-server-url* "http://localhost:3000"))
    (def id (preview/open {:kind "web"
                           :title (string "Web Preview — " url)
                           :url url}))
    (editor/log-message (string "Opened web preview #" id " for " url))))

(event/on "process-output"
  (fn [data]
    (when-let [line (get data :line)]
      (when-let [url (preview/detect-url line)]
        (set *last-dev-server-url* url)
        (status/set-segment "dev-server" (string "Live: " url) "info")))))
