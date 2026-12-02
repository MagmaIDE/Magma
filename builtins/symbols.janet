# Symbol indexing hooks — keep the semantic index alive.
#
# The Goto-Symbol dialog, symbol breadcrumb, and go-to-definition are only
# as good as `semantic/index-buffer` input.  These hooks index a buffer when
# it is created and after each save, so navigation never faces an empty
# index.  Buffers without a tree-sitter language are skipped by the kernel.

(event/on "buffer-created"
  (fn [data]
    (def raw (get data :buffer-id))
    (when raw
      (def buf-id (scan-number raw))
      (when buf-id
        # Attach the tree-sitter language first; without it the index
        # call is a no-op.
        (ts/highlight-buffer buf-id)
        (semantic/index-buffer buf-id)))))

(event/on "buffer-after-save"
  (fn [data]
    (def raw (get data :buffer-id))
    (when raw
      (when-let [buf-id (scan-number raw)]
        (semantic/index-buffer buf-id)))))

# ── Navigation: go-to-definition (import resolver → tree-sitter → LSP) ────────

(command/define "goto-definition"
  (fn [sym-arg]
    (def buf (buffer/current))
    (unless buf (break))
    (def sym (if (empty? sym-arg) (buffer/word-under-cursor buf) sym-arg))
    (unless sym
      (editor/echo "No symbol under cursor" "error")
      (break))
    # 1. Import-aware in-house WorkspaceIndex resolution (instant, Dumb-mode-safe).
    (def path (or (buffer/path buf) ""))
    (def resolved (if (> (length path) 0) (index/resolve-definition path sym) @[]))
    (def defs (if (> (length resolved) 0) resolved (semantic/definitions sym)))
    (if (> (length defs) 0)
      (do
        (def hit (in defs 0))
        (def file (if (dictionary? hit) (or (get hit :path) (get hit :file)) (in hit 2)))
        (def line (if (dictionary? hit) (get hit :line) (in hit 3)))
        (when (and file (not= file ""))
          (editor/run-command "open-file" file)
          (when-let [nb (buffer/current)]
            (when-let [off (buffer/line-start-offset nb (or line 0))]
              (buffer/set-cursor nb off))
            (editor/echo (string sym " → " file ":" (+ 1 (or line 0)))))))
      (editor/run-command "lsp-go-to-definition"))))

(command/define "find-references"
  (fn [sym-arg]
    (def buf (buffer/current))
    (unless buf (break))
    (def sym (if (empty? sym-arg) (buffer/word-under-cursor buf) sym-arg))
    (unless sym
      (editor/echo "No symbol under cursor" "error")
      (break))
    (def refs (index/find-references sym))
    (if (> (length refs) 0)
      (let [first-ref (in refs 0)]
        (editor/echo (string (length refs) " references to " sym
                             " (first: " (get first-ref :path "")
                             ":" (+ 1 (get first-ref :line 0)) ")")))
      (editor/echo (string "No indexed references found for " sym)))))
