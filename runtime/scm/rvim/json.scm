;; rvim/json — JSON encode/decode facade over rvim/api (zero Lua bridge).
;;
;; Contract (see `docs/steel/json-contract.md`):
;; - JSON arrays decode recursively to Steel `list` (`[]` -> `'()`, `[1,2]` -> `'(1 2)`),
;;   avoiding the `(null? #()) == #t` empty-vector trap in Steel.
;; - JSON objects decode to Steel `hash` (`{}` -> `(hash)`, matching `vim.empty_dict()`).
;; - JSON `null` decodes to Steel `void` (`vim.NIL` counterpart); passing
;;   `(hash "luanil" (hash "object" #t))` omits object keys whose value is `null`,
;;   matching `vim.json.decode(str, { luanil = { object = true } })`.
;; - `json/encode` accepts both Steel `list` and `vector` as JSON arrays (`[]`),
;;   Steel `hash` as JSON objects (`{}`), and `void` as `null`.

(require-builtin rvim/api)
(require-builtin rvim/codecs as %codecs.)

(provide
  json/encode
  json/decode
  json/empty-dict
  json-encode
  json-decode
  json-empty-dict)

(define (normalize-decoded val drop-obj-null?)
  (cond
    ((vector? val)
     (map (lambda (x) (normalize-decoded x drop-obj-null?)) (vector->list val)))
    ((list? val)
     (map (lambda (x) (normalize-decoded x drop-obj-null?)) val))
    ((hash? val)
     (let loop ((ks (hash-keys->list val)) (acc (hash)))
       (if (null? ks)
           acc
           (let* ((k (car ks))
                  (v (hash-get val k)))
             (if (and drop-obj-null? (void? v))
                 (loop (cdr ks) acc)
                 (loop (cdr ks)
                       (hash-insert acc k (normalize-decoded v drop-obj-null?))))))))
    (else val)))

(define (json/encode val . rest)
  (if (or (null? rest) (void? (car rest)))
      (%codecs.json-encode val)
      (%codecs.json-encode val (car rest))))

(define (json/decode str . rest)
  (let* ((opts (if (or (null? rest) (void? (car rest))) #f (car rest)))
         (luanil (if (and (hash? opts) (hash-contains? opts "luanil"))
                     (hash-get opts "luanil")
                     #f))
         (drop-obj-null? (and (hash? luanil)
                              (hash-contains? luanil "object")
                              (hash-get luanil "object")
                              #t))
         (raw (nvim_call_function "json_decode" (vector str))))
    (normalize-decoded raw drop-obj-null?)))

(define (json/empty-dict)
  (hash))

(define json-encode json/encode)
(define json-decode json/decode)
(define json-empty-dict json/empty-dict)
