;; Filetype registration & matching facade (`rvim/filetype`).
;; Transitional bridge to `vim.filetype` until C's `runtime_rs/filetype` lands.

(require-builtin rvim/bridge)

(provide filetype-add!
         filetype-match)

(define (filetype-add! spec)
  (lua/call "vim.filetype.add" (vector spec)))

(define (filetype-match opts)
  (lua/call "vim.filetype.match" (vector opts)))
