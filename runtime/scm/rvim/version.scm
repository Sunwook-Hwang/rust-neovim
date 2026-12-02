;; rvim/version — Pure Steel implementation of `vim.version.*` (semver 2.0
;; parsing, comparison, ranges, intersection, and max) with zero Lua bridge.

(require-builtin rvim/string)

(provide
  version/parse
  version/cmp
  version/eq
  version/gt
  version/ge
  version/lt
  version/le
  version/range
  version/range-has?
  version/intersect
  version/last)

(define (digits-only? s)
  (let ((n (string-length s)))
    (and (> n 0)
         (let loop ((cs (string->list s)))
           (cond
             ((null? cs) #t)
             ((let ((c (char->integer (car cs)))) (and (>= c 48) (<= c 57)))
              (loop (cdr cs)))
             (else #f))))))

(define (parse-int-strict s)
  (if (digits-only? s) (string->number s) #f))

(define (make-version major minor patch prerelease build)
  (let* ((h (hash "major" major "minor" minor "patch" patch))
         (h (if (and prerelease (not (void? prerelease)) (> (string-length prerelease) 0))
                (hash-insert h "prerelease" prerelease)
                h))
         (h (if (and build (not (void? build)) (> (string-length build) 0))
                (hash-insert h "build" build)
                h)))
    h))

(define (starts-with? s prefix)
  (and (string? s)
       (string? prefix)
       (>= (string-length s) (string-length prefix))
       (equal? (substring s 0 (string-length prefix)) prefix)))

(define (extract-version-string s strict?)
  (let ((source (if strict? s (string/match s "%d[^ ]*"))))
    (if (not (string? source))
        void
        (let* ((prerel (string/match source "%-([^+]*)"))
               (has-prerel? (string? prerel))
               (prerel-strict (string/match source "%-([0-9A-Za-z-]*)")))
          (if (and strict?
                   has-prerel?
                   (or (not (string? prerel-strict))
                       (= (string-length prerel-strict) 0)
                       (not (starts-with? prerel prerel-strict))))
              void
              (let* ((bld-s (if has-prerel?
                                (string/match source "%-[^+]*%+(.*)$")
                                (string/match source "%+(.*)$")))
                     (pat (string-append "^v?(%d+)%.?(%d*)%.?(%d*)"
                                         (if strict?
                                             (if has-prerel? "%-" "$")
                                             "")))
                     (m (string/match source pat)))
                (if (or (not m) (void? m) (not (vector? m)))
                    void
                    (let* ((maj-s (vector-ref m 0))
                           (min-s (vector-ref m 1))
                           (pat-s (vector-ref m 2))
                           (maj (parse-int-strict maj-s))
                           (min-v (if (= (string-length min-s) 0) 0 (parse-int-strict min-s)))
                           (pat-v (if (= (string-length pat-s) 0) 0 (parse-int-strict pat-s))))
                      (if (or (not maj) (not min-v) (not pat-v)
                              (and strict?
                                   (or (= (string-length maj-s) 0)
                                       (= (string-length min-s) 0)
                                       (= (string-length pat-s) 0))))
                          void
                          (make-version maj min-v pat-v
                                        (if has-prerel? prerel void)
                                        (if (string? bld-s) bld-s void)))))))))))

(define (version/parse s . rest)
  (unless (string? s)
    (error (string-append "invalid version: " (to-string s))))
  (let* ((opts (if (or (null? rest) (void? (car rest))) (hash) (car rest)))
         (strict? (if (and (hash? opts) (hash-contains? opts "strict"))
                      (hash-get opts "strict")
                      #f)))
    (extract-version-string s strict?)))

(define (coerce-version v)
  (cond
    ((string? v) (version/parse v))
    ((hash? v)
     (if (and (hash-contains? v "major") (hash-contains? v "minor") (hash-contains? v "patch"))
         v
         (make-version (if (hash-contains? v "major") (hash-get v "major") 0)
                       (if (hash-contains? v "minor") (hash-get v "minor") 0)
                       (if (hash-contains? v "patch") (hash-get v "patch") 0)
                       (if (hash-contains? v "prerelease") (hash-get v "prerelease") void)
                       (if (hash-contains? v "build") (hash-get v "build") void))))
    ((list? v)
     (make-version (if (>= (length v) 1) (list-ref v 0) 0)
                   (if (>= (length v) 2) (list-ref v 1) 0)
                   (if (>= (length v) 3) (list-ref v 2) 0)
                   void void))
    ((vector? v)
     (coerce-version (vector->list v)))
    (else void)))

(define (split-prerel-parts s)
  ;; Split into list of (word . num) pairs matching vim.version cmp_prerel
  (let ((n (string-length s)))
    (let loop ((i 0) (acc '()))
      (if (>= i n)
          (reverse acc)
          (let loop-w ((j i))
            (if (and (< j n)
                     (let ((c (char->integer (car (string->list (substring s j (+ j 1)))))))
                       (not (and (>= c 48) (<= c 57)))))
                (loop-w (+ j 1))
                (let loop-d ((k j))
                  (if (and (< k n)
                           (let ((c (char->integer (car (string->list (substring s k (+ k 1)))))))
                             (and (>= c 48) (<= c 57))))
                      (loop-d (+ k 1))
                      (let ((w (substring s i j))
                            (d (if (> k j) (string->number (substring s j k)) 0)))
                        (loop k (cons (list w d) acc)))))))))))

(define (cmp-prerel p1 p2)
  (let ((has1 (and (string? p1) (> (string-length p1) 0)))
        (has2 (and (string? p2) (> (string-length p2) 0))))
    (cond
      ((and (not has1) (not has2)) 0)
      ((and has1 (not has2)) -1)
      ((and (not has1) has2) 1)
      (else
       (let loop ((a (split-prerel-parts p1)) (b (split-prerel-parts p2)))
         (cond
           ((and (null? a) (null? b)) 0)
           (else
            (let* ((pa (if (null? a) (list "" 0) (car a)))
                   (pb (if (null? b) (list "" 0) (car b)))
                   (w1 (car pa)) (n1 (cadr pa))
                   (w2 (car pb)) (n2 (cadr pb)))
              (cond
                ((string<? w1 w2) -1)
                ((string>? w1 w2) 1)
                ((< n1 n2) -1)
                ((> n1 n2) 1)
                (else (loop (if (null? a) '() (cdr a))
                            (if (null? b) '() (cdr b)))))))))))))

(define (version/cmp v1 v2)
  (let ((a (coerce-version v1))
        (b (coerce-version v2)))
    (when (void? a) (error (string-append "invalid version: " (to-string v1))))
    (when (void? b) (error (string-append "invalid version: " (to-string v2))))
    (let ((maj1 (hash-get a "major")) (maj2 (hash-get b "major"))
          (min1 (hash-get a "minor")) (min2 (hash-get b "minor"))
          (pat1 (hash-get a "patch")) (pat2 (hash-get b "patch")))
      (cond
        ((< maj1 maj2) -1)
        ((> maj1 maj2) 1)
        ((< min1 min2) -1)
        ((> min1 min2) 1)
        ((< pat1 pat2) -1)
        ((> pat1 pat2) 1)
        (else
         (cmp-prerel (if (hash-contains? a "prerelease") (hash-get a "prerelease") void)
                     (if (hash-contains? b "prerelease") (hash-get b "prerelease") void)))))))

(define (version/eq v1 v2) (= (version/cmp v1 v2) 0))
(define (version/lt v1 v2) (= (version/cmp v1 v2) -1))
(define (version/le v1 v2) (<= (version/cmp v1 v2) 0))
(define (version/gt v1 v2) (= (version/cmp v1 v2) 1))
(define (version/ge v1 v2) (>= (version/cmp v1 v2) 0))

(define (version/last versions)
  (let ((xs (if (vector? versions) (vector->list versions) versions)))
    (if (null? xs)
        void
        (let loop ((rem (cdr xs)) (best (car xs)))
          (if (null? rem)
              best
              (loop (cdr rem) (if (version/gt (car rem) best) (car rem) best)))))))

(define (bump-smallest v)
  (let ((pre (if (hash-contains? v "prerelease") (hash-get v "prerelease") #f)))
    (if pre
        (make-version (hash-get v "major") (hash-get v "minor") (hash-get v "patch")
                      (string-append pre ".0") void)
        (make-version (hash-get v "major") (hash-get v "minor") (+ (hash-get v "patch") 1)
                      "0" void))))

(define (make-range from to)
  (let ((h (if (void? from) (hash) (hash "from" from))))
    (if (and to (not (void? to)))
        (hash-insert h "to" to)
        h)))

(define (version/range-has? r ver)
  (let ((v (coerce-version ver)))
    (if (void? v)
        #f
        (let ((from (hash-get r "from"))
              (to (if (hash-contains? r "to") (hash-get r "to") void)))
          (if (and (not (void? to)) (version/eq from to))
              (version/eq v from)
              (and (version/ge v from)
                   (or (void? to) (version/lt v to))))))))

(define (strip-wildcard-parts s)
  (let ((res (string/gsub s "%.[%*x]" "")))
    (if (vector? res) (vector-ref res 0) res)))

(define (strip-prerelease-part s)
  (let ((res (string/gsub s "%-.*" "")))
    (if (vector? res) (vector-ref res 0) res)))

(define (version/range spec)
  (cond
    ((or (equal? spec "*") (equal? spec ""))
     (make-range (make-version 0 0 0 void void) void))
    ((let ((found (string/find spec " - " 1 #t)))
       (and found (not (void? found)) (vector? found)))
     (let* ((found (string/find spec " - " 1 #t))
            (idx (vector-ref found 0))
            (a (string/sub spec 1 (- idx 1)))
            (b (string/sub spec (+ idx 3)))
            (parts (split-many b "."))
            (ra (version/range a))
            (rb (version/range b)))
       (let ((to-key (if (= (length parts) 3) "from" "to")))
         (make-range (if (and (hash? ra) (hash-contains? ra "from")) (hash-get ra "from") void)
                     (if (and (hash? rb) (hash-contains? rb to-key)) (hash-get rb to-key) void)))))
    (else
     (let* ((low (string/gsub spec "[A-Z]" (lambda (c) (string (integer->char (+ 32 (char->integer (car (string->list c)))))))))
            (low-s (if (vector? low) (vector-ref low 0) spec))
            (m (string/match low-s "^([%^=<>~]*)(.*)$"))
            (mods (if (vector? m) (vector-ref m 0) ""))
            (ver-raw (if (vector? m) (vector-ref m 1) low-s))
            (ver-clean (strip-wildcard-parts ver-raw))
            (parts (split-many (strip-prerelease-part ver-clean) "."))
            (eff-mods (if (and (< (length parts) 3) (= (string-length mods) 0)) "~" mods))
            (sv (version/parse ver-clean)))
       (if (void? sv)
           void
           (let ((maj (hash-get sv "major"))
                 (min-v (hash-get sv "minor"))
                 (pat (hash-get sv "patch"))
                 (pre (if (hash-contains? sv "prerelease") (hash-get sv "prerelease") void)))
             (cond
               ((equal? eff-mods "<")
                (make-range (make-version 0 0 0 void void) sv))
               ((equal? eff-mods "<=")
                (make-range (make-version 0 0 0 void void) (bump-smallest sv)))
               ((equal? eff-mods ">")
                (make-range (bump-smallest sv) void))
               ((equal? eff-mods ">=")
                (make-range sv void))
               ((equal? eff-mods "~")
                (if (>= (length parts) 2)
                    (make-range sv (make-version maj (+ min-v 1) 0 pre void))
                    (make-range sv (make-version (+ maj 1) 0 0 pre void))))
               ((equal? eff-mods "^")
                (cond
                  ((not (= maj 0)) (make-range sv (make-version (+ maj 1) 0 0 pre void)))
                  ((not (= min-v 0)) (make-range sv (make-version 0 (+ min-v 1) 0 pre void)))
                  ((not (= pat 0)) (make-range sv (make-version 0 0 (+ pat 1) pre void)))
                  (else (make-range sv sv))))
               (else
                (make-range sv sv)))))))))

(define (version/intersect r1 r2)
  (let* ((f1 (hash-get r1 "from"))
         (f2 (hash-get r2 "from"))
         (t1 (if (hash-contains? r1 "to") (hash-get r1 "to") void))
         (t2 (if (hash-contains? r2 "to") (hash-get r2 "to") void))
         (from (if (version/le f1 f2) f2 f1))
         (to (if (or (void? t1) (and (not (void? t2)) (version/le t2 t1))) t2 t1)))
    (if (or (void? to)
            (version/lt from to)
            (and (version/eq from to)
                 (version/range-has? r1 from)
                 (version/range-has? r2 from)))
        (make-range from to)
        void)))
