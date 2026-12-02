;; rvim/tty — Pure Steel implementation of Neovim's `vim.tty` API (zero Lua bridge).
;; Mirrors `upstream/neovim/runtime/lua/vim/tty.lua`:
;;   tty/query

(require-builtin rvim/api)
(require-builtin rvim/uv)
(require-builtin rvim/string)
(require-builtin rvim/schedule-native)
(require "rvim/text")

(provide
  tty/query)

(define *esc* (string/char 27))
(define *hex-digits* "0123456789ABCDEF")

(define (hex-encode s)
  (let ((len (string/byte-len s)))
    (let loop ((i 1) (acc '()))
      (if (> i len)
          (apply string-append (reverse acc))
          (let* ((b (string/byte s i))
                 (hi (quotient b 16))
                 (lo (remainder b 16)))
            (loop (+ i 1)
                  (cons (string-append
                          (substring *hex-digits* hi (+ hi 1))
                          (substring *hex-digits* lo (+ lo 1)))
                        acc)))))))

(define (hex-decode enc)
  (let ((decoded (car (text/hexdecode enc))))
    (if (void? decoded) #f decoded)))

(define (unescape-terminfo-seq s)
  (let* ((s1 (vector-ref (string/gsub s "\\E" *esc*) 0))
         (s2 (vector-ref (string/gsub s1 "%%p%d" "") 0))
         (s3 (vector-ref (string/gsub s2 "\\(%d+)"
                           (lambda (digits)
                             (string/char (string->number digits))))
                         0)))
    s3))

(define (join-with lst sep)
  (if (null? lst)
      ""
      (let loop ((rem (cdr lst)) (acc (car lst)))
        (if (null? rem)
            acc
            (loop (cdr rem) (string-append acc sep (car rem)))))))

(define (tty/query caps cb)
  (unless (procedure? cb)
    (error "tty/query: expected callback procedure"))
  (let* ((cap-list (cond
                     ((string? caps) (list caps))
                     ((list? caps) caps)
                     ((vector? caps) (vector->list caps))
                     (else (error "tty/query: expected string or list/vector of strings"))))
         (pending (let loop ((rem cap-list) (h (hash)))
                    (if (null? rem)
                        h
                        (loop (cdr rem) (hash-insert h (car rem) #t)))))
         (timer (uv-new-timer))
         (pat (string-append "^" *esc* "P1%+r(%x+)(.*)$"))
         (au-id
           (nvim_create_autocmd
             "TermResponse"
             (hash
               "nested" #t
               "callback"
               (lambda (ev)
                 (let* ((data (and (hash? ev) (hash-contains? ev "data") (hash-get ev "data")))
                        (resp (and (hash? data) (hash-contains? data "sequence") (hash-get data "sequence"))))
                   (if (not (string? resp))
                       #f
                       (let ((m (string/match resp pat)))
                         (if (and (vector? m) (>= (vector-length m) 2))
                             (let* ((k (vector-ref m 0))
                                    (rest (vector-ref m 1))
                                    (cap (hex-decode k)))
                               (if (and cap (hash-contains? pending cap))
                                   (let ((seq (if (string/match rest "^=%x+$")
                                                  (let ((decoded (hex-decode (substring rest 1 (string-length rest)))))
                                                    (if decoded (unescape-terminfo-seq decoded) #f))
                                                  #f)))
                                     (cb cap #t seq)
                                     (set! pending (hash-remove pending cap))
                                     (= (hash-length pending) 0))
                                   #f))
                             #f))))))))
         (encoded (map hex-encode cap-list))
         (query (string-append *esc* "P+q" (join-with encoded ";") *esc* "\\")))
    (nvim_ui_send query)
    (uv-timer-start
      timer
      1000
      0
      (lambda ()
        (schedule
          (lambda ()
            (with-handler
              (lambda (_) void)
              (nvim_del_autocmd au-id))
            (for-each
              (lambda (k) (cb k #f #f))
              (hash-keys->list pending))))
        (unless (uv-is-closing timer)
          (uv-close timer))))
    void))
