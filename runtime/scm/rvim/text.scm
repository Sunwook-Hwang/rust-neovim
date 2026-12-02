;; rvim/text — Pure Steel implementation of `vim.text.*` (`diff`, `hexencode`,
;; `hexdecode`, `indent`) with zero Lua bridge.

(require-builtin rvim/diff)
(require-builtin rvim/string)

(provide
  text/diff
  text/hexencode
  text/hexdecode
  text/indent)

(define (text-arg-type value)
  (cond
    ((void? value) "nil")
    ((number? value) "number")
    ((string? value) "string")
    ((boolean? value) "boolean")
    ((or (hash? value) (list? value) (vector? value)) "table")
    ((procedure? value) "function")
    (else "userdata")))

(define (text-expect name expected value)
  (let ((actual (text-arg-type value)))
    (unless (equal? actual expected)
      (error (string-append name ": expected " expected ", got " actual)))))

(define (text/diff a b . rest)
  (let ((opts (if (null? rest) void (car rest))))
    (cond
      ((not (or (string? a) (bytevector? a)))
       (error "bad argument #1 to '?' (expected string)"))
      ((not (or (string? b) (bytevector? b)))
       (error "bad argument #2 to '?' (expected string)"))
      ((or (void? opts) (null? opts) (and (vector? opts) (= (vector-length opts) 0)))
       (text-diff a b))
      ((hash? opts) (text-diff a b opts))
      ((or (list? opts) (vector? opts)) (error "invalid key: 1"))
      (else (error "bad argument #3 to '?' (expected table)")))))

(define HEX-DIGITS "0123456789ABCDEF")

(define (hex-nibble-char n)
  (substring HEX-DIGITS n (+ n 1)))

