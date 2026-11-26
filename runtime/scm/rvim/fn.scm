;; rvim/fn — Vimscript function facade backed directly by variadic Rust `rvim/fast` (zero Lua bridge).

(require-builtin rvim/api)
(require-builtin rvim/fast)

(provide
  fn/call
  fn/call-dict
  fn/executable?
  fn/expand
  fn/fnamemodify
  fn/stdpath
  fn/getcwd)

(define fn/call fast-fn-call)

(define (fn/call-dict dict name . args)
  (nvim_call_dict_function dict name (apply vector args)))

(define (fn/executable? expr)
  (equal? (fast-fn-call "executable" expr) 1))

(define (fn/expand expr . rest)
  (if (null? rest)
      (fast-fn-call "expand" expr)
      (apply fast-fn-call (cons "expand" (cons expr rest)))))

(define (fn/fnamemodify fname mods)
  (fast-fn-call "fnamemodify" fname mods))

(define (fn/stdpath what)
  (fast-fn-call "stdpath" what))

(define (fn/getcwd . rest)
  (if (null? rest)
      (fast-fn-call "getcwd")
      (apply fast-fn-call (cons "getcwd" rest))))
