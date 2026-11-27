;; rvim/mpack — Native Steel bindings for `vim.mpack.{encode,decode}` (zero Lua bridge).

(require-builtin rvim/codecs)

(provide
  mpack/encode
  mpack/decode)

(define (mpack/encode val)
  (mpack-encode val))

(define (mpack/decode bytes)
  (mpack-decode bytes))
