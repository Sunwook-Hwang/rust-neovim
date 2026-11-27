;; rvim/uri — Pure Steel implementation of `vim.uri.*` (zero Lua bridge).

(require-builtin rvim/api)
(require-builtin rvim/string)
(require "rvim/fn")

(provide
  uri/encode
  uri/decode
  uri/from-fname
  uri/from-bufnr
  uri/to-fname
  uri/to-bufnr)

(define HEX-LOWER "0123456789abcdef")

(define (byte->hex2 b)
  (let ((hi (quotient b 16))
        (lo (modulo b 16)))
    (string-append "%"
                   (substring HEX-LOWER hi (+ hi 1))
                   (substring HEX-LOWER lo (+ lo 1)))))

(define (hex-val ch)
  (let ((c (char->integer ch)))
    (cond
      ((and (>= c 48) (<= c 57)) (- c 48))
      ((and (>= c 65) (<= c 70)) (+ 10 (- c 65)))
      ((and (>= c 97) (<= c 102)) (+ 10 (- c 97)))
      (else #f))))

(define (unreserved-byte? b rfc)
  (or (and (>= b 65) (<= b 90))   ;; A-Z
      (and (>= b 97) (<= b 122))  ;; a-z
      (and (>= b 48) (<= b 57))   ;; 0-9
      (cond
        ((equal? rfc "rfc2396")
         (or (= b 45) (= b 95) (= b 46) (= b 33) (= b 126) (= b 42) (= b 39) (= b 40) (= b 41)))
        ((equal? rfc "rfc2732")
         (or (= b 45) (= b 95) (= b 46) (= b 33) (= b 126) (= b 42) (= b 39) (= b 40) (= b 41)
             (= b 91) (= b 93)))
        (else
         ;; rfc3986 default: -._~!$&'()*+,;=:@/
         (or (= b 45) (= b 46) (= b 95) (= b 126) (= b 33) (= b 36) (= b 38) (= b 39)
             (= b 40) (= b 41) (= b 42) (= b 43) (= b 44) (= b 59) (= b 61) (= b 58)
             (= b 64) (= b 47))))))

(define (uri/encode str . rest)
  (let* ((rfc (if (or (null? rest) (void? (car rest))) "rfc3986" (car rest)))
         (len (string/byte-len str)))
    (let loop ((i 1) (acc '()))
      (if (> i len)
          (apply string-append (reverse acc))
          (let ((b (string/byte str i)))
            (if (unreserved-byte? b rfc)
                (loop (+ i 1) (cons (string/char b) acc))
                (loop (+ i 1) (cons (byte->hex2 b) acc))))))))

(define (uri/decode str)
  (let ((len (string/byte-len str)))
    (let loop ((i 1) (acc '()))
      (cond
        ((> i len) (apply string-append (reverse acc)))
        ((and (= (string/byte str i) 37) (<= (+ i 2) len))
         (let ((h1 (hex-val (integer->char (string/byte str (+ i 1)))))
               (h2 (hex-val (integer->char (string/byte str (+ i 2))))))
           (if (and h1 h2)
               (loop (+ i 3) (cons (string/char (+ (* h1 16) h2)) acc))
               (loop (+ i 1) (cons "%" acc)))))
        (else
         (loop (+ i 1) (cons (string/char (string/byte str i)) acc)))))))

(define (ascii-alpha? c)
  (or (and (>= c 65) (<= c 90))
      (and (>= c 97) (<= c 122))))

(define (uri-scheme s)
  (let ((n (string-length s)))
    (if (or (= n 0) (not (ascii-alpha? (char->integer (car (string->list (substring s 0 1)))))))
        #f
        (let ((chars (string->list s)))
          (let loop ((cs chars) (i 0))
            (if (null? cs)
                #f
                (let* ((ch (car cs))
                       (c (char->integer ch)))
                  (cond
                    ((equal? ch #\:)
                     (if (> i 0) (substring s 0 i) #f))
                    ((or (ascii-alpha? c)
                         (and (>= c 48) (<= c 57))
                         (= c 46) (= c 43) (= c 45))
                     (loop (cdr cs) (+ i 1)))
                    (else #f)))))))))

(define (windows-drive-path? path)
  (and (>= (string-length path) 2)
       (ascii-alpha? (char->integer (car (string->list (substring path 0 1)))))
       (equal? (substring path 1 2) ":")))

(define (uri/from-fname path)
  (if (windows-drive-path? path)
      (let* ((vol (substring path 0 2))
             (rest (substring path 2 (string-length path)))
             (slashed (string-join (split-many rest "\\") "/")))
        (string-append "file:///" vol (uri/encode slashed)))
      (string-append "file://" (uri/encode path))))

(define (uri/from-bufnr buf)
  (let* ((fname (nvim_buf_get_name buf))
         (scheme (if (windows-drive-path? fname) #f (uri-scheme fname))))
    (if scheme
        fname
        (uri/from-fname fname))))

(define (strip-fragment s)
  (let ((n (string-length s)))
    (let loop ((i 0))
      (cond
        ((= i n) s)
        ((equal? (substring s i (+ i 1)) "#") (substring s 0 i))
        (else (loop (+ i 1)))))))

(define (strip-file-slashes s)
  ;; Strip `file:` and one or more leading `/`
  (let* ((after (substring s 5 (string-length s)))
         (n (string-length after)))
    (let loop ((i 0))
      (if (and (< i n) (equal? (substring after i (+ i 1)) "/"))
          (loop (+ i 1))
          (substring after i n)))))

(define (uri/to-fname uri)
  (let ((scheme (uri-scheme uri)))
    (when (not scheme)
      (error (string-append "URI must contain a scheme: " uri)))
    (if (not (equal? scheme "file"))
        uri
        (let* ((no-frag (strip-fragment uri))
               (decoded (uri/decode no-frag))
               (body (strip-file-slashes decoded)))
          (if (windows-drive-path? body)
              (string-join (split-many body "/") "\\")
              (string-append "/" body))))))

(define (uri/to-bufnr uri)
  (fn/call "bufadd" (uri/to-fname uri)))
