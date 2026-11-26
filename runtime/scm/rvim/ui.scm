;; rvim/ui — UI select, input, and open facade.
;; Backed by Rust `runtime_rs::ui` (`rvim/ui` builtin) for select/open and `rvim/api` for input.

(require-builtin rvim/api)
(require-builtin rvim/ui)

(provide
  ui/select
  ui/input
  ui/open
  ui/set-select-handler!
  ui/set-input-handler!
  ui/set-open-handler!
  ui-select
  ui-input
  ui-open
  ui-select-set!
  ui-input-set!
  ui-open-set!)

(define *input-handler* #f)

(define (ui/set-input-handler! handler)
  (set! *input-handler* handler)
  (void))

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

(define ui-input ui/input)
(define ui-input-set! ui/set-input-handler!)
