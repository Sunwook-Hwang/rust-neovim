;; Text diff facade (`rvim/diff`).
;; Transitional bridge to `vim.text.diff` / `vim.diff` (tracked in docs/steel/lua-ledger.md).

(require-builtin rvim/bridge)

(provide text-diff)

(define (text-diff a b . rest)
  (let ([opts (if (null? rest) (hash) (car rest))])
    (lua/call "vim.text.diff" (vector a b opts))))
