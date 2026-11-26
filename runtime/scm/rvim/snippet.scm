;; rvim/snippet — Snippet facade over transitional rvim/bridge (M4).

(require-builtin rvim/bridge)

(provide
  snippet/active?
  snippet/jump
  snippet/expand
  snippet/stop
  snippet-active?
  snippet-jump!)

(define (snippet/active? . rest)
  (lua/call "vim.snippet" "active" (apply vector rest)))

(define (snippet/jump direction)
  (lua/call "vim.snippet" "jump" (vector direction)))

(define (snippet/expand input)
  (lua/call "vim.snippet" "expand" (vector input)))

(define (snippet/stop)
  (lua/call "vim.snippet" "stop" (vector)))

(define snippet-active? snippet/active?)
(define snippet-jump! snippet/jump)