(define (hex-char-val ch)
  (let ((c (char->integer ch)))
    (cond
      ((and (>= c 48) (<= c 57)) (- c 48))
      ((and (>= c 65) (<= c 70)) (+ 10 (- c 65)))
      ((and (>= c 97) (<= c 102)) (+ 10 (- c 97)))
      (else #f))))

(define (hex-input-length value name)
  (cond
    ((string? value) (string/byte-len value))
    ((list? value) (length value))
    ((vector? value) (vector-length value))
    ((hash? value) 0)
    (else
      (error (string-append "attempt to get length of local '" name "' (a "
                            (text-arg-type value) " value)")))))

(define (text/hexencode str)
  (let ((len (hex-input-length str "str")))
    (cond
      ((= len 0) "")
      ((not (string? str)) (error "attempt to call method 'byte' (a nil value)"))
      (else
        (let loop ((i 1) (acc '()))
          (if (> i len)
              (apply string-append (reverse acc))
              (let* ((b (string/byte str i))
                     (hi (quotient b 16))
                     (lo (modulo b 16)))
                (loop (+ i 1)
                      (cons (hex-nibble-char lo)
                            (cons (hex-nibble-char hi) acc))))))))))

(define (text/hexdecode enc)
  (let ((len (hex-input-length enc "enc")))
    (cond
      ((not (= (modulo len 2) 0))
       (list void "string must have an even number of hex characters"))
      ((= len 0) (list "" void))
      ((not (string? enc)) (error "attempt to call method 'sub' (a nil value)"))
      ((not (= len (string-length enc)))
       (list void "string must contain only hex characters"))
      (else
       (let loop ((cs (string->list enc)) (acc '()))
         (if (null? cs)
             (list (apply string/char (reverse acc)) void)
             (let ((u (hex-char-val (car cs)))
                   (l (hex-char-val (cadr cs))))
               (if (or (not u) (not l))
                   (list void "string must contain only hex characters")
                   (loop (cddr cs) (cons (+ (* u 16) l) acc))))))))))

(define (repeat-str s n)
  (if (<= n 0) "" (string/rep s n)))

(define (expand-leading-tabs line tabspaces)
  (if (not tabspaces)
      line
      (let* ((n (string-length line))
             (chars (string->list line)))
        (let loop ((cs chars) (i 0) (acc '()))
          (cond
            ((null? cs) (apply string-append (reverse acc)))
            ((equal? (car cs) #\space)
             (loop (cdr cs) (+ i 1) (cons " " acc)))
            ((equal? (car cs) #\tab)
             (loop (cdr cs) (+ i 1) (cons tabspaces acc)))
            (else
             (string-append (apply string-append (reverse acc))
                            (substring line i n))))))))

(define (leading-ws-prefix line)
  (let ((chars (string->list line)))
    (let loop ((cs chars) (i 0))
      (cond
        ((null? cs) (substring line 0 i))
        ((or (equal? (car cs) #\space) (equal? (car cs) #\tab))
         (loop (cdr cs) (+ i 1)))
        (else (substring line 0 i))))))

(define (count-leading-char s ch)
  (let ((chars (string->list s)))
    (let loop ((cs chars) (n 0))
      (if (or (null? cs) (not (equal? (car cs) ch)))
          n
          (loop (cdr cs) (+ n 1))))))

(define (split-lines-keep-empty text)
  (let ((n (string-length text)))
    (let loop ((i 0) (start 0) (acc '()))
      (cond
        ((= i n)
         (reverse (cons (substring text start n) acc)))
        ((equal? (substring text i (+ i 1)) "\n")
         (loop (+ i 1) (+ i 1) (cons (substring text start i) acc)))
        (else
         (loop (+ i 1) start acc))))))

(define (indent-tabspaces opts)
  (let ((expandtab (if (and (hash? opts) (hash-contains? opts "expandtab"))
                       (hash-get opts "expandtab")
                       #f)))
    (if (or (not expandtab) (void? expandtab))
        #f
        (let ((width (if (string? expandtab) (string->number expandtab) expandtab)))
          (unless (number? width)
            (error (string-append "bad argument #1 to 'rep' (number expected, got "
                                  (text-arg-type expandtab) ")")))
          (repeat-str " " width)))))

(define (text/indent size text . rest)
  (text-expect "size" "number" size)
  (text-expect "text" "string" text)
  (let* ((opts (if (null? rest) void (car rest)))
         (_ (unless (void? opts) (text-expect "opts" "table" opts)))
         (tabspaces (indent-tabspaces opts))
         (lines (split-lines-keep-empty text)))
    ;; Compute minimum common indent across non-empty lines
    (let loop ((ls lines) (old-indent #f) (prefix (if tabspaces #\space #f)))
      (if (null? ls)
          (let* ((final-old (if old-indent old-indent 0))
                 (final-pfx (if prefix prefix #\space))
                 (pfx-str (string final-pfx)))
            (if (= final-old size)
                (list text final-old)
                (let ((new-indent (repeat-str pfx-str size))
                      (pat (repeat-str pfx-str final-old))
                      (pat-len final-old))
                  (let ((out-lines
                          (map (lambda (line)
                                 (if (= (string-length line) 0)
                                     ""
                                     (let ((expanded (expand-leading-tabs line tabspaces)))
                                       (if (and (>= (string-length expanded) pat-len)
                                                (equal? (substring expanded 0 pat-len) pat))
                                           (string-append new-indent
                                                          (substring expanded pat-len (string-length expanded)))
                                           (string-append new-indent expanded)))))
                               lines)))
                    (list (string-join out-lines "\n") final-old)))))
          (let ((line (car ls)))
            (if (= (string-length line) 0)
                (loop (cdr ls) old-indent prefix)
                (let* ((expanded (expand-leading-tabs line tabspaces))
                       (ws (leading-ws-prefix expanded)))
                  (if (= (string-length ws) 0)
                      (loop '() 0 prefix)
                      (let* ((p (if prefix prefix (car (string->list ws))))
                             (cnt (count-leading-char ws p))
                             (next-old (if old-indent (min old-indent cnt) cnt)))
                        (loop (cdr ls) next-old p))))))))))
