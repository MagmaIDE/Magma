# LSP JSON-RPC 2.0 transport over Content-Length framed stdin/stdout.

(import ./json)

(def- debug? (truthy? (os/getenv "JLSP_DEBUG")))

(defn log [& args]
  (when debug?
    (eprint "[jlsp] " ;args)
    (file/flush stderr)))

(defn read-message
  "Read one Content-Length framed JSON-RPC message from stdin, or nil on EOF."
  []
  (var content-len nil)
  (var eof false)
  (while true
    (def line (file/read stdin :line))
    (when (nil? line)
      (set eof true)
      (break))
    (def trimmed (string/trim line))
    (when (= trimmed "")
      (break))
    (when (string/has-prefix? "Content-Length:" trimmed)
      (def raw (string/trim (string/slice trimmed 15)))
      (set content-len (scan-number raw))))
  (when (and (not eof) content-len (> content-len 0))
    (def body (file/read stdin content-len))
    (when (and body (>= (length body) content-len))
      (try
        (json/decode (string body))
        ([err]
          (log "malformed JSON: " err)
          nil)))))

(defn write-message
  "Write one JSON-RPC message to stdout with Content-Length framing."
  [msg]
  (def body (json/encode msg))
  (file/write stdout (string "Content-Length: " (length body) "\r\n\r\n" body))
  (file/flush stdout))

(defn send-response [id result]
  (write-message @{"jsonrpc" "2.0" "id" id "result" (if (nil? result) :null result)}))

(defn send-error [id code message]
  (write-message @{"jsonrpc" "2.0" "id" id "error" @{"code" code "message" message}}))

(defn send-notification [method params]
  (write-message @{"jsonrpc" "2.0" "method" method "params" params}))
