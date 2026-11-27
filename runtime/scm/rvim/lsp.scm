;; rvim/lsp — native LSP exports and legacy slash-named wrappers.

(require-builtin rvim/lsp)
(require-builtin rvim/bridge)

(provide
  json-null
  lsp-apply-text-edits
  lsp-buf-attach-client!
  lsp-buf-call
  lsp-buf-code-action
  lsp-buf-detach-client!
  lsp-buf-is-attached?
  lsp-buf-references
  lsp-buf-request-all
  lsp-buf-version
  lsp-client-handler
  lsp-client-set-settings!
  lsp-client-wrap-requests!
  lsp-completion-enable!
  lsp-completion-extend-triggers!
  lsp-completion-get
  lsp-config!
  lsp-diagnostic-has-refresh?
  lsp-diagnostic-on-diagnostic
  lsp-diagnostic-on-publish
  lsp-diagnostic-on-refresh
  lsp-diagnostic-refresh!
  lsp-enable!
  lsp-error-codes
  lsp-get-client-by-id
  lsp-get-clients
  lsp-get-configs
  lsp-json-null
  lsp-json-null?
  lsp-locations-to-items
  lsp-make-formatting-params
  lsp-make-position-params
  lsp-open-floating-preview
  lsp-semantic-tokens-enabled?
  lsp-show-document
  lsp-start!
  lsp-str-byteindex
  lsp-str-utfindex
  lsp-symbol-kind-name
  lsp-uri-from-bufnr
  lsp-uri-to-fname
  lsp/config
  lsp/enable
  lsp/start
  lsp/get-clients
  lsp/get-client-by-id
  lsp/get-configs
  lsp/buf-attach-client
  lsp/buf-detach-client
  lsp/buf-is-attached?
  lsp/buf-request-all
  lsp/buf
  lsp/completion
  lsp/diagnostic
  lsp/handlers
  lsp/protocol
  lsp/semantic-tokens
  lsp/util)

(define (lsp/config . rest)
  (lua/call "vim.lsp" "config" (apply vector rest)))

(define (lsp/enable . rest)
  (lua/call "vim.lsp" "enable" (apply vector rest)))

(define (lsp/start . rest)
  (lua/call "vim.lsp" "start" (apply vector rest)))

(define (lsp/get-clients . rest)
  (lua/call "vim.lsp" "get_clients" (apply vector rest)))

(define (lsp/get-client-by-id id)
  (lua/call "vim.lsp" "get_client_by_id" (vector id)))

(define (lsp/get-configs)
  (lua/call "vim.lsp" "get_configs" (vector)))

(define (lsp/buf-attach-client bufnr client-id)
  (lua/call "vim.lsp" "buf_attach_client" (vector bufnr client-id)))

(define (lsp/buf-detach-client bufnr client-id)
  (lua/call "vim.lsp" "buf_detach_client" (vector bufnr client-id)))

(define (lsp/buf-is-attached? bufnr client-id)
  (lua/call "vim.lsp" "buf_is_attached" (vector bufnr client-id)))

(define (lsp/buf-request-all bufnr method . rest)
  (lua/call "vim.lsp" "buf_request_all" (apply vector (cons bufnr (cons method rest)))))

(define (lsp/buf fn-name . args)
  (lua/call "vim.lsp.buf" fn-name (apply vector args)))

(define (lsp/completion fn-name . args)
  (lua/call "vim.lsp.completion" fn-name (apply vector args)))

(define (lsp/diagnostic fn-name . args)
  (lua/call "vim.lsp.diagnostic" fn-name (apply vector args)))

(define (lsp/handlers name)
  (lua/get "vim.lsp.handlers" name))

(define (lsp/protocol field)
  (lua/get "vim.lsp.protocol" field))

(define (lsp/semantic-tokens fn-name . args)
  (lua/call "vim.lsp.semantic_tokens" fn-name (apply vector args)))

(define (lsp/util fn-name . args)
  (lua/call "vim.lsp.util" fn-name (apply vector args)))
