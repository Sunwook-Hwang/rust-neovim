;; rvim/json — JSON encode/decode facade over rvim/api (zero Lua bridge).

(require-builtin rvim/api)

(provide
  json/encode
  json/decode
  json-encode
  json-decode)

(define (json/encode val)
  (nvim_call_function "json_encode" (vector val)))

(define (json/decode str)
  (nvim_call_function "json_decode" (vector str)))

(define json-encode json/encode)
(define json-decode json/decode)
