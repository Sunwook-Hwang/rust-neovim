;; rvim/ui — UI select, input, and open facade.
;; Backed by Rust `runtime_rs::ui` (`rvim/ui` builtin) for select/open and `rvim/api` for input.

(require-builtin rvim/api)
(require-builtin rvim/ui)
(require "rvim/fn")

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
  void)

(define (default-ui-input opts on-confirm)
  ;; Default `cancelreturn` to void (Vimscript `v:null`) so confirming an empty
  ;; string (`""`) stays distinct from cancelling (`<Esc>`/`<C-c>`). A caller's
  ;; own `cancelreturn` passes through unchanged, as in upstream `vim.ui.input`.
  (let* ((base (if (hash? opts) opts (hash)))
         (call-opts (if (hash-contains? base "cancelreturn")
                        base
                        (hash-insert base "cancelreturn" void))))
    (with-handler
      (lambda (_err) (on-confirm #f))
      (let ((res (fn/call "input" call-opts)))
        (if (void? res)
            (on-confirm #f)
            (on-confirm res))))))

(define (ui/input opts on-confirm)
  (let ((o (if (hash? opts) opts (hash))))
    (if (procedure? *input-handler*)
        (*input-handler* o on-confirm)
        (default-ui-input o on-confirm))))

(define ui-input ui/input)
(define ui-input-set! ui/set-input-handler!)
