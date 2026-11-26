;; OSC 52 clipboard facade (`rvim/clipboard`).
;; Transitional bridge to `vim.ui.clipboard.osc52` until C's `runtime_rs/plugins` lands.

(require-builtin rvim/bridge)

(provide osc52-copy)

(define (osc52-copy reg)
  (lua/eval "return require('vim.ui.clipboard.osc52').copy(...)" (vector reg)))
