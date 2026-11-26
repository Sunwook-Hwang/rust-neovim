;; rvim/diagnostic — Diagnostic facade (FLASH surface: slash + dashed aliases).
;; Native Rust store exports live in builtin `rvim/diagnostic`; this facade keeps
;; `rvim/bridge` for editor-UI operations (`open-float`, `jump`) until their editor
;; adapters land, and exposes both `diagnostic/*` and `diagnostic-*` names.

(require-builtin rvim/bridge)

(provide
  diagnostic/count
  diagnostic/enable
  diagnostic/get
  diagnostic/is-enabled?
  diagnostic/jump
  diagnostic/open-float
  diagnostic/severity
  diagnostic/toqflist
  diagnostic-count
  diagnostic-enable
  diagnostic-get
  diagnostic-is-enabled
  diagnostic-is-enabled?
  diagnostic-jump
  diagnostic-open-float
  diagnostic-severity
  diagnostic-toqflist)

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

(define diagnostic-count diagnostic/count)
(define diagnostic-enable diagnostic/enable)
(define diagnostic-get diagnostic/get)
(define diagnostic-is-enabled diagnostic/is-enabled?)
(define diagnostic-is-enabled? diagnostic/is-enabled?)
(define diagnostic-jump diagnostic/jump)
(define diagnostic-open-float diagnostic/open-float)
(define diagnostic-severity diagnostic/severity)
(define diagnostic-toqflist diagnostic/toqflist)
