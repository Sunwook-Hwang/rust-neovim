;; rvim/regex — Native Steel bindings for `vim.regex` (zero Lua bridge).

(require-builtin rvim/api)
(require-builtin rvim/codecs)
(require-builtin rvim/string)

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
         (len (string/byte-len line))
         (start (if (or (null? rest) (void? (car rest))) 0 (car rest)))
         (end (if (or (null? rest) (null? (cdr rest)) (void? (cadr rest)))
                  len
                  (cadr rest))))
    (cond
      ((or (not (integer? start)) (< start 0) (> start len)) (error "invalid start"))
      ((or (not (integer? end)) (< end start) (> end len)) (error "invalid end"))
      (else (vim-regex-match-str pattern (string/sub line (+ start 1) end))))))

(define (regex pattern)
  (vim-regex-match-str pattern "")
  (hash
    "pattern" pattern
    "match-str" (lambda (text) (regex/match-str pattern text))
    "match-line" (lambda (bufnr row . rest) (apply regex/match-line pattern bufnr row rest))))
