;; rvim/schedule — Main loop scheduling facade.
;; Transitional rvim/bridge until Chunk A's native rvim/callbacks lands (M2).

(require-builtin rvim/bridge)

(provide
  schedule
  defer-fn
  wait
  on-key)

(define (schedule callback)
  (lua/call "vim" "schedule" (vector callback)))

(define (defer-fn callback timeout)
  (lua/call "vim" "defer_fn" (vector callback timeout)))

(define (wait time . rest)
  (lua/call "vim" "wait" (apply vector (cons time rest))))

(define (on-key callback . rest)
  (lua/call "vim" "on_key" (apply vector (cons callback rest))))
