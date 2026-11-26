;; rvim/schedule — Main loop scheduling facade.
;; Transitional rvim/bridge until Chunk A's native rvim/callbacks lands (M2).

(require-builtin rvim/bridge)

(provide
  schedule
  defer-fn
  wait
  on-key)

(define (schedule fn)
  (lua/call "vim" "schedule" (vector fn)))

(define (defer-fn fn timeout)
  (lua/call "vim" "defer_fn" (vector fn timeout)))

(define (wait time . rest)
  (lua/call "vim" "wait" (apply vector (cons time rest))))

(define (on-key fn . rest)
  (lua/call "vim" "on_key" (apply vector (cons fn rest))))
