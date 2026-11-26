;; rvim/keymap — Keymap facade over rvim/api (zero Lua bridge).

(require-builtin rvim/api)

(provide
  keymap/set
  keymap/del)

(define (normalize-modes mode)
  (cond
    ((string? mode) (list mode))
    ((list? mode) mode)
    ((vector? mode) (vector->list mode))
    (else (error! "keymap: mode must be a string, list, or vector of strings"))))

(define (resolve-buffer opts)
  (if (and (hash? opts) (hash-contains? opts "buffer"))
      (let ((b (hash-get opts "buffer")))
        (cond
          ((equal? b #t) 0)
          ((integer? b) b)
          ((equal? b #f) #f)
          (else (error! "keymap: buffer option must be boolean or integer"))))
      #f))

(define (prepare-set-opts rhs raw-opts)
  (let* ((base (if (hash? raw-opts) raw-opts (hash)))
         (no-buf (if (hash-contains? base "buffer")
                     (hash-remove base "buffer")
                     base))
         (with-noremap
          (cond
            ((hash-contains? no-buf "remap")
             (let ((remap? (hash-get no-buf "remap")))
               (hash-insert (hash-remove no-buf "remap") "noremap" (not remap?))))
            ((hash-contains? no-buf "noremap")
             no-buf)
            (else
             (hash-insert no-buf "noremap" #t))))
         (with-expr
          (if (and (hash-contains? with-noremap "expr")
                   (hash-get with-noremap "expr")
                   (not (hash-contains? with-noremap "replace_keycodes")))
              (hash-insert with-noremap "replace_keycodes" #t)
              with-noremap)))
    (if (procedure? rhs)
        (hash-insert with-expr "callback" rhs)
        with-expr)))

(define (keymap/set mode lhs rhs . rest)
  (let* ((opts (if (null? rest) (hash) (car rest)))
         (modes (normalize-modes mode))
         (buf (resolve-buffer opts))
         (api-opts (prepare-set-opts rhs opts))
         (rhs-str (if (procedure? rhs) "" rhs)))
    (for-each
      (lambda (m)
        (if buf
            (nvim_buf_set_keymap buf m lhs rhs-str api-opts)
            (nvim_set_keymap m lhs rhs-str api-opts)))
      modes)
    (void)))

(define (keymap/del mode lhs . rest)
  (let* ((opts (if (null? rest) (hash) (car rest)))
         (modes (normalize-modes mode))
         (buf (resolve-buffer opts)))
    (for-each
      (lambda (m)
        (if buf
            (nvim_buf_del_keymap buf m lhs)
            (nvim_del_keymap m lhs)))
      modes)
    (void)))
