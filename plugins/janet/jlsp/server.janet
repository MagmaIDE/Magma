# Janet LSP server — document store, workspace lifecycle, and method router.

(import ./rpc)
(import ./reader)
(import ./symbols)
(import ./stdlib)
(import ./scope)
(import ./workspace)
(import ./diagnostics)
(import ./features)
(import ./semantic_tokens)
(import ./refactor)

(defn- uri->path [uri]
  (if (and uri (string/has-prefix? "file://" uri))
    (string/replace-all "%20" " " (string/slice uri 7))
    uri))

(defn- publish-diagnostics [uri diags]
  (def items
    (map (fn [e]
           (def d @{"range" (features/lsp-range [(e :line) (e :col)]
                                                [(e :end-line) (e :end-col)])
                    "severity" (or (e :severity) 1)
                    "source" "jlsp"
                    "message" (e :message)})
           (when (e :tags) (put d "tags" (e :tags)))
           d)
         diags))
  (rpc/send-notification
    "textDocument/publishDiagnostics"
    @{"uri" uri "diagnostics" items}))

(defn- make-server [plugin-dir]
  @{:plugin-dir plugin-dir
    :root nil
    :magma-mode :auto
    :stdlib (stdlib/load-stdlib)
    :magma-api @{}
    :workspace (workspace/make-workspace nil)
    :docs @{}
    :shutdown false})

(defn- update-doc [srv uri text version]
  (def parsed (reader/parse-source text))
  (def defs (symbols/extract-defs (parsed :forms)))
  (def analysis (scope/analyze (parsed :forms)))
  (def path (uri->path uri))
  (workspace/update-open-file! (srv :workspace) path uri defs (parsed :forms))
  (def imported (workspace/resolve-imports (srv :workspace) path (analysis :imports)))
  (def magma? (stdlib/magma-workspace? (srv :root) path (srv :magma-mode)))
  (def document @{:uri uri :path path :text text :version version
                  :forms (parsed :forms) :errors (parsed :errors)
                  :defs defs :analysis analysis :imported imported :magma? magma?})
  (put (srv :docs) uri document)
  (publish-diagnostics uri (diagnostics/compute srv document)))

(defn- handle-initialize [srv id params]
  (def root-uri (or (get params "rootUri") (get params "rootPath")))
  (def root (uri->path root-uri))
  (put srv :root root)
  (when-let [opts (get params "initializationOptions")]
    (when (not (nil? (get opts "magmaApi")))
      (put srv :magma-mode (get opts "magmaApi"))))
  (put srv :magma-api (stdlib/load-magma-api root (srv :plugin-dir)))
  (def ws (workspace/make-workspace root))
  (workspace/index-workspace! ws)
  (put srv :workspace ws)
  (rpc/send-response
    id
    @{"capabilities"
      @{"textDocumentSync" @{"openClose" true "change" 1 "save" true}
        "hoverProvider" true
        "definitionProvider" true
        "referencesProvider" true
        "documentSymbolProvider" true
        "renameProvider" true
        "codeActionProvider" true
        "documentFormattingProvider" true
        "semanticTokensProvider" @{"legend" semantic_tokens/legend "full" true}
        "signatureHelpProvider" @{"triggerCharacters" @["(" " "]}
        "completionProvider" @{"triggerCharacters" @["/" ":" "-"]}}
      "serverInfo" @{"name" "jlsp" "version" "0.3.0"}}))

(defn- dispatch [srv msg]
  (def method (get msg "method"))
  (def id (get msg "id"))
  (def params (or (get msg "params") @{}))
  (case method
    "initialize" (handle-initialize srv id params)
    "initialized" nil
    "shutdown" (do (put srv :shutdown true) (rpc/send-response id nil))
    "exit" (os/exit (if (srv :shutdown) 0 1))
    "textDocument/didOpen"
    (let [td (get params "textDocument")]
      (when td (update-doc srv (get td "uri") (get td "text" "") (get td "version" 0))))
    "textDocument/didChange"
    (let [td (get params "textDocument")
          changes (get params "contentChanges" @[])]
      (when (and td (> (length changes) 0))
        (update-doc srv (get td "uri") (get (last changes) "text" "") (get td "version" 0))))
    "textDocument/didClose"
    (when-let [uri (get-in params ["textDocument" "uri"])]
      (put (srv :docs) uri nil)
      (publish-diagnostics uri @[]))
    "textDocument/didSave" nil
    "textDocument/hover" (features/handle-hover srv id params)
    "textDocument/definition" (features/handle-definition srv id params)
    "textDocument/references" (features/handle-references srv id params)
    "textDocument/signatureHelp" (features/handle-signature-help srv id params)
    "textDocument/documentSymbol" (features/handle-document-symbols srv id params)
    "textDocument/completion" (features/handle-completion srv id params)
    "textDocument/semanticTokens/full" (semantic_tokens/handle srv id params)
    "textDocument/rename" (refactor/handle-rename srv id params)
    "textDocument/codeAction" (refactor/handle-code-action srv id params)
    "textDocument/formatting" (refactor/handle-formatting srv id params)
    "$/cancelRequest" nil
    (when (not (nil? id))
      (rpc/send-error id -32601 (string "Method not found: " method)))))

(defn run [plugin-dir]
  (def srv (make-server plugin-dir))
  (while true
    (def msg (rpc/read-message))
    (when (nil? msg) (break))
    (try
      (dispatch srv msg)
      ([err]
        (rpc/log "handler error: " err)
        (when-let [id (get msg "id")]
          (rpc/send-error id -32603 (string err)))))))
