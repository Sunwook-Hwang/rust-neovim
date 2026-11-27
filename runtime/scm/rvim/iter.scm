;; rvim/iter — Pure Steel implementation of `vim.iter` and all 25 methods
;; (zero Lua bridge).

(provide
  iter
  iter/new
  iter/next
  iter/peek
  iter/rpeek
  iter/pop
  iter/find
  iter/rfind
  iter/skip
  iter/rskip
  iter/take
  iter/slice
  iter/filter
  iter/map
  iter/flatten
  iter/rev
  iter/enumerate
  iter/each
  iter/fold
  iter/any
  iter/all
  iter/totable
  iter/join
  iter/last
  iter/nth
  iter/unique)

(define (to-items src)
  (cond
    ((and (hash? src) (hash-contains? src "__iter_box"))
     (unbox (hash-get src "__iter_box")))
    ((list? src) src)
    ((vector? src) (vector->list src))
    ((hash? src)
     (map (lambda (k) (list k (hash-get src k))) (hash-keys->list src)))
    ((function? src)
     (let loop ((acc '()))
       (let ((v (src)))
         (if (void? v) (reverse acc) (loop (cons v acc))))))
    (else '())))

(define (make-iter items)
  (hash "__iter_box" (box items)))

(define (iter-items it)
  (if (and (hash? it) (hash-contains? it "__iter_box"))
      (unbox (hash-get it "__iter_box"))
      (to-items it)))

(define (iter-set! it items)
  (when (and (hash? it) (hash-contains? it "__iter_box"))
    (set-box! (hash-get it "__iter_box") items))
  it)

(define (iter src)
  (make-iter (to-items src)))

(define (iter/new src)
  (iter src))

(define (iter/next it)
  (let ((xs (iter-items it)))
    (if (null? xs)
        void
        (begin
          (iter-set! it (cdr xs))
          (car xs)))))

(define (iter/peek it)
  (let ((xs (iter-items it)))
    (if (null? xs) void (car xs))))

(define (iter/rpeek it)
  (let ((xs (iter-items it)))
    (if (null? xs) void (car (reverse xs)))))

(define (iter/pop it)
  (let ((xs (iter-items it)))
    (if (null? xs)
        void
        (let ((rev (reverse xs)))
          (iter-set! it (reverse (cdr rev)))
          (car rev)))))

(define (iter/find pred-or-val it)
  (let ((pred (if (function? pred-or-val)
                  pred-or-val
                  (lambda (x) (equal? x pred-or-val)))))
    (let loop ((xs (iter-items it)))
      (cond
        ((null? xs)
         (iter-set! it '())
         void)
        ((pred (car xs))
         (iter-set! it (cdr xs))
         (car xs))
        (else (loop (cdr xs)))))))

(define (iter/rfind pred-or-val it)
  (let ((pred (if (function? pred-or-val)
                  pred-or-val
                  (lambda (x) (equal? x pred-or-val)))))
    (let loop ((rxs (reverse (iter-items it))))
      (cond
        ((null? rxs)
         (iter-set! it '())
         void)
        ((pred (car rxs))
         (iter-set! it (reverse (cdr rxs)))
         (car rxs))
        (else (loop (cdr rxs)))))))

(define (drop-n xs n)
  (let loop ((cur xs) (k n))
    (if (or (<= k 0) (null? cur))
        cur
        (loop (cdr cur) (- k 1)))))

(define (take-n xs n)
  (let loop ((cur xs) (k n) (acc '()))
    (if (or (<= k 0) (null? cur))
        (reverse acc)
        (loop (cdr cur) (- k 1) (cons (car cur) acc)))))

(define (iter/skip n it)
  (make-iter (drop-n (iter-items it) n)))

(define (iter/rskip n it)
  (let* ((xs (iter-items it))
         (keep (max 0 (- (length xs) n))))
    (make-iter (take-n xs keep))))

(define (iter/take n it)
  (make-iter (take-n (iter-items it) n)))

(define (iter/slice start stop it)
  (let* ((xs (iter-items it))
         (s (max 1 start))
         (e (min (length xs) stop)))
    (if (> s e)
        (make-iter '())
        (make-iter (take-n (drop-n xs (- s 1)) (+ (- e s) 1))))))

(define (iter/filter pred it)
  (let loop ((xs (iter-items it)) (acc '()))
    (if (null? xs)
        (make-iter (reverse acc))
        (loop (cdr xs) (if (pred (car xs)) (cons (car xs) acc) acc)))))

(define (iter/map func it)
  (let loop ((xs (iter-items it)) (acc '()))
    (if (null? xs)
        (make-iter (reverse acc))
        (let ((v (func (car xs))))
          ;; Match vim.iter:map — nil results are skipped.
          (loop (cdr xs) (if (void? v) acc (cons v acc)))))))

(define (flatten-depth xs depth)
  (if (<= depth 0)
      xs
      (let loop ((cur xs) (acc '()))
        (if (null? cur)
            (reverse acc)
            (let ((x (car cur)))
              (if (or (list? x) (vector? x))
                  (let ((sub (if (vector? x) (vector->list x) x)))
                    (loop (cdr cur) (append (reverse (flatten-depth sub (- depth 1))) acc)))
                  (loop (cdr cur) (cons x acc))))))))

(define (iter/flatten it . rest)
  (let ((depth (if (or (null? rest) (void? (car rest))) 1 (car rest))))
    (make-iter (flatten-depth (iter-items it) depth))))

(define (iter/rev it)
  (make-iter (reverse (iter-items it))))

(define (iter/enumerate it)
  (let loop ((xs (iter-items it)) (i 1) (acc '()))
    (if (null? xs)
        (make-iter (reverse acc))
        (loop (cdr xs) (+ i 1) (cons (list i (car xs)) acc)))))

(define (iter/each func it)
  (let loop ((xs (iter-items it)))
    (unless (null? xs)
      (func (car xs))
      (loop (cdr xs))))
  (iter-set! it '())
  void)

(define (iter/fold init func it)
  (let loop ((xs (iter-items it)) (acc init))
    (if (null? xs)
        (begin
          (iter-set! it '())
          acc)
        (loop (cdr xs) (func acc (car xs))))))

(define (iter/any pred it)
  (let loop ((xs (iter-items it)))
    (cond
      ((null? xs) #f)
      ((pred (car xs)) #t)
      (else (loop (cdr xs))))))

(define (iter/all pred it)
  (let loop ((xs (iter-items it)))
    (cond
      ((null? xs) #t)
      ((not (pred (car xs))) #f)
      (else (loop (cdr xs))))))

(define (iter/totable it)
  (let ((xs (iter-items it)))
    (iter-set! it '())
    xs))

(define (iter/join delim it)
  (let ((parts (map to-string (iter/totable it))))
    (string-join parts delim)))

(define (iter/last it)
  (let ((xs (iter/totable it)))
    (if (null? xs) void (car (reverse xs)))))

(define (iter/nth n it)
  (let ((xs (iter-items it)))
    (if (or (< n 1) (> n (length xs)))
        (begin
          (iter-set! it '())
          void)
        (let ((tail (drop-n xs (- n 1))))
          (iter-set! it (cdr tail))
          (car tail)))))

(define (iter/unique it . rest)
  (let ((key-fn (if (or (null? rest) (void? (car rest))) (lambda (x) x) (car rest))))
    (let loop ((xs (iter-items it)) (seen (hash)) (acc '()))
      (if (null? xs)
          (make-iter (reverse acc))
          (let* ((x (car xs))
                 (k (key-fn x)))
            (if (hash-contains? seen k)
                (loop (cdr xs) seen acc)
                (loop (cdr xs) (hash-insert seen k #t) (cons x acc))))))))
