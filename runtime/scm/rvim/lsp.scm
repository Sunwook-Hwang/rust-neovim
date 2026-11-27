;; rvim/lsp — native LSP exports and slash-named wrappers (zero Lua bridge).

(require-builtin rvim/lsp)

(provide
  json-null
  lsp-apply-text-edits
  lsp-apply-workspace-edit
  lsp-buf-attach-client!
  lsp-buf-call
  lsp-buf-code-action
  lsp-buf-detach-client!
  lsp-buf-is-attached?
  lsp-buf-references
  lsp-buf-request
  lsp-buf-request-all
  lsp-buf-version
  lsp-character-offset
  lsp-client-errors
  lsp-client-handler
  lsp-client-is-stopped?
  lsp-client-set-settings!
  lsp-client-wrap-requests!
  lsp-completion-enable!
  lsp-completion-extend-triggers!
  lsp-completion-get
  lsp-config!
  lsp-default-handler
  lsp-diagnostic-get-namespace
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
  lsp-get-log-path
  lsp-get-offset-encoding
  lsp-is-enabled?
  lsp-json-null
  lsp-json-null?
  lsp-locations-to-items
  lsp-make-client-capabilities
  lsp-make-formatting-params
  lsp-make-given-range-params
  lsp-make-position-params
  lsp-make-range-params
  lsp-open-floating-preview
  lsp-protocol-table
  lsp-semantic-tokens-enabled?
  lsp-semantic-tokens-refresh
  lsp-semantic-tokens-start!
  lsp-semantic-tokens-stop!
  lsp-set-log-level!
  lsp-show-document
  lsp-start!
  lsp-stop-client!
  lsp-str-byteindex
  lsp-str-utfindex
  lsp-symbol-kind-name
  lsp-uri-from-bufnr
  lsp-uri-to-bufnr
  lsp-uri-to-fname
  lsp/config
  lsp/enable
  lsp/is-enabled?
  lsp/start
  lsp/start-client
  lsp/stop-client
  lsp/get-clients
  lsp/get-active-clients
  lsp/get-client-by-id
  lsp/get-configs
  lsp/get-buffers-by-client-id
  lsp/for-each-buffer-client
  lsp/buf-attach-client
  lsp/buf-detach-client
  lsp/buf-get-clients
  lsp/buf-is-attached?
  lsp/buf-notify
  lsp/buf-request
  lsp/buf-request-all
  lsp/buf-request-sync
  lsp/client
  lsp/client-errors
  lsp/client-is-stopped?
  lsp/get-log-path
  lsp/set-log-level
  lsp/with
  lsp/buf
  lsp/completion
  lsp/diagnostic
  lsp/handlers
  lsp/protocol
  lsp/semantic-tokens
  lsp/util)

(define (lsp/config . rest)
  (apply lsp-config! rest))

(define (lsp/enable . rest)
  (apply lsp-enable! rest))

(define (lsp/start . rest)
  (apply lsp-start! rest))

(define (lsp/get-clients . rest)
  (apply lsp-get-clients rest))

(define (lsp/get-client-by-id id)
  (lsp-get-client-by-id id))

(define (lsp/get-configs . rest)
  (apply lsp-get-configs rest))

(define (lsp/buf-attach-client bufnr client-id)
  (lsp-buf-attach-client! bufnr client-id))

(define (lsp/buf-detach-client bufnr client-id)
  (lsp-buf-detach-client! bufnr client-id))

(define (lsp/buf-is-attached? bufnr client-id)
  (lsp-buf-is-attached? bufnr client-id))

(define (lsp/buf-request-all bufnr method . rest)
  (apply lsp-buf-request-all (cons bufnr (cons method rest))))

(define (lsp/is-enabled? name)
  (lsp-is-enabled? name))

(define (lsp/start-client . rest)
  (apply lsp-start! rest))

(define (lsp/stop-client . rest)
  (apply lsp-stop-client! rest))

(define (lsp/get-active-clients . rest)
  (apply lsp-get-clients rest))

(define (lsp/buf-get-clients . rest)
  (let ((bufnr (if (null? rest) 0 (car rest))))
    (lsp-get-clients (hash "bufnr" bufnr))))

