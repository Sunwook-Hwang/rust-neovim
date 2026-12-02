;; rvim/range — Pure Steel implementation of Neovim's `vim.range` API (zero Lua bridge).
;; Mirrors `upstream/neovim/runtime/lua/vim/range.lua`:
;;   range/new, range/cursor, range/extmark, range/lsp,
;;   range/to-cursor, range/to-extmark, range/to-lsp,
;;   range/is-empty?, range/has?, range/intersect
;; plus comparison helpers: range/lt?, range/le?, range/eq?, range?

(require-builtin rvim/api)
(require-builtin rvim/string)

(provide
  range/new
  range/cursor
  range/extmark
  range/lsp
  range/to-cursor
  range/to-extmark
  range/to-lsp
  range/is-empty?
  range/has?
  range/intersect
  range/lt?
  range/le?
  range/eq?
  range?)

(define (resolve-buf buf)
  (if (= buf 0) (nvim_get_current_buf) buf))

(define (get-line buf row)
  (let ((lines (nvim_buf_get_lines buf row (+ row 1) #t)))
    (cond
      ((and (list? lines) (not (null? lines))) (car lines))
      ((and (vector? lines) (> (vector-length lines) 0)) (vector-ref lines 0))
      (else ""))))

(define (utf8-byte-len cp)
  (cond
    ((<= cp 127) 1)
    ((<= cp 2047) 2)
    ((<= cp 65535) 3)
    (else 4)))

(define (utf16-unit-len cp)
  (if (> cp 65535) 2 1))

(define (byte-col->utf-col line encoding byte-col)
  (if (equal? encoding "utf-8")
      (min byte-col (string/byte-len line))
      (let ((use-utf16? (equal? encoding "utf-16")))
        (let loop ((chars (string->list line)) (bytes 0) (units 0))
          (if (or (null? chars) (>= bytes byte-col))
              units
              (let* ((cp (char->integer (car chars)))
                     (bl (utf8-byte-len cp))
                     (ul (if use-utf16? (utf16-unit-len cp) 1)))
                (loop (cdr chars) (+ bytes bl) (+ units ul))))))))

(define (utf-col->byte-col line encoding utf-col)
  (if (equal? encoding "utf-8")
      (min utf-col (string/byte-len line))
      (let ((use-utf16? (equal? encoding "utf-16")))
        (let loop ((chars (string->list line)) (bytes 0) (units 0))
          (if (or (null? chars) (>= units utf-col))
              bytes
              (let* ((cp (char->integer (car chars)))
                     (bl (utf8-byte-len cp))
                     (ul (if use-utf16? (utf16-unit-len cp) 1)))
                (loop (cdr chars) (+ bytes bl) (+ units ul))))))))

(define (cmp-pos r1 c1 r2 c2)
  (cond
    ((> r1 r2) 1)
    ((< r1 r2) -1)
    ((> c1 c2) 1)
    ((< c1 c2) -1)
    (else 0)))

(define (to-inclusive-pos buf row col)
  (cond
    ((> col 0) (list row (- col 1)))
    ((and (= col 0) (> row 0))
     (let ((prev-row (- row 1)))
       (list prev-row (string/byte-len (get-line buf prev-row)))))
    (else (list row col))))

(define (range? v)
  (and (hash? v) (equal? (hash-try-get v "__type") "vim.Range")))

(define (is-pos-hash? v)
  (and (hash? v)
       (or (equal? (hash-try-get v "__type") "vim.Pos")
           (and (hash-contains? v "row") (hash-contains? v "col") (not (hash-contains? v "start_row"))))))

(define (validate-encoding encoding col)
  (unless (string? encoding) (error "encoding: expected string"))
  (when (and (> col 0)
             (not (or (equal? encoding "utf-8")
                      (equal? encoding "utf-16")
                      (equal? encoding "utf-32"))))
    (error (string-append "encoding: invalid encoding " (to-string encoding)))))

(define (range/new . args)
  (cond
    ((= (length args) 2)
     (let ((s (car args))
           (e (cadr args)))
       (unless (equal? (hash-get s "buf") (hash-get e "buf"))
         (error "start and end positions must belong to the same buffer"))
       (let ((b (resolve-buf (hash-get s "buf"))))
         (hash "__type" "vim.Range"
               "buf" b
               "start_row" (hash-get s "row")
               "start_col" (hash-get s "col")
               "end_row" (hash-get e "row")
               "end_col" (hash-get e "col")))))
    ((= (length args) 5)
     (let ((buf (list-ref args 0))
           (sr (list-ref args 1))
           (sc (list-ref args 2))
           (er (list-ref args 3))
           (ec (list-ref args 4)))
       (unless (integer? buf) (error "buf: expected number"))
       (unless (integer? sr) (error "start_row: expected number"))
       (unless (integer? sc) (error "start_col: expected number"))
       (unless (integer? er) (error "end_row: expected number"))
       (unless (integer? ec) (error "end_col: expected number"))
       (let ((b (resolve-buf buf)))
         (hash "__type" "vim.Range"
               "buf" b
               "start_row" sr
               "start_col" sc
               "end_row" er
               "end_col" ec))))
    (else
     (error "range/new: invalid parameters"))))

(define (range/is-empty? r)
  (not (= (cmp-pos (hash-get r "start_row") (hash-get r "start_col")
                   (hash-get r "end_row") (hash-get r "end_col"))
          -1)))

(define (range/eq? r1 r2)
  (and (= (cmp-pos (hash-get r1 "start_row") (hash-get r1 "start_col")
                   (hash-get r2 "start_row") (hash-get r2 "start_col"))
          0)
       (= (cmp-pos (hash-get r1 "end_row") (hash-get r1 "end_col")
                   (hash-get r2 "end_row") (hash-get r2 "end_col"))
          0)))

(define (range/lt? r1 r2)
  (if (range/is-empty? r1)
      (not (= (cmp-pos (hash-get r1 "end_row") (hash-get r1 "end_col")
                       (hash-get r2 "start_row") (hash-get r2 "start_col"))
              1))
      (let ((inc (to-inclusive-pos (hash-get r1 "buf") (hash-get r1 "end_row") (hash-get r1 "end_col"))))
        (= (cmp-pos (car inc) (cadr inc)
                    (hash-get r2 "start_row") (hash-get r2 "start_col"))
           -1))))

(define (range/le? r1 r2)
  (if (range/is-empty? r1)
      (not (= (cmp-pos (hash-get r1 "end_row") (hash-get r1 "end_col")
                       (hash-get r2 "start_row") (hash-get r2 "start_col"))
              1))
      (let ((inc (to-inclusive-pos (hash-get r1 "buf") (hash-get r1 "end_row") (hash-get r1 "end_col"))))
        (not (= (cmp-pos (car inc) (cadr inc)
                         (hash-get r2 "start_row") (hash-get r2 "start_col"))
                1)))))

(define (range/has? outer inner)
  (let ((osr (hash-get outer "start_row"))
        (osc (hash-get outer "start_col"))
        (oer (hash-get outer "end_row"))
        (oec (hash-get outer "end_col")))
    (if (is-pos-hash? inner)
        (let ((ir (hash-get inner "row"))
              (ic (hash-get inner "col")))
          (and (not (= (cmp-pos osr osc ir ic) 1))
               (not (= (cmp-pos oer oec ir ic) -1))))
        (if (range/is-empty? outer)
            #f
            (let ((isr (hash-get inner "start_row"))
                  (isc (hash-get inner "start_col"))
                  (ier (hash-get inner "end_row"))
                  (iec (hash-get inner "end_col")))
              (if (and (or (not (= (cmp-pos osr osc ier iec) -1))
                           (not (= (cmp-pos oer oec isr isc) 1)))
                       (range/is-empty? inner))
                  #f
                  (and (not (= (cmp-pos osr osc isr isc) 1))
                       (not (= (cmp-pos oer oec ier iec) -1)))))))))

(define (range/intersect r1 r2)
  (cond
    ((not (= (hash-get r1 "buf") (hash-get r2 "buf"))) #f)
    ((or (range/is-empty? r1) (range/is-empty? r2)) #f)
    (else
     (let* ((buf (hash-get r1 "buf"))
            (r1-inc (to-inclusive-pos buf (hash-get r1 "end_row") (hash-get r1 "end_col")))
            (r2-inc (to-inclusive-pos buf (hash-get r2 "end_row") (hash-get r2 "end_col"))))
       (if (or (not (= (cmp-pos (car r1-inc) (cadr r1-inc)
                                (hash-get r2 "start_row") (hash-get r2 "start_col"))
                       1))
               (not (= (cmp-pos (hash-get r1 "start_row") (hash-get r1 "start_col")
                                (car r2-inc) (cadr r2-inc))
                       -1)))
           #f
           (let ((rs (if (not (= (cmp-pos (hash-get r1 "start_row") (hash-get r1 "start_col")
                                          (hash-get r2 "start_row") (hash-get r2 "start_col"))
                                 1))
                         r2
                         r1))
                 (re (if (not (= (cmp-pos (hash-get r1 "end_row") (hash-get r1 "end_col")
                                          (hash-get r2 "end_row") (hash-get r2 "end_col"))
                                 -1))
                         r2
                         r1)))
             (range/new buf
                        (hash-get rs "start_row") (hash-get rs "start_col")
                        (hash-get re "end_row") (hash-get re "end_col"))))))))

(define (pos-to-lsp buf row col encoding)
  (let ((c (if (> col 0) (byte-col->utf-col (get-line buf row) encoding col) col)))
    (hash "line" row "character" c)))

(define (range/to-lsp r encoding)
  (let ((buf (hash-get r "buf"))
        (sc (hash-get r "start_col"))
        (ec (hash-get r "end_col")))
    (validate-encoding encoding (max sc ec))
    (hash
      "start" (pos-to-lsp buf (hash-get r "start_row") sc encoding)
      "end" (pos-to-lsp buf (hash-get r "end_row") ec encoding))))

(define (range/lsp buf lsp-range encoding)
  (let* ((b (resolve-buf buf))
         (s (hash-get lsp-range "start"))
         (e (hash-get lsp-range "end"))
         (sr (hash-get s "line"))
         (sc (hash-get s "character"))
         (er (hash-get e "line"))
         (ec (hash-get e "character"))
         (_ (validate-encoding encoding (max sc ec)))
         (sbc (if (> sc 0) (utf-col->byte-col (get-line b sr) encoding sc) sc))
         (ebc (if (> ec 0) (utf-col->byte-col (get-line b er) encoding ec) ec)))
    (range/new b sr sbc er ebc)))

(define (pos-to-extmark buf row col)
  (let ((line-count (nvim_buf_line_count buf)))
    (if (and (= col 0) (= row line-count))
        (let ((prev-row (- row 1)))
          (list prev-row (string/byte-len (get-line buf prev-row))))
        (list row col))))

(define (range/to-extmark r)
  (let* ((buf (hash-get r "buf"))
         (s (pos-to-extmark buf (hash-get r "start_row") (hash-get r "start_col")))
         (e (pos-to-extmark buf (hash-get r "end_row") (hash-get r "end_col"))))
    (list (car s) (cadr s) (car e) (cadr e))))

(define (range/extmark buf sr sc er ec)
  (range/new (resolve-buf buf) sr sc er ec))

(define (range/to-cursor r)
  (list (+ (hash-get r "start_row") 1) (hash-get r "start_col")
        (+ (hash-get r "end_row") 1) (hash-get r "end_col")))

(define (range/cursor buf start-pos end-pos)
  (let* ((b (resolve-buf buf))
         (sl (if (vector? start-pos) (vector->list start-pos) start-pos))
         (el (if (vector? end-pos) (vector->list end-pos) end-pos)))
    (range/new b (- (car sl) 1) (cadr sl) (- (car el) 1) (cadr el))))
