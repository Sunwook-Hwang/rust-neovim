;; rvim/pos — Pure Steel implementation of Neovim's `vim.pos` API (zero Lua bridge).
;; Mirrors `upstream/neovim/runtime/lua/vim/pos.lua`:
;;   pos/new, pos/cursor, pos/extmark, pos/lsp, pos/offset,
;;   pos/to-cursor, pos/to-extmark, pos/to-lsp, pos/to-offset
;; plus comparison helpers: pos/cmp, pos/lt?, pos/le?, pos/eq?, pos?

(require-builtin rvim/api)
(require-builtin rvim/string)

(provide
  pos/new
  pos/cursor
  pos/extmark
  pos/lsp
  pos/offset
  pos/to-cursor
  pos/to-extmark
  pos/to-lsp
  pos/to-offset
  pos/cmp
  pos/lt?
  pos/le?
  pos/eq?
  pos?)

(define (resolve-buf buf)
  (if (= buf 0) (nvim_get_current_buf) buf))

(define (get-line buf row)
  (let ((lines (nvim_buf_get_lines buf row (+ row 1) #t)))
    (cond
      ((and (list? lines) (not (null? lines))) (car lines))
      ((and (vector? lines) (> (vector-length lines) 0)) (vector-ref lines 0))
      (else ""))))

(define (pos? v)
  (and (hash? v) (equal? (hash-try-get v "__type") "vim.Pos")))

(define (validate-encoding encoding col)
  (unless (string? encoding) (error "encoding: expected string"))
  (when (and (> col 0)
             (not (or (equal? encoding "utf-8")
                      (equal? encoding "utf-16")
                      (equal? encoding "utf-32"))))
    (error (string-append "encoding: invalid encoding " (to-string encoding)))))

(define (pos/new buf row col)
  (unless (integer? buf)
    (error "buf: expected number"))
  (unless (integer? row)
    (error "row: expected number"))
  (unless (integer? col)
    (error "col: expected number"))
  (let ((b (resolve-buf buf)))
    (hash "__type" "vim.Pos" "buf" b "row" row "col" col)))

(define (pos/cmp p1 p2)
  (let ((r1 (hash-get p1 "row"))
        (c1 (hash-get p1 "col"))
        (r2 (hash-get p2 "row"))
        (c2 (hash-get p2 "col")))
    (cond
      ((> r1 r2) 1)
      ((< r1 r2) -1)
      ((> c1 c2) 1)
      ((< c1 c2) -1)
      (else 0))))

(define (pos/lt? p1 p2) (= (pos/cmp p1 p2) -1))
(define (pos/le? p1 p2) (not (= (pos/cmp p1 p2) 1)))
(define (pos/eq? p1 p2) (= (pos/cmp p1 p2) 0))

;; UTF-8 byte length of a Unicode scalar value
(define (utf8-byte-len cp)
  (cond
    ((<= cp 127) 1)
    ((<= cp 2047) 2)
    ((<= cp 65535) 3)
    (else 4)))

(define (utf16-unit-len cp)
  (if (> cp 65535) 2 1))

;; Mirrors vim.str_utfindex(line, encoding, byte_col, false)
(define (byte-col->utf-col line encoding byte-col)
  (cond
    ((equal? encoding "utf-8")
     (min byte-col (string/byte-len line)))
    (else
     (let ((use-utf16? (equal? encoding "utf-16")))
       (let loop ((chars (string->list line)) (bytes 0) (units 0))
         (if (or (null? chars) (>= bytes byte-col))
             units
             (let* ((cp (char->integer (car chars)))
                    (bl (utf8-byte-len cp))
                    (ul (if use-utf16? (utf16-unit-len cp) 1)))
               (loop (cdr chars) (+ bytes bl) (+ units ul)))))))))

;; Mirrors vim.str_byteindex(line, encoding, utf_col, false)
(define (utf-col->byte-col line encoding utf-col)
  (cond
    ((equal? encoding "utf-8")
     (min utf-col (string/byte-len line)))
    (else
     (let ((use-utf16? (equal? encoding "utf-16")))
       (let loop ((chars (string->list line)) (bytes 0) (units 0))
         (if (or (null? chars) (>= units utf-col))
             bytes
             (let* ((cp (char->integer (car chars)))
                    (bl (utf8-byte-len cp))
                    (ul (if use-utf16? (utf16-unit-len cp) 1)))
               (loop (cdr chars) (+ bytes bl) (+ units ul)))))))))

(define (pos/to-lsp pos encoding)
  (let* ((buf (hash-get pos "buf"))
         (row (hash-get pos "row"))
         (col (hash-get pos "col"))
         (_ (validate-encoding encoding col))
         (char-col (if (> col 0)
                       (byte-col->utf-col (get-line buf row) encoding col)
                       col)))
    (hash "line" row "character" char-col)))

(define (pos/lsp buf lsp-pos encoding)
  (let* ((b (resolve-buf buf))
         (row (hash-get lsp-pos "line"))
         (col (hash-get lsp-pos "character"))
         (_ (validate-encoding encoding col))
         (byte-col (if (> col 0)
                       (utf-col->byte-col (get-line b row) encoding col)
                       col)))
    (pos/new b row byte-col)))

(define (pos/to-cursor pos)
  (list (+ (hash-get pos "row") 1) (hash-get pos "col")))

(define (pos/cursor buf cursor-pos)
  (let* ((lst (if (vector? cursor-pos) (vector->list cursor-pos) cursor-pos))
         (row (- (car lst) 1))
         (col (cadr lst)))
    (pos/new buf row col)))

(define (pos/to-extmark pos)
  (let* ((buf (hash-get pos "buf"))
         (line-count (nvim_buf_line_count buf))
         (row (hash-get pos "row"))
         (col (hash-get pos "col")))
    (if (and (= col 0) (= row line-count))
        (let ((prev-row (- row 1)))
          (list prev-row (string/byte-len (get-line buf prev-row))))
        (list row col))))

(define (pos/extmark buf row col)
  (pos/new buf row col))

(define (pos/to-offset pos)
  (+ (nvim_buf_get_offset (hash-get pos "buf") (hash-get pos "row"))
     (hash-get pos "col")))

(define (pos/offset buf offset)
  (let* ((b (resolve-buf buf))
         (line-count (nvim_buf_line_count b)))
    ;; Upper-bound binary search over 1..=(line_count + 1) matching vim.pos.offset
    (let loop ((lo 1) (hi (+ line-count 2)))
      (if (< lo hi)
          (let* ((mid (quotient (+ lo hi) 2))
                 (off (nvim_buf_get_offset b (- mid 1))))
            (if (<= off offset)
                (loop (+ mid 1) hi)
                (loop lo mid)))
          (let* ((lnum (- lo 1))
                 (row (- lnum 1))
                 (col (- offset (nvim_buf_get_offset b row))))
            (pos/new b row col))))))
