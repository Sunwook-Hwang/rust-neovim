;; rvim/ui — UI select, input, and open facade.
;; ui/select and ui/input use rvim/api directly; ui/open uses transitional rvim/bridge.

(require-builtin rvim/api)
(require-builtin rvim/bridge)

(provide
  ui/select
  ui/input
  ui/open
  ui/set-select-handler!
  ui/set-input-handler!
  ui-select
  ui-input
  ui-open
  ui-select-set!
  ui-input-set!)

(define *select-handler* #f)
(define *input-handler* #f)

(define (ui/set-select-handler! handler)
  (set! *select-handler* handler)
  (void))

(define (ui/set-input-handler! handler)
  (set! *input-handler* handler)
  (void))

(define (normalize-items items)
  (cond
    ((list? items) items)
    ((vector? items) (vector->list items))
    (else '())))

(define (list-ref-safe lst idx)
  (define (loop l i)
    (cond
      ((null? l) #f)
      ((= i 0) (car l))
      (else (loop (cdr l) (- i 1)))))
  (if (< idx 0) #f (loop lst idx)))

(define (default-ui-select items opts on-choice)
  (let* ((item-list (normalize-items items))
         (prompt (if (and (hash? opts) (hash-contains? opts "prompt"))
                     (hash-get opts "prompt")
                     "Select one of:"))
         (fmt (if (and (hash? opts) (hash-contains? opts "format_item")
                       (procedure? (hash-get opts "format_item")))
                  (hash-get opts "format_item")
                  (lambda (x) (if (string? x) x (number->string x))))))
    (define (build-lines lst idx acc)
      (if (null? lst)
          (reverse acc)
          (build-lines
            (cdr lst)
            (+ idx 1)
            (cons (string-append (number->string idx) ": " (fmt (car lst))) acc))))
    (let* ((lines (cons prompt (build-lines item-list 1 '())))
           (choice (nvim_call_function "inputlist" (vector (apply vector lines)))))
      (if (and (integer? choice) (>= choice 1) (<= choice (length item-list)))
          (on-choice (list-ref-safe item-list (- choice 1)) choice)
          (on-choice #f #f)))))

(define (ui/select items opts on-choice)
  (let ((o (if (hash? opts) opts (hash))))
    (if (procedure? *select-handler*)
        (*select-handler* items o on-choice)
        (default-ui-select items o on-choice))))

(define (default-ui-input opts on-confirm)
  (let* ((prompt (if (and (hash? opts) (hash-contains? opts "prompt"))
                     (hash-get opts "prompt")
                     ""))
         (default-val (if (and (hash? opts) (hash-contains? opts "default"))
                          (hash-get opts "default")
                          ""))
         (has-comp? (and (hash? opts)
                         (hash-contains? opts "completion")
                         (string? (hash-get opts "completion"))))
         (args (if has-comp?
                   (vector prompt default-val (hash-get opts "completion"))
                   (vector prompt default-val)))
         (res (nvim_call_function "input" args)))
    (if (and (string? res) (> (string-length res) 0))
        (on-confirm res)
        (on-confirm #f))))

(define (ui/input opts on-confirm)
  (let ((o (if (hash? opts) opts (hash))))
    (if (procedure? *input-handler*)
        (*input-handler* o on-confirm)
        (default-ui-input o on-confirm))))

(define (ui/open path . rest)
  (lua/call "vim.ui" "open" (apply vector (cons path rest))))

(define ui-select ui/select)
(define ui-input ui/input)
(define ui-open ui/open)
(define ui-select-set! ui/set-select-handler!)
(define ui-input-set! ui/set-input-handler!)
