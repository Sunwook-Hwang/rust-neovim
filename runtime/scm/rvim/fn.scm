;; rvim/fn — Vimscript function facade over rvim/api (zero Lua bridge).

(require-builtin rvim/api)

(provide
  fn/call
  fn/call-dict
  fn/executable?
  fn/expand
  fn/fnamemodify
  fn/stdpath
  fn/getcwd)

(define (fn/call name . args)
  (nvim_call_function name (apply vector args)))

(define (fn/call-dict dict name . args)
  (nvim_call_dict_function dict name (apply vector args)))

(define (fn/executable? expr)
  (equal? (nvim_call_function "executable" (vector expr)) 1))

(define (fn/expand expr . rest)
  (nvim_call_function "expand" (apply vector (cons expr rest))))

(define (fn/fnamemodify fname mods)
  (nvim_call_function "fnamemodify" (vector fname mods)))

(define (fn/stdpath what)
  (nvim_call_function "stdpath" (vector what)))

(define (fn/getcwd . rest)
  (nvim_call_function "getcwd" (apply vector rest)))
