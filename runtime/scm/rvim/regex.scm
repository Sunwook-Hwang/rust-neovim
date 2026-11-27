;; rvim/regex — Native Steel bindings for `vim.regex` (zero Lua bridge).

(require-builtin rvim/api)
(require-builtin rvim/codecs)

(provide
  regex
  regex/match-str
  regex/match-line)

(define (regex/match-str pattern text)
  (vim-regex-match-str pattern text))

(define (regex/match-line pattern bufnr row . rest)
  (let* ((lines (nvim_buf_get_lines bufnr row (+ row 1) #t))
         (line (cond
                 ((vector? lines) (if (= (vector-length lines) 0) "" (vector-ref lines 0)))
                 ((list? lines) (if (null? lines) "" (car lines)))
                 (else "")))
         (start (if (or (null? rest) (void? (car rest))) 0 (car rest)))
         (end-opt (if (or (null? rest) (null? (cdr rest)) (void? (cadr rest)))
                      (string-length line)
                      (cadr rest)))
         (sub (substring line start (min end-opt (string-length line))))
         (m (vim-regex-match-str pattern sub)))
    (if (void? m)
        void
        (vector (+ start (vector-ref m 0)) (+ start (vector-ref m 1))))))

(define (regex pattern)
  (hash
    "pattern" pattern
    "match-str" (lambda (text) (regex/match-str pattern text))
    "match-line" (lambda (bufnr row . rest) (apply regex/match-line pattern bufnr row rest))))
