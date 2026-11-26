;; rvim/diagnostic — Diagnostic facade (FLASH 8-symbol surface).
;; Transitional rvim/bridge until Chunk F's native rvim/diagnostic lands (M5).

(require-builtin rvim/bridge)

(provide
  diagnostic/count
  diagnostic/enable
  diagnostic/get
  diagnostic/is-enabled?
  diagnostic/jump
  diagnostic/open-float
  diagnostic/severity
  diagnostic/toqflist)

(define (diagnostic/count . rest)
  (lua/call "vim.diagnostic" "count" (apply vector rest)))

(define (diagnostic/enable . rest)
  (lua/call "vim.diagnostic" "enable" (apply vector rest)))

(define (diagnostic/get . rest)
  (lua/call "vim.diagnostic" "get" (apply vector rest)))

(define (diagnostic/is-enabled? . rest)
  (lua/call "vim.diagnostic" "is_enabled" (apply vector rest)))

(define (diagnostic/jump . rest)
  (lua/call "vim.diagnostic" "jump" (apply vector rest)))

(define (diagnostic/open-float . rest)
  (lua/call "vim.diagnostic" "open_float" (apply vector rest)))

(define (diagnostic/severity)
  (lua/get "vim.diagnostic" "severity"))

(define (diagnostic/toqflist diagnostics)
  (lua/call "vim.diagnostic" "toqflist" (vector diagnostics)))
