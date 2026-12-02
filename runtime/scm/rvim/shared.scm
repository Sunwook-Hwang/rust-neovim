;; rvim/shared — Pure Steel implementation of `vim.shared` and `vim.ringbuf`
;; (zero Lua bridge). Uses `rvim/string` for Lua-pattern parity in `pesc`,
;; `split`, and `gsplit`.

(require-builtin rvim/string)

(provide
  shared/startswith
  shared/endswith
  shared/trim
  shared/pesc
  shared/split
  shared/gsplit
  shared/is-callable
  shared/islist
  shared/isarray
  shared/list
  shared/list-contains
  shared/list-extend
  shared/list-slice
  shared/tbl-isempty
  shared/tbl-count
  shared/tbl-keys
  shared/tbl-values
  shared/tbl-contains
  shared/tbl-map
  shared/tbl-filter
  shared/tbl-flatten
  shared/tbl-get
  shared/tbl-extend
  shared/tbl-deep-extend
  shared/tbl-islist
  shared/tbl-add-reverse-lookup
  shared/deepcopy
  shared/deep-equal
  shared/defaulttable
  shared/spairs
  ringbuf)

;; ---------------------------------------------------------------------------
;; Internal helpers
;; ---------------------------------------------------------------------------

(define (seq->list x)
  (cond
    ((list? x) x)
    ((vector? x) (vector->list x))
    (else '())))

(define (ascii-space? ch)
  (let ((c (char->integer ch)))
    (or (= c 32) (= c 9) (= c 10) (= c 11) (= c 12) (= c 13))))

(define (opt-get opts key default)
  (if (and (hash? opts) (hash-contains? opts key))
      (hash-get opts key)
      default))

;; ---------------------------------------------------------------------------
;; String helpers
;; ---------------------------------------------------------------------------

(define (shared/startswith s prefix)
  (let ((slen (string-length s))
        (plen (string-length prefix)))
    (and (>= slen plen)
         (equal? (substring s 0 plen) prefix))))

(define (shared/endswith s suffix)
  (let ((slen (string-length s))
        (suflen (string-length suffix)))
    (and (>= slen suflen)
         (equal? (substring s (- slen suflen) slen) suffix))))

(define (shared/trim s)
  (let* ((chars (string->list s))
         (n (length chars)))
    (let loop-l ((i 0) (cs chars))
      (if (or (= i n) (not (ascii-space? (car cs))))
          (let loop-r ((j n) (rcs (reverse cs)))
            (if (or (<= j i) (not (ascii-space? (car rcs))))
                (substring s i j)
                (loop-r (- j 1) (cdr rcs))))
          (loop-l (+ i 1) (cdr cs))))))

(define (shared/pesc s)
  (let ((res (string/gsub s "[%(%)%.%%%+%-%*%?%[%]%^%$]" "%%%1")))
    (cond
      ((vector? res) (vector-ref res 0))
      ((list? res) (car res))
      (else res))))

(define (split-chunks s sep plain? trimempty?)
  (let ((slen (string/byte-len s)))
    (cond
      ((and (= slen 0) trimempty?) '())
      ((= (string/byte-len sep) 0)
       (if (= slen 0)
           '()
           (let loop ((i 1) (acc '()))
             (if (> i slen)
                 (reverse acc)
                 (loop (+ i 1) (cons (string/sub s i i) acc))))))
      (else
       (let loop ((pos 1) (acc '()))
         (if (> pos (+ slen 1))
             (reverse acc)
             (let ((found (string/find s sep pos plain?)))
               (if (or (not found) (void? found) (null? found))
                   (let ((tail (string/sub s pos)))
                     (reverse (if (and trimempty? (= (string-length tail) 0))
                                  acc
                                  (cons tail acc))))
                   (let* ((mstart (if (vector? found) (vector-ref found 0) (car found)))
                          (mend (if (vector? found) (vector-ref found 1) (cadr found)))
                          (chunk (string/sub s pos (- mstart 1)))
                          (next-acc (if (and trimempty? (= (string-length chunk) 0))
                                        acc
                                        (cons chunk acc))))
                     (if (< mend mstart)
                         ;; Zero-width pattern match: advance by 1 to avoid infinite loop.
                         (if (> pos slen)
                             (reverse next-acc)
                             (loop (+ pos 1)
                                   (cons (string/sub s pos pos) next-acc)))
                         (loop (+ mend 1) next-acc)))))))))))

(define (shared/split s sep . rest)
  (let* ((opts (if (null? rest) #f (car rest)))
         (plain? (if (boolean? opts) opts (opt-get opts "plain" #f)))
         (trimempty? (if (hash? opts) (opt-get opts "trimempty" #f) #f)))
    (split-chunks s sep plain? trimempty?)))

(define (shared/gsplit s sep . rest)
  (let* ((chunks (apply shared/split s sep rest))
         (state (box chunks)))
    (lambda ()
      (let ((cur (unbox state)))
        (if (null? cur)
            void
            (begin
              (set-box! state (cdr cur))
              (car cur)))))))

;; ---------------------------------------------------------------------------
;; Type predicates & list helpers
;; ---------------------------------------------------------------------------

(define (shared/is-callable x)
  (or (function? x)
      (and (hash? x)
           (hash-contains? x "__call")
           (function? (hash-get x "__call")))))

(define (hash-is-list? h)
  (let ((n (hash-length h)))
    (let loop ((i 1))
      (cond
        ((> i n) #t)
        ((hash-contains? h i) (loop (+ i 1)))
        (else #f)))))

(define (shared/islist x)
  (cond
    ((list? x) #t)
    ((vector? x) #t)
    ((hash? x) (hash-is-list? x))
    (else #f)))

(define (shared/tbl-islist x)
  (shared/islist x))

(define (shared/isarray x)
  (cond
    ((list? x) #t)
    ((vector? x) #t)
    ((hash? x)
     (let ((keys (hash-keys->list x)))
       (let loop ((ks keys))
         (cond
           ((null? ks) #t)
           ((and (integer? (car ks)) (>= (car ks) 1)) (loop (cdr ks)))
           (else #f)))))
    (else #f)))

(define (shared/list x)
  (cond
    ((void? x) '())
    ((list? x) x)
    ((vector? x) (vector->list x))
    (else (list x))))

(define (shared/list-contains t val)
  (let loop ((xs (seq->list t)))
    (cond
      ((null? xs) #f)
      ((equal? (car xs) val) #t)
      (else (loop (cdr xs))))))

(define (shared/list-slice xs . rest)
  (let* ((lst (seq->list xs))
         (n (length lst))
         (raw-start (if (or (null? rest) (void? (car rest))) 1 (car rest)))
         (raw-finish (if (or (null? rest) (null? (cdr rest)) (void? (cadr rest))) n (cadr rest)))
         (start (max 1 raw-start))
         (finish (min n raw-finish)))
    (if (> start finish)
        '()
        (let loop ((cur lst) (idx 1) (acc '()))
          (cond
            ((or (null? cur) (> idx finish)) (reverse acc))
            ((>= idx start) (loop (cdr cur) (+ idx 1) (cons (car cur) acc)))
            (else (loop (cdr cur) (+ idx 1) acc)))))))

(define (shared/list-extend dst src . rest)
  (let* ((d (seq->list dst))
         (slice (apply shared/list-slice src rest)))
    (append d slice)))

;; ---------------------------------------------------------------------------
;; Table / hash / collection helpers
;; ---------------------------------------------------------------------------

(define (shared/tbl-isempty t)
  (cond
    ((list? t) (null? t))
    ((vector? t) (= (vector-length t) 0))
    ((hash? t) (= (hash-length t) 0))
    (else (error "t: expected table"))))

(define (shared/tbl-count t)
  (cond
    ((list? t) (length t))
    ((vector? t) (vector-length t))
    ((hash? t) (hash-length t))
    (else (error "t: expected table"))))

(define (shared/tbl-keys t)
  (cond
    ((hash? t) (hash-keys->list t))
    ((list? t)
     (let loop ((i 1) (n (length t)) (acc '()))
       (if (> i n) (reverse acc) (loop (+ i 1) n (cons i acc)))))
    ((vector? t)
     (let loop ((i 1) (n (vector-length t)) (acc '()))
       (if (> i n) (reverse acc) (loop (+ i 1) n (cons i acc)))))
    (else '())))

(define (shared/tbl-values t)
  (cond
    ((hash? t) (hash-values->list t))
    ((list? t) t)
    ((vector? t) (vector->list t))
    (else '())))

(define (shared/tbl-contains t val . rest)
  (let* ((opts (if (null? rest) #f (car rest)))
         (pred? (opt-get opts "predicate" #f))
         (vals (shared/tbl-values t)))
    (let loop ((vs vals))
      (cond
        ((null? vs) #f)
        (pred? (if (val (car vs)) #t (loop (cdr vs))))
        ((equal? (car vs) val) #t)
        (else (loop (cdr vs)))))))

(define (shared/tbl-map func t)
  (cond
    ((hash? t)
     (let loop ((ks (hash-keys->list t)) (acc (hash)))
       (if (null? ks)
           acc
           (let* ((k (car ks))
                  (mapped (func (hash-get t k))))
             (if (void? mapped)
                 (loop (cdr ks) acc)
                 (loop (cdr ks) (hash-insert acc k mapped)))))))
    ((list? t) (map func t))
    ((vector? t) (map func (vector->list t)))
    (else '())))

(define (shared/tbl-filter func t)
  (let loop ((vs (shared/tbl-values t)) (acc '()))
    (if (null? vs)
        (reverse acc)
        (let ((v (car vs)))
          (loop (cdr vs) (if (func v) (cons v acc) acc))))))

(define (shared/tbl-flatten t)
  (let loop ((xs (seq->list t)) (acc '()))
    (if (null? xs)
        (reverse acc)
        (let ((x (car xs)))
          (if (or (list? x) (vector? x))
              (loop (cdr xs) (append (reverse (shared/tbl-flatten x)) acc))
              (loop (cdr xs) (cons x acc)))))))

(define (shared/tbl-get t . keys)
  (if (null? keys)
      void
      (let loop ((cur t) (ks keys))
        (cond
          ((null? ks) cur)
          ((void? cur) void)
          ((hash? cur)
           (if (hash-contains? cur (car ks))
               (loop (hash-get cur (car ks)) (cdr ks))
               void))
          ((and (list? cur) (integer? (car ks)) (>= (car ks) 1) (<= (car ks) (length cur)))
           (loop (list-ref cur (- (car ks) 1)) (cdr ks)))
          ((and (vector? cur) (integer? (car ks)) (>= (car ks) 1) (<= (car ks) (vector-length cur)))
           (loop (vector-ref cur (- (car ks) 1)) (cdr ks)))
          (else void)))))

(define (validate-extend-behavior behavior)
  (unless (or (equal? behavior "error")
              (equal? behavior "keep")
              (equal? behavior "force"))
    (error (string-append "invalid behavior: " (to-string behavior)))))

(define (extend-two behavior dst src deep?)
  (cond
    ((or (and (list? src) (null? src))
         (and (vector? src) (= (vector-length src) 0)))
     dst)
    ((not (hash? src))
     (error "expected table"))
    (else
     (let loop ((ks (hash-keys->list src)) (acc dst))
       (if (null? ks)
           acc
           (let* ((k (car ks))
                  (sv (hash-get src k))
                  (exists? (hash-contains? acc k)))
             (cond
               ((not exists?)
                (loop (cdr ks) (hash-insert acc k (shared/deepcopy sv))))
               ((and deep? (hash? (hash-get acc k)) (hash? sv))
                (loop (cdr ks)
                      (hash-insert acc k (extend-two behavior (hash-get acc k) sv #t))))
               ((equal? behavior "keep")
                (loop (cdr ks) acc))
               ((equal? behavior "force")
                (loop (cdr ks) (hash-insert acc k (shared/deepcopy sv))))
               ((equal? behavior "error")
                (error (string-append "key found in more than one map: " (to-string k))))
               (else
                (error (string-append "invalid behavior: " (to-string behavior)))))))))))

(define (shared/tbl-extend behavior . tables)
  (validate-extend-behavior behavior)
  (let loop ((ts tables) (acc (hash)))
    (if (null? ts)
        acc
        (loop (cdr ts) (extend-two behavior acc (car ts) #f)))))

(define (shared/tbl-deep-extend behavior . tables)
  (validate-extend-behavior behavior)
  (let loop ((ts tables) (acc (hash)))
    (if (null? ts)
        acc
        (loop (cdr ts) (extend-two behavior acc (car ts) #t)))))

(define (shared/tbl-add-reverse-lookup t)
  (let loop ((ks (hash-keys->list t)) (acc t))
    (if (null? ks)
        acc
        (let* ((k (car ks))
               (v (hash-get t k)))
          (if (hash-contains? acc v)
              (error (string-append "The reverse lookup found an existing value for \"" (to-string v) "\""))
              (loop (cdr ks) (hash-insert acc v k)))))))

(define (shared/deepcopy x)
  (cond
    ((hash? x)
     (let loop ((ks (hash-keys->list x)) (acc (hash)))
       (if (null? ks)
           acc
           (let ((k (car ks)))
             (loop (cdr ks) (hash-insert acc (shared/deepcopy k) (shared/deepcopy (hash-get x k))))))))
    ((list? x) (map shared/deepcopy x))
    ((vector? x) (apply vector (map shared/deepcopy (vector->list x))))
    (else x)))

(define (shared/deep-equal a b)
  (cond
    ((and (hash? a) (hash? b))
     (and (= (hash-length a) (hash-length b))
          (let loop ((ks (hash-keys->list a)))
            (cond
              ((null? ks) #t)
              ((not (hash-contains? b (car ks))) #f)
              ((shared/deep-equal (hash-get a (car ks)) (hash-get b (car ks)))
               (loop (cdr ks)))
              (else #f)))))
    ((and (or (list? a) (vector? a)) (or (list? b) (vector? b)))
     (let ((la (seq->list a))
           (lb (seq->list b)))
       (and (= (length la) (length lb))
            (let loop ((xs la) (ys lb))
              (cond
                ((null? xs) #t)
                ((shared/deep-equal (car xs) (car ys)) (loop (cdr xs) (cdr ys)))
                (else #f))))))
    (else (equal? a b))))

(define (shared/defaulttable . rest)
  (let* ((create (if (or (null? rest) (void? (car rest)))
                     (lambda (_k) (hash))
                     (car rest)))
         (store (box (hash))))
    (hash
      "get" (lambda (k)
              (let ((h (unbox store)))
                (if (hash-contains? h k)
                    (hash-get h k)
                    (let ((v (create k)))
                      (set-box! store (hash-insert h k v))
                      v))))
      "set" (lambda (k v)
              (set-box! store (hash-insert (unbox store) k v))
              v)
      "to-hash" (lambda () (unbox store)))))

(define (sort-keys ks cmp)
  (letrec ((insert (lambda (x sorted)
                     (cond
                       ((null? sorted) (list x))
                       ((cmp x (car sorted)) (cons x sorted))
                       (else (cons (car sorted) (insert x (cdr sorted))))))))
    (let loop ((rem ks) (acc '()))
      (if (null? rem) acc (loop (cdr rem) (insert (car rem) acc))))))

(define (default-key-cmp a b)
  (cond
    ((and (number? a) (number? b)) (< a b))
    ((and (string? a) (string? b)) (string<? a b))
    (else (string<? (to-string a) (to-string b)))))

(define (shared/spairs t . rest)
  (let* ((cmp (if (or (null? rest) (void? (car rest))) default-key-cmp (car rest)))
         (ks (sort-keys (shared/tbl-keys t) cmp)))
    (map (lambda (k)
           (list k (if (hash? t) (hash-get t k) (list-ref (seq->list t) (- k 1)))))
         ks)))

;; ---------------------------------------------------------------------------
;; Ring buffer (`vim.ringbuf`)
;; ---------------------------------------------------------------------------

(define (ringbuf capacity)
  (let ((items (box '())))
    (hash
      "push" (lambda (val)
               (let* ((cur (append (unbox items) (list val)))
                      (len (length cur)))
                 (set-box! items (if (> len capacity) (cdr cur) cur))
                 val))
      "pop" (lambda ()
              (let ((cur (unbox items)))
                (if (null? cur)
                    void
                    (begin
                      (set-box! items (cdr cur))
                      (car cur)))))
      "peek" (lambda ()
               (let ((cur (unbox items)))
                 (if (null? cur) void (car cur))))
      "clear" (lambda ()
                (set-box! items '())
                void)
      "len" (lambda () (length (unbox items)))
      "to-list" (lambda () (unbox items)))))