(define (lsp/get-buffers-by-client-id id)
  (let ((client (lsp-get-client-by-id id)))
    (if client
        (hash-keys->list (hash-get client "attached_buffers"))
        '())))

(define (lsp/for-each-buffer-client bufnr callback)
  (for-each
    (lambda (client)
      (callback client (hash-get client "id") bufnr))
    (lsp-get-clients (hash "bufnr" bufnr))))

(define (lsp/buf-notify bufnr method . rest)
  (let ((params (if (null? rest) #f (car rest)))
        (sent #f))
    (for-each
      (lambda (client)
        (when ((hash-get client "supports_method") method bufnr)
          (when ((hash-get client "notify") method params bufnr)
            (set! sent #t))))
      (lsp-get-clients (hash "bufnr" bufnr)))
    sent))

(define (lsp/buf-request bufnr method . rest)
  (apply lsp-buf-request (cons bufnr (cons method rest))))

(define (lsp/buf-request-sync bufnr method . rest)
  (let ((params (if (pair? rest) (car rest) #f))
        (timeout (if (and (pair? rest) (pair? (cdr rest))) (cadr rest) 1000))
        (clients (lsp-get-clients (hash "bufnr" bufnr)))
        (acc (hash)))
    (if (null? clients)
        #f
        (begin
          (for-each
            (lambda (client)
              (when ((hash-get client "supports_method") method bufnr)
                (let ((resp ((hash-get client "request_sync") method params timeout bufnr)))
                  (when resp
                    (set! acc (hash-insert acc (hash-get client "id") resp))))))
            clients)
          acc))))

(define (lsp/client-errors)
  lsp-client-errors)

(define (lsp/client-is-stopped? id)
  (lsp-client-is-stopped? id))

(define (lsp/client fn-name . args)
  (cond
    [(equal? fn-name "is_stopped") (apply lsp-client-is-stopped? args)]
    [(equal? fn-name "stop") (apply lsp-stop-client! args)]
    [(equal? fn-name "get_by_id") (apply lsp-get-client-by-id args)]
    [(equal? fn-name "errors") lsp-client-errors]
    [else (error (string-append "lsp/client: unsupported function " fn-name))]))

(define (lsp/get-log-path)
  (lsp-get-log-path))

(define (lsp/set-log-level level)
  (lsp-set-log-level! level))

(define (lsp/with handler config)
  (lambda (err result ctx)
    (handler err result ctx config)))

(define (lsp/buf fn-name . args)
  (cond
    [(equal? fn-name "references") (apply lsp-buf-references args)]
    [(equal? fn-name "code_action") (apply lsp-buf-code-action args)]
    [else (error (string-append "lsp/buf: unsupported function " fn-name))]))

(define (lsp/completion fn-name . args)
  (cond
    [(equal? fn-name "enable") (apply lsp-completion-enable! args)]
    [(equal? fn-name "get") (apply lsp-completion-get args)]
    [(equal? fn-name "extend_triggers") (apply lsp-completion-extend-triggers! args)]
    [else (error (string-append "lsp/completion: unsupported function " fn-name))]))

(define (lsp/diagnostic fn-name . args)
  (cond
    [(equal? fn-name "get_namespace") (apply lsp-diagnostic-get-namespace args)]
    [(equal? fn-name "on_publish_diagnostics") (apply lsp-diagnostic-on-publish args)]
    [(equal? fn-name "on_diagnostic") (apply lsp-diagnostic-on-diagnostic args)]
    [(equal? fn-name "on_refresh") (apply lsp-diagnostic-on-refresh args)]
    [(or (equal? fn-name "_refresh") (equal? fn-name "refresh"))
     (apply lsp-diagnostic-refresh! args)]
    [else (error (string-append "lsp/diagnostic: unsupported function " fn-name))]))

(define (lsp/handlers name)
  (lsp-default-handler name))

(define (lsp/protocol field)
  (cond
    [(equal? field "make_client_capabilities") lsp-make-client-capabilities]
    [else (lsp-protocol-table field)]))

(define (lsp/semantic-tokens fn-name . args)
  (cond
    [(equal? fn-name "is_enabled") (apply lsp-semantic-tokens-enabled? args)]
    [(equal? fn-name "start") (apply lsp-semantic-tokens-start! args)]
    [(equal? fn-name "stop") (apply lsp-semantic-tokens-stop! args)]
    [(equal? fn-name "_refresh") (apply lsp-semantic-tokens-refresh args)]
    [else (error (string-append "lsp/semantic-tokens: unsupported function " fn-name))]))

(define (trim-empty-lines lines)
  (define (drop-leading xs)
    (if (and (pair? xs) (equal? (car xs) ""))
        (drop-leading (cdr xs))
        xs))
  (reverse (drop-leading (reverse (drop-leading lines)))))

(define (lsp/util fn-name . args)
  (cond
    [(equal? fn-name "apply_text_edits") (apply lsp-apply-text-edits args)]
    [(equal? fn-name "apply_workspace_edit") (apply lsp-apply-workspace-edit args)]
    [(equal? fn-name "locations_to_items") (apply lsp-locations-to-items args)]
    [(equal? fn-name "make_position_params") (apply lsp-make-position-params args)]
    [(equal? fn-name "make_formatting_params") (apply lsp-make-formatting-params args)]
    [(equal? fn-name "make_range_params") (apply lsp-make-range-params args)]
    [(equal? fn-name "make_given_range_params") (apply lsp-make-given-range-params args)]
    [(equal? fn-name "open_floating_preview") (apply lsp-open-floating-preview args)]
    [(equal? fn-name "show_document") (apply lsp-show-document args)]
    [(equal? fn-name "character_offset") (apply lsp-character-offset args)]
    [(equal? fn-name "_get_offset_encoding") (apply lsp-get-offset-encoding args)]
    [(equal? fn-name "uri_from_bufnr") (apply lsp-uri-from-bufnr args)]
    [(equal? fn-name "uri_to_bufnr") (apply lsp-uri-to-bufnr args)]
    [(equal? fn-name "uri_to_fname") (apply lsp-uri-to-fname args)]
    [(equal? fn-name "trim_empty_lines") (trim-empty-lines (car args))]
    [else (error (string-append "lsp/util: unsupported function " fn-name))]))
