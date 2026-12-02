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

(define (stream? it)
  (and (hash? it) (hash-contains? it "__iter_pull")))

(define (iter-truthy? value)
  (and (not (void? value)) value))

(define (make-stream src)
  (let ((exhausted #f))
    (hash "__iter_peek" (box void)
          "__iter_pull" (box (lambda ()
                            (if exhausted
                                void
                                (let ((v (src)))
                                  (when (void? v) (set! exhausted #t))
                                  v)))))))

(define (pull-with-peek peeked next)
  (let ((v (unbox peeked)))
    (if (void? v)
        (next)
        (begin (set-box! peeked void) v))))

(define (stream-stage! it wrap)
  (let* ((pull (hash-get it "__iter_pull"))
         (peeked (hash-get it "__iter_peek"))
         (next (unbox pull))
         (v (unbox peeked)))
    (set-box! peeked void)
    (set-box! pull
      (wrap (if (void? v)
                next
                ;; A buffered output belongs to the previous stage.
                (let ((pending (box v)))
                  (lambda () (pull-with-peek pending next)))))))
  it)

(define (array-items it op)
  (when (stream? it)
    (error (string-append op "() requires an array-like table")))
  (iter-items it))

(define (iter src)
  (cond
    ((function? src) (make-stream src))
    ((stream? src) (make-stream (lambda () (iter/next src))))
    (else (make-iter (to-items src)))))

(define (iter/new src)
  (iter src))

(define (iter/next it)
  (if (stream? it)
      (pull-with-peek (hash-get it "__iter_peek")
                      (unbox (hash-get it "__iter_pull")))
      (let ((xs (iter-items it)))
        (if (null? xs)
            void
            (begin
              (iter-set! it (cdr xs))
              (car xs))))))

(define (iter/peek it)
  (if (stream? it)
      (let ((peeked (hash-get it "__iter_peek")))
        (when (void? (unbox peeked))
          (set-box! peeked (iter/next it)))
        (unbox peeked))
      (let ((xs (iter-items it)))
        (if (null? xs) void (car xs)))))

(define (iter/rpeek it)
  (let ((xs (array-items it "rpeek")))
    (if (null? xs) void (car (reverse xs)))))

(define (iter/pop it)
  (let ((xs (array-items it "pop")))
    (if (null? xs)
        void
        (let ((rev (reverse xs)))
          (iter-set! it (reverse (cdr rev)))
          (car rev)))))

(define (iter/find pred-or-val it)
  (let ((pred (if (function? pred-or-val)
                  pred-or-val
                  (lambda (x) (equal? x pred-or-val)))))
    (if (stream? it)
        (let loop ()
          (let ((v (iter/next it)))
            (if (or (void? v) (iter-truthy? (pred v))) v (loop))))
        (let loop ((xs (iter-items it)))
          (cond
            ((null? xs)
             (iter-set! it '())
             void)
            ((pred (car xs))
             (iter-set! it (cdr xs))
             (car xs))
            (else (loop (cdr xs))))))))

(define (iter/rfind pred-or-val it)
  (let ((pred (if (function? pred-or-val)
                  pred-or-val
                  (lambda (x) (equal? x pred-or-val)))))
    (let loop ((rxs (reverse (array-items it "rfind"))))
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
  (if (not (stream? it))
      (make-iter (drop-n (iter-items it) n))
      (begin
        (cond
          ((number? n)
           (let loop ((left n))
             (when (and (>= left 1) (not (void? (iter/next it))))
               (loop (- left 1)))))
          ((function? n)
           (stream-stage! it
             (lambda (next)
               (lambda ()
                 (let loop ()
                   (let ((v (next)))
                     (if (and (not (void? v)) (iter-truthy? (n v)))
                         (loop)
                         v))))))))
        it)))

(define (iter/rskip n it)
  (let* ((xs (array-items it "rskip"))
         (keep (max 0 (- (length xs) n))))
    (make-iter (take-n xs keep))))

(define (iter/take n it)
  (if (not (stream? it))
      (make-iter (take-n (iter-items it) n))
      (let ((count 0)
            (pred? (function? n))
            (stopped #f))
        (stream-stage! it
          (lambda (next)
            (lambda ()
              ;; A further upstream pull may never finish after a filter.
              (if (or stopped (and (not pred?) (>= count n)))
                  void
                  (let ((v (next)))
                    (if (or (void? v) (and pred? (not (iter-truthy? (n v)))))
                        (begin (set! stopped #t) void)
                        (begin (set! count (+ count 1)) v))))))))))

(define (iter/slice start stop it)
  (let* ((xs (array-items it "slice"))
         (s (max 1 start))
         (e (min (length xs) stop)))
    (if (> s e)
        (make-iter '())
        (make-iter (take-n (drop-n xs (- s 1)) (+ (- e s) 1))))))

(define (iter/filter pred it)
  (if (stream? it)
      (iter/map (lambda (v) (if (iter-truthy? (pred v)) v void)) it)
      (let loop ((xs (iter-items it)) (acc '()))
        (if (null? xs)
            (make-iter (reverse acc))
            (loop (cdr xs) (if (pred (car xs)) (cons (car xs) acc) acc))))))

(define (iter/map func it)
  (if (stream? it)
      (stream-stage! it
        (lambda (next)
          (lambda ()
            (let loop ()
              (let ((v (next)))
                (if (void? v)
                    void
                    (let ((mapped (func v)))
                      (if (void? mapped) (loop) mapped))))))))
      (let loop ((xs (iter-items it)) (acc '()))
        (if (null? xs)
            (make-iter (reverse acc))
            (let ((v (func (car xs))))
              (loop (cdr xs) (if (void? v) acc (cons v acc))))))))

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
    (make-iter (flatten-depth (array-items it "flatten") depth))))

(define (iter/rev it)
  (make-iter (reverse (array-items it "rev"))))

(define (iter/enumerate it)
  (let ((i 0))
    (iter/map (lambda (v) (set! i (+ i 1)) (list i v)) it)))

(define (stream-fold it init func)
  (let loop ((acc init))
    (let ((v (iter/next it)))
      (if (void? v) acc (loop (func acc v))))))

(define (iter/each func it)
  (iter/fold void (lambda (_ v) (func v)) it)
  void)

(define (iter/fold init func it)
  (if (stream? it)
      (stream-fold it init func)
      (let loop ((xs (iter-items it)) (acc init))
        (if (null? xs)
            (begin
              (iter-set! it '())
              acc)
            (loop (cdr xs) (func acc (car xs)))))))

(define (iter/any pred it)
  (if (stream? it)
      (not (void? (iter/find (lambda (v) (pred v)) it)))
      (let loop ((xs (iter-items it)))
        (cond
          ((null? xs) #f)
          ((pred (car xs)) #t)
          (else (loop (cdr xs)))))))

(define (iter/all pred it)
  (if (stream? it)
      (void? (iter/find (lambda (v) (not (iter-truthy? (pred v)))) it))
      (let loop ((xs (iter-items it)))
        (cond
          ((null? xs) #t)
          ((not (pred (car xs))) #f)
          (else (loop (cdr xs)))))))

(define (iter/totable it)
  (if (stream? it)
      (reverse (stream-fold it '() (lambda (acc v) (cons v acc))))
      (let ((xs (iter-items it)))
        (iter-set! it '())
        xs)))

(define (iter/join delim it)
  (let ((convert (if (stream? it)
                     (lambda (v)
                       (unless (or (string? v) (number? v))
                         (error "invalid value in table for 'concat'"))
                       (to-string v))
                     to-string)))
    (string-join (map convert (iter/totable it)) delim)))

(define (iter/last it)
  (if (stream? it)
      (stream-fold it void (lambda (_ v) v))
      (let ((xs (iter/totable it)))
        (if (null? xs) void (car (reverse xs))))))

(define (iter/nth n it)
  (if (stream? it)
      (cond
        ((> n 0) (iter/next (iter/skip (- n 1) it)))
        ((< n 0) (iter/rskip (- (- n) 1) it))
        (else void))
      (let ((xs (iter-items it)))
        (if (or (< n 1) (> n (length xs)))
            (begin
              (iter-set! it '())
              void)
            (let ((tail (drop-n xs (- n 1))))
              (iter-set! it (cdr tail))
              (car tail))))))

(define (iter/unique it . rest)
  (let ((key-fn (if (or (null? rest) (void? (car rest))) (lambda (x) x) (car rest)))
        (keep-nil? (stream? it))
        (seen (hash)))
    (iter/filter
      (lambda (x)
        (let ((k (key-fn x)))
          (cond
            ((and keep-nil? (void? k)) #t)
            ((hash-contains? seen k) #f)
            (else (set! seen (hash-insert seen k #t)) #t))))
      it)))
