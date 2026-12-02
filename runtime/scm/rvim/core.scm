;; rvim/core — Native Steel equivalents for Neovim's core `vim.*` functions (zero Lua bridge).

(require-builtin rvim/api)
(require-builtin rvim/core-native)
(require-builtin rvim/string)
(require-builtin rvim/util)
(require "rvim/fn")
(require "rvim/notify")

(provide
  vim/call
  funcref
  empty-dict
  keycode
  vim/print
  deprecate
  iconv
  region
  in-fast-event?
  stricmp
  str-utf-pos
  str-utf-start
  str-utf-end
  str-byteindex
  str-utfindex
  rpcnotify
  rpcrequest
  ui-attach
  ui-detach)

;; vim.call(func, ...)
(define (vim/call name . args)
  (apply fn/call (cons name args)))

;; vim.funcref(viml_func_name)
(define (funcref name)
  (unless (string? name)
    (error! "funcref: name must be a string"))
  (lambda args
    (apply fn/call (cons name args))))

;; vim.empty_dict() — In Steel, `(hash)` always serializes as an empty API Dictionary.
(define (empty-dict)
  (hash))

;; vim.keycode(str)
(define (keycode s)
  (unless (string? s)
    (error! "keycode: argument must be a string"))
  (nvim_replace_termcodes s #t #t #t))

;; vim.print(...)
(define (vim/print . args)
  (let ((parts (map (lambda (v)
                      (if (string? v) v (inspect v)))
                    args)))
    (nvim_out_write (string-append (string-join parts " ") "\n")))
  (cond
    ((null? args) void)
    ((null? (cdr args)) (car args))
    (else args)))

;; vim.deprecate(name, alternative, version, plugin, backtrace)
(define (deprecate name . rest)
  (let* ((alt (if (and (not (null? rest)) (string? (car rest))) (car rest) #f))
         (ver (if (and (>= (length rest) 2) (string? (cadr rest))) (cadr rest) #f))
         (plugin (if (and (>= (length rest) 3) (string? (caddr rest))) (caddr rest) "Nvim"))
         (msg (string-append
                name
                " is deprecated"
                (if alt (string-append ", use " alt " instead.") ".")
                (if ver (string-append " Feature will be removed in " plugin " " ver) ""))))
    (notify-once msg (hash-get log-levels "WARN"))
    void))

;; vim.iconv(str, from, to)
(define (iconv s from to . _rest)
  (let ((res (nvim_call_function "iconv" (vector s from to))))
    (if (and (string? res) (equal? res "") (> (string-length s) 0))
        #f
        res)))

;; vim.region(bufnr, pos1, pos2, regtype, inclusive)
(define (normalize-pos p)
  (cond
    ((string? p)
     (let ((gp (nvim_call_function "getpos" (vector p))))
       (list (- (vector-ref gp 1) 1) (- (vector-ref gp 2) 1))))
    ((vector? p)
     (list (vector-ref p 0) (vector-ref p 1)))
    ((list? p)
     (list (car p) (cadr p)))
    (else (error! "region: invalid pos"))))

(define (region bufnr pos1-in pos2-in regtype . rest)
  (let ((inclusive? (if (null? rest) #f (car rest))))
    (unless (nvim_buf_is_loaded bufnr)
      (nvim_call_function "bufload" (vector bufnr)))
    (let* ((p1 (normalize-pos pos1-in))
           (p2 (normalize-pos pos2-in))
           (swap? (or (> (car p1) (car p2))
                      (and (= (car p1) (car p2)) (> (cadr p1) (cadr p2)))))
           (a (if swap? p2 p1))
           (b (if swap? p1 p2)))
      (if (or (< (car a) 0) (< (cadr a) 0))
          (hash)
          (let* ((line-count (nvim_buf_line_count bufnr))
                 (r1 (min (car a) (- line-count 1)))
                 (r2 (min (car b) (- line-count 1)))
                 (c1-init (cadr a))
                 (c2-init (cadr b))
                 (is-block? (and (> (string-length regtype) 0)
                                 (= (char->integer (string-ref regtype 0)) 22)))
                 (block-width (if is-block?
                                  (string->number (substring regtype 1 (string-length regtype)))
                                  0))
                 (start-col (if is-block?
                                (let ((bufline (vector-ref (nvim_buf_get_lines bufnr r1 (+ r1 1) #t) 0)))
                                  (str-utfindex bufline "utf-32" c1-init))
                                c1-init)))
            (let loop ((l r1) (acc (hash)))
              (if (> l r2)
                  acc
                  (let ((pair
                         (cond
                           (is-block?
                            (let* ((bufline (vector-ref (nvim_buf_get_lines bufnr l (+ l 1) #t) 0))
                                   (byte-len (string/byte-len bufline))
                                   (utflen (str-utfindex bufline "utf-32" byte-len))
                                   (bc1 (if (<= start-col utflen)
                                            (str-byteindex bufline "utf-32" start-col)
                                            (+ byte-len 1)))
                                   (bc2-raw (+ start-col block-width))
                                   (bc2 (if (<= bc2-raw utflen)
                                            (str-byteindex bufline "utf-32" bc2-raw)
                                            (+ byte-len 1))))
                              (list bc1 bc2)))
                           ((equal? regtype "V")
                            (list 0 -1))
                           (else
                            (let* ((lc1 (if (= l r1) c1-init 0))
                                   (lc2 (if (= l r2)
                                            (if inclusive?
                                                (let* ((bufline (vector-ref (nvim_buf_get_lines bufnr r2 (+ r2 1) #t) 0))
                                                       (chidx (nvim_call_function "charidx" (vector bufline c2-init))))
                                                  (nvim_call_function "byteidx" (vector bufline (+ chidx 1))))
                                                c2-init)
                                            -1)))
                              (list lc1 lc2))))))
                    (loop (+ l 1) (hash-insert acc l pair))))))))))
