;; rvim/system — Async process execution facade.
;; Transitional rvim/bridge until Chunk D's native rvim/system lands (M4).

(require-builtin rvim/bridge)

(provide
  system)

(define (system cmd . rest)
  (lua/call "vim" "system" (apply vector (cons cmd rest))))
