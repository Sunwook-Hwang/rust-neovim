;; rvim/snippet — Native snippet facade backed by Rust `runtime_rs::plugins::snippet`.

(require-builtin rvim/stdlib-native)

(provide
  snippet/active?
  snippet/jump
  snippet/expand
  snippet/stop
  snippet-active?
  snippet-jump!)

(define snippet/active? snippet-active?)
(define snippet/jump snippet-jump)
(define snippet/expand snippet-expand)
(define snippet/stop snippet-stop)
(define snippet-jump! snippet-jump)
