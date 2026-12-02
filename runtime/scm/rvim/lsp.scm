;; rvim/lsp — native LSP exports and slash-named wrappers (zero Lua bridge).

(require-builtin rvim/lsp)
(require "rvim/schedule")

(provide
  json-null
  lsp-apply-text-edits
  lsp-apply-workspace-edit
  lsp-buf-attach-client!
  lsp-buf-call
  lsp-buf-code-action
  lsp-buf-declaration
  lsp-buf-definition
  lsp-buf-detach-client!
  lsp-buf-document-symbol
  lsp-buf-hover
  lsp-buf-implementation
  lsp-buf-is-attached?
  lsp-buf-references
  lsp-buf-rename
  lsp-buf-request
  lsp-buf-request-all
  lsp-buf-signature-help
  lsp-buf-type-definition
  lsp-buf-version
  lsp-character-offset
  lsp-client-errors
  lsp-client-handler
  lsp-client-is-stopped?
  lsp-client-set-settings!
  lsp-client-wrap-requests!
  lsp-codelens-enable!
  lsp-codelens-enabled?
  lsp-codelens-get
  lsp-codelens-run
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
  lsp-health-check
  lsp-document-color-enable!
  lsp-document-color-enabled?
  lsp-document-color-presentation
  lsp-inlay-hint-enable!
  lsp-inlay-hint-enabled?
  lsp-inlay-hint-get
  lsp-is-enabled?
  lsp-json-null
  lsp-json-null?
  lsp-locations-to-items
  lsp-log-get-level
  lsp-log-write!
  lsp-make-client-capabilities
  lsp-make-formatting-params
  lsp-make-given-range-params
  lsp-make-position-params
  lsp-make-range-params
  lsp-open-floating-preview
  lsp-protocol-table
  lsp-rpc-format-error
  lsp-rpc-response-error
  lsp-semantic-tokens-enable!
  lsp-semantic-tokens-enabled?
  lsp-semantic-tokens-refresh
  lsp-semantic-tokens-start!
  lsp-semantic-tokens-stop!
  lsp-set-log-level!
  lsp-show-document
  lsp-start!
  lsp-status
  lsp-stop-client!
  lsp-str-byteindex
  lsp-str-utfindex
  lsp-symbol-kind-name
  lsp-sync-compute-diff
  lsp-uri-from-bufnr
  lsp-uri-to-bufnr
  lsp-uri-to-fname
  lsp/config
  lsp/enable
  lsp/is-enabled?
  lsp/start
  lsp/start-client
  lsp/stop-client
  lsp/status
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
  lsp/codelens
  lsp/document-color
  lsp/foldclose
  lsp/foldexpr
  lsp/foldtext
  lsp/formatexpr
  lsp/get-log-path
  lsp/health
  lsp/inlay-hint
  lsp/inline-completion
  lsp/linked-editing-range
  lsp/log
  lsp/omnifunc
  lsp/on-type-formatting
  lsp/rpc
  lsp/set-log-level
  lsp/sync
  lsp/tagfunc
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

(define (lsp/status)
  (lsp-status))

(define (lsp/health . rest)
  (if (or (null? rest) (equal? (car rest) "check"))
      (lsp-health-check)
      (error (string-append "lsp/health: unsupported function " (car rest)))))

(define (lsp/log fn-name . args)
  (cond
    [(equal? fn-name "get_filename") (lsp-get-log-path)]
    [(equal? fn-name "get_level") (lsp-log-get-level)]
    [(equal? fn-name "should_log")
     (apply (lambda (level) (>= level (lsp-log-get-level))) args)]
    [(equal? fn-name "set_level") (apply lsp-set-log-level! args)]
    [(or (equal? fn-name "trace")
         (equal? fn-name "debug")
         (equal? fn-name "info")
         (equal? fn-name "warn")
         (equal? fn-name "error"))
     (lsp-log-write! fn-name (if (null? args) "" (car args)))]
    [(equal? fn-name "levels")
     (hash "TRACE" 0 "DEBUG" 1 "INFO" 2 "WARN" 3 "ERROR" 4 "OFF" 5)]
    [else (error (string-append "lsp/log: unsupported function " fn-name))]))

(define (%lsp-rpc-create-read-loop handle-body . callbacks)
  (let* ((feed (lsp-rpc-framer))
         (on-exit (if (pair? callbacks) (car callbacks) #f))
         (on-error (if (and (pair? callbacks) (pair? (cdr callbacks))) (cadr callbacks) #f))
         (report (lambda (message kind)
                   (when (and on-error (not (void? on-error)))
                     (on-error message (hash-get lsp-client-errors kind))))))
    (lambda args
      (let ((err (if (pair? args) (car args) #f))
            (chunk (if (and (pair? args) (pair? (cdr args))) (cadr args) #f)))
        (cond
          ((and err (not (void? err))) (report err "READ_ERROR"))
          ((or (not chunk) (void? chunk))
           (when (and on-exit (not (void? on-exit))) (on-exit)))
          (else
           (for-each (lambda (frame)
                       (if (car frame)
                           (handle-body (cadr frame))
                           (report (cadr frame) "INVALID_SERVER_MESSAGE")))
                     (feed chunk))))))))

(define (lsp/rpc fn-name . args)
  (cond
    [(equal? fn-name "create_read_loop") (apply %lsp-rpc-create-read-loop args)]
    [(equal? fn-name "rpc_response_error") (apply lsp-rpc-response-error args)]
    [(equal? fn-name "format_rpc_error") (apply lsp-rpc-format-error args)]
    [(or (equal? fn-name "client_errors") (equal? fn-name "public_client_errors"))
     lsp-client-errors]
    [else (error (string-append "lsp/rpc: unsupported function " fn-name))]))

(define (lsp/sync fn-name . args)
  (cond
    [(equal? fn-name "compute_diff") (apply lsp-sync-compute-diff args)]
    [else (error (string-append "lsp/sync: unsupported function " fn-name))]))

(define (lsp/omnifunc findstart base)
  (lsp-omnifunc findstart base))

(define (lsp/formatexpr . rest)
  (apply lsp-formatexpr rest))

(define (lsp/tagfunc pattern flags . rest)
  (lsp-tagfunc pattern flags))

(define (lsp/foldexpr . rest)
  (apply lsp-foldexpr rest))

(define (lsp/foldtext . rest)
  (apply lsp-foldtext rest))

(define (lsp/foldclose . rest)
  (apply lsp-foldclose rest))

(define (make-lsp-feature-state default-enabled)
  (let ((global-enabled default-enabled)
        (buf-overrides (hash)))
    (define (filter-bufnr filter)
      (if (hash? filter)
          (hash-try-get filter "bufnr")
          #f))
    (define (is-enabled . rest)
      (let* ((filter (if (pair? rest) (car rest) #f))
             (buf (filter-bufnr filter)))
        (if (and buf (hash-contains? buf-overrides buf))
            (hash-get buf-overrides buf)
            global-enabled)))
    (define (enable . rest)
      (let* ((flag (if (or (null? rest) (void? (car rest))) #t (if (car rest) #t #f)))
             (filter (if (and (pair? rest) (pair? (cdr rest))) (cadr rest) #f))
             (buf (filter-bufnr filter)))
        (if buf
            (set! buf-overrides (hash-insert buf-overrides buf flag))
            (begin
              (set! global-enabled flag)
              (set! buf-overrides (hash))))
        void))
    (hash "is_enabled" is-enabled "enable" enable)))

(define %lsp-document-color-state (make-lsp-feature-state #t))
(define %lsp-codelens-state (make-lsp-feature-state #f))
(define %lsp-on-type-formatting-key #f)

(define (%lsp-on-type-formatting-enable . args)
  (let ((listen? (apply lsp-on-type-formatting-enable! args)))
    (cond
      [(and listen? (not %lsp-on-type-formatting-key))
       (set! %lsp-on-type-formatting-key
             (on-key (lambda (_key typed) (lsp-on-type-formatting-key typed))))]
      [(and (not listen?) %lsp-on-type-formatting-key)
       (on-key #f %lsp-on-type-formatting-key)
       (set! %lsp-on-type-formatting-key #f)]))
  void)

;; `vim.lsp.codelens`: native requests, resolve, `virt_lines` and `run` (`grx`).
;; `clear`/`refresh` keep their deprecated upstream meaning; `display`/`save` are
;; deprecated no-ops upstream too.
(define (lsp/codelens fn-name . args)
  (cond
    [(equal? fn-name "is_enabled") (apply lsp-codelens-enabled? args)]
    [(equal? fn-name "enable") (apply lsp-codelens-enable! args)]
    [(equal? fn-name "get") (apply lsp-codelens-get args)]
    [(equal? fn-name "run") (apply lsp-codelens-run args)]
    [(equal? fn-name "clear")
     (let ((client (if (pair? args) (car args) void))
           (buf (if (and (pair? args) (pair? (cdr args))) (cadr args) void)))
       (lsp-codelens-enable! #f (hash "bufnr" buf "client_id" client)))]
    [(equal? fn-name "refresh")
     (let ((opts (if (pair? args) (car args) (hash))))
       (lsp-codelens-enable! #t (hash "bufnr" (if (hash? opts) (hash-try-get opts "bufnr") void))))]
    [(or (equal? fn-name "display") (equal? fn-name "save") (equal? fn-name "on_codelens")) void]
    [else (error (string-append "lsp/codelens: unsupported function " fn-name))]))

(define (lsp/inlay-hint fn-name . args)
  (cond
    [(equal? fn-name "is_enabled") (apply lsp-inlay-hint-enabled? args)]
    [(equal? fn-name "enable") (apply lsp-inlay-hint-enable! args)]
    [(equal? fn-name "get") (apply lsp-inlay-hint-get args)]
    [else (error (string-append "lsp/inlay-hint: unsupported function " fn-name))]))

(define (lsp/document-color fn-name . args)
  (cond
    [(equal? fn-name "is_enabled") (apply lsp-document-color-enabled? args)]
    [(equal? fn-name "enable") (apply lsp-document-color-enable! args)]
    [(equal? fn-name "color_presentation") (apply lsp-document-color-presentation args)]
    [else (error (string-append "lsp/document-color: unsupported function " fn-name))]))

(define (lsp/inline-completion fn-name . args)
  (cond
    [(equal? fn-name "is_enabled") (apply lsp-inline-completion-enabled? args)]
    [(equal? fn-name "enable") (apply lsp-inline-completion-enable! args)]
    [(equal? fn-name "get") (apply lsp-inline-completion-get! args)]
    [(equal? fn-name "select") (apply lsp-inline-completion-select! args)]
    [else (error (string-append "lsp/inline-completion: unsupported function " fn-name))]))

(define (lsp/linked-editing-range fn-name . args)
  (cond
    [(equal? fn-name "is_enabled") (apply lsp-linked-editing-range-enabled? args)]
    [(equal? fn-name "enable") (apply lsp-linked-editing-range-enable! args)]
    [else (error (string-append "lsp/linked-editing-range: unsupported function " fn-name))]))

(define (lsp/on-type-formatting fn-name . args)
  (cond
    [(equal? fn-name "is_enabled") (apply lsp-on-type-formatting-enabled? args)]
    [(equal? fn-name "enable") (apply %lsp-on-type-formatting-enable args)]
    [else (error (string-append "lsp/on-type-formatting: unsupported function " fn-name))]))

(define (lsp/buf fn-name . args)
  (cond
    [(equal? fn-name "hover") (apply lsp-buf-hover args)]
    [(equal? fn-name "declaration") (apply lsp-buf-declaration args)]
    [(equal? fn-name "definition") (apply lsp-buf-definition args)]
    [(equal? fn-name "implementation") (apply lsp-buf-implementation args)]
    [(equal? fn-name "type_definition") (apply lsp-buf-type-definition args)]
    [(equal? fn-name "rename") (apply lsp-buf-rename args)]
    [(equal? fn-name "document_symbol") (apply lsp-buf-document-symbol args)]
    [(equal? fn-name "references") (apply lsp-buf-references args)]
    [(equal? fn-name "code_action") (apply lsp-buf-code-action args)]
    [(equal? fn-name "signature_help") (apply lsp-buf-signature-help args)]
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
    [(equal? fn-name "enable") (apply lsp-semantic-tokens-enable! args)]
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
    [(equal? fn-name "lookup_section")
     (apply (lambda (settings section)
              (let loop ((value settings) (keys (split-many section ".")))
                (cond
                  ((void? value) lsp-json-null)
                  ((null? keys) value)
                  ((and (hash? value) (hash-contains? value (car keys)))
                   (loop (hash-get value (car keys)) (cdr keys)))
                  (else lsp-json-null))))
            args)]
    [(equal? fn-name "trim_empty_lines") (trim-empty-lines (car args))]
    [else (error (string-append "lsp/util: unsupported function " fn-name))]))
