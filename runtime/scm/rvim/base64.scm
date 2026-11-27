;; rvim/base64 — Native Steel bindings for `vim.base64.{encode,decode}` (zero Lua bridge).

(require-builtin rvim/codecs)

(provide
  base64/encode
  base64/decode)

(define (base64/encode input)
  (base64-encode input))

(define (base64/decode input)
  (base64-decode input))
