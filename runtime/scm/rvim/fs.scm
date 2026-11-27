;; rvim/fs — Pure Steel + rvim/api implementations of all 8 FLASH vim.fs functions (zero Lua bridge).

(require-builtin rvim/api)
(require-builtin rvim/util)

(provide
  fs/abspath
  fs/basename
  fs/dirname
  fs/ext
  fs/joinpath
  fs/normalize
  fs/parents
  fs/relpath
  fs/rm
  fs/find
  fs/root
  fs/dir
  fs/read-file
  fs/write-file
  fs/read-bytes
  fs-abspath
  fs-basename
  fs-dirname
  fs-ext
  fs-joinpath
  fs-normalize
  fs-parents
  fs-relpath
  fs-rm
  fs-find
  fs-root
  fs-dir
  fs-read-file
  fs-write-file
  fs-read-bytes)

;; Internal string/path helpers

(define (replace-backslashes s)
  (string-join (split-many s "\\") "/"))

(define (strip-trailing-slashes path)
  (let ((len (string-length path)))
    (cond
      ((<= len 1) path)
      ((equal? (substring path (- len 1) len) "/")
       (strip-trailing-slashes (substring path 0 (- len 1))))
      (else path))))

(define (strip-leading-slashes path)
  (let ((len (string-length path)))
    (cond
      ((= len 0) path)
      ((equal? (substring path 0 1) "/")
       (strip-leading-slashes (substring path 1 len)))
      (else path))))

(define (path-absolute? path)
  (and (> (string-length path) 0)
       (equal? (substring path 0 1) "/")))

(define (collapse-segments parts acc absolute?)
  (if (null? parts)
      (reverse acc)
      (let ((seg (car parts))
            (rest (cdr parts)))
        (cond
          ((or (equal? seg "") (equal? seg "."))
           (collapse-segments rest acc absolute?))
          ((equal? seg "..")
           (cond
             ((and (not (null? acc)) (not (equal? (car acc) "..")))
              (collapse-segments rest (cdr acc) absolute?))
             (absolute?
              (collapse-segments rest acc absolute?))
             (else
              (collapse-segments rest (cons ".." acc) absolute?))))
          (else
           (collapse-segments rest (cons seg acc) absolute?))))))

;; 1. fs/basename
(define (fs/basename path)
  (let* ((clean (strip-trailing-slashes (replace-backslashes path))))
    (cond
      ((equal? clean "") "")
      ((equal? clean "/") "")
      (else
       (let ((parts (split-many clean "/")))
         (car (reverse parts)))))))

;; 2. fs/dirname
(define (fs/dirname path)
  (let* ((clean (strip-trailing-slashes (replace-backslashes path))))
    (cond
      ((equal? clean "") #f)
      ((equal? clean "/") "/")
      (else
       (let* ((parts (split-many clean "/"))
              (parent-parts (reverse (cdr (reverse parts)))))
         (cond
           ((null? parent-parts) ".")
           ((and (= (length parent-parts) 1) (equal? (car parent-parts) "")) "/")
           (else (string-join parent-parts "/"))))))))

;; 3. fs/joinpath
(define (fs/joinpath . parts)
  (define (join-acc rem acc)
    (if (null? rem)
        acc
        (let ((p (car rem)))
          (cond
            ((or (not (string? p)) (equal? p ""))
             (join-acc (cdr rem) acc))
            ((equal? acc "")
             (join-acc (cdr rem) (replace-backslashes p)))
            (else
             (let ((left (strip-trailing-slashes acc))
                   (right (strip-leading-slashes (replace-backslashes p))))
               (if (equal? left "/")
                   (join-acc (cdr rem) (string-append "/" right))
                   (join-acc (cdr rem) (string-append left "/" right)))))))))
  (join-acc parts ""))

;; 4. fs/normalize
(define (fs/normalize path . rest)
  (let* ((opts (if (null? rest) (hash) (car rest)))
         (expand-env? (if (and (hash? opts) (hash-contains? opts "expand_env"))
                          (hash-get opts "expand_env")
                          #t))
         (p0 (replace-backslashes path))
         (p1 (if (and expand-env?
                      (> (string-length p0) 0)
                      (equal? (substring p0 0 1) "~"))
                 (replace-backslashes (nvim_call_function "expand" (vector p0)))
                 p0))
         (abs? (path-absolute? p1))
         (segs (collapse-segments (split-many p1 "/") '() abs?)))
    (cond
      ((and abs? (null? segs)) "/")
      (abs? (string-append "/" (string-join segs "/")))
      ((null? segs) ".")
      (else (string-join segs "/")))))

;; 5. fs/parents
(define (fs/parents start)
  (define (walk cur acc)
    (let ((parent (fs/dirname cur)))
      (if (or (not parent) (equal? parent cur))
          (reverse acc)
          (walk parent (cons parent acc)))))
  (walk (fs/normalize start) '()))

;; Internal filesystem entry helpers via rvim/api

(define (entry-type full-path)
  (let ((ft (nvim_call_function "getftype" (vector full-path))))
    (cond
      ((equal? ft "dir") "directory")
      ((equal? ft "link") "link")
      ((equal? ft "file") "file")
      ((equal? ft "") #f)
      (else ft))))

(define (read-dir-names dir-path)
  (let ((res (nvim_call_function "readdir" (vector dir-path))))
    (cond
      ((list? res) res)
      ((vector? res) (vector->list res))
      (else '()))))

;; 8. fs/dir
(define (fs/dir path . rest)
  (let* ((opts (if (null? rest) (hash) (car rest)))
         (max-depth (if (and (hash? opts) (hash-contains? opts "depth"))
                        (hash-get opts "depth")
                        1))
         (root (fs/normalize path)))
    (define (walk dir rel-prefix depth)
      (let ((names (read-dir-names dir)))
        (define (collect rem acc)
          (if (null? rem)
              (reverse acc)
              (let* ((name (car rem))
                     (full (fs/joinpath dir name))
                     (rel (if (equal? rel-prefix "") name (fs/joinpath rel-prefix name)))
                     (t (entry-type full))
                     (acc1 (cons (list rel (if t t "unknown")) acc)))
                (if (and (equal? t "directory") (> depth 1))
                    (let ((sub (walk full rel (- depth 1))))
                      (collect (cdr rem) (append (reverse sub) acc1)))
                    (collect (cdr rem) acc1)))))
        (collect names '())))
    (walk root "" max-depth)))

;; 6. fs/find
(define (make-name-matcher names)
  (cond
    ((procedure? names) names)
    ((string? names) (lambda (name _path) (equal? name names)))
    ((list? names) (lambda (name _path) (if (member name names) #t #f)))
    ((vector? names)
     (let ((lst (vector->list names)))
       (lambda (name _path) (if (member name lst) #t #f))))
    (else (error! "fs/find: names must be a string, list, vector, or predicate"))))

(define (type-matches? want-type full-path)
  (if (not want-type)
      #t
      (equal? (entry-type full-path) want-type)))

(define (match-in-dir dir matcher want-type limit found)
  (let ((names (read-dir-names dir)))
    (define (scan rem acc)
      (cond
        ((null? rem) acc)
        ((and limit (>= (length acc) limit)) acc)
        (else
         (let* ((name (car rem))
                (full (fs/joinpath dir name)))
           (if (and (matcher name dir) (type-matches? want-type full))
               (scan (cdr rem) (cons full acc))
               (scan (cdr rem) acc))))))
    (scan names found)))

(define (fs/find names . rest)
  (let* ((opts (if (null? rest) (hash) (car rest)))
         (start-raw (if (and (hash? opts) (hash-contains? opts "path"))
                        (hash-get opts "path")
                        (nvim_call_function "getcwd" (vector))))
         (start (fs/normalize start-raw))
         (upward? (and (hash? opts)
                       (hash-contains? opts "upward")
                       (hash-get opts "upward")))
         (stop (if (and (hash? opts) (hash-contains? opts "stop") (hash-get opts "stop"))
                   (fs/normalize (hash-get opts "stop"))
                   #f))
         (want-type (if (and (hash? opts) (hash-contains? opts "type"))
                        (hash-get opts "type")
                        #f))
         (limit (if (and (hash? opts) (hash-contains? opts "limit"))
                    (hash-get opts "limit")
                    1)))
    (if (and upward? (not (procedure? names)))
        (fs-find-upward-raw names start stop want-type limit)
        (let ((start-dir (if (equal? (entry-type start) "directory")
                             start
                             (or (fs/dirname start) start)))
              (matcher (make-name-matcher names)))
          (if upward?
              (begin
                (define (walk-up dirs acc)
                  (cond
                    ((null? dirs) (reverse acc))
                    ((and limit (>= (length acc) limit)) (reverse acc))
                    ((and stop (equal? (car dirs) stop)) (reverse acc))
                    (else
                     (let ((acc1 (match-in-dir (car dirs) matcher want-type limit acc)))
                       (walk-up (cdr dirs) acc1)))))
                (walk-up (cons start-dir (fs/parents start-dir)) '()))
              (begin
                (define (walk-down queue acc)
                  (cond
                    ((null? queue) (reverse acc))
                    ((and limit (>= (length acc) limit)) (reverse acc))
                    (else
                     (let* ((dir (car queue))
                            (acc1 (match-in-dir dir matcher want-type limit acc))
                            (subdirs
                             (filter
                               (lambda (p) (equal? (entry-type p) "directory"))
                               (map (lambda (n) (fs/joinpath dir n)) (read-dir-names dir)))))
                       (walk-down (append (cdr queue) subdirs) acc1)))))
                (walk-down (list start-dir) '())))))))

;; 7. fs/root
(define (fs/root source marker)
  (let* ((path
          (cond
            ((integer? source)
             (let ((bname (nvim_call_function "bufname" (vector source))))
               (if (or (not (string? bname)) (equal? bname ""))
                   (nvim_call_function "getcwd" (vector))
                   (nvim_call_function "fnamemodify" (vector bname ":p")))))
            ((string? source) source)
            (else (nvim_call_function "getcwd" (vector)))))
         (found (fs/find marker (hash "path" path "upward" #t "limit" 1))))
    (if (null? found)
        #f
        (fs/dirname (car found)))))

;; 9. fs/abspath (matches vim.fs.abspath)
(define (expand-home-prefix path)
  (let ((len (string-length path)))
    (if (and (> len 0) (equal? (substring path 0 1) "~"))
        (if (or (= len 1)
                (equal? (substring path 1 2) "/")
                (equal? (substring path 1 2) "\\"))
            (let ((home (nvim_call_function "expand" (vector "~"))))
              (if (= len 1)
                  home
                  (string-append home (substring path 1 len))))
            path)
        path)))

(define (fs/abspath path)
  (unless (string? path)
    (error! "fs/abspath: path must be a string"))
  (let* ((p0 (replace-backslashes (expand-home-prefix path))))
    (if (path-absolute? p0)
        p0
        (let ((cwd (replace-backslashes (nvim_call_function "getcwd" (vector)))))
          (if (equal? p0 ".")
              cwd
              (fs/joinpath cwd p0))))))

;; 10. fs/relpath (matches vim.fs.relpath)
(define (fs/relpath base target . _rest)
  (unless (string? base)
    (error! "fs/relpath: base must be a string"))
  (unless (string? target)
    (error! "fs/relpath: target must be a string"))
  (let ((b (fs/normalize (fs/abspath base)))
        (t (fs/normalize (fs/abspath target))))
    (if (equal? b t)
        "."
        (let* ((prefix (if (equal? b "/") "/" (string-append b "/")))
               (plen (string-length prefix))
               (tlen (string-length t)))
          (if (and (>= tlen plen) (equal? (substring t 0 plen) prefix))
              (substring t plen tlen)
              #f)))))

;; 11. fs/ext (matches vim.fs.ext)
(define (fs/ext file . _rest)
  (unless (string? file)
    (error! "fs/ext: file must be a string"))
  (nvim_call_function "fnamemodify" (vector file ":e")))

;; 12. fs/rm (matches vim.fs.rm)
(define (fs/rm path . rest)
  (unless (string? path)
    (error! "fs/rm: path must be a string"))
  (let* ((opts (if (or (null? rest) (not (hash? (car rest)))) (hash) (car rest)))
         (recursive? (if (and (hash-contains? opts "recursive") (hash-get opts "recursive")) #t #f))
         (force? (if (and (hash-contains? opts "force") (hash-get opts "force")) #t #f)))
    (fs-rm-raw path recursive? force?)))

(define fs-abspath fs/abspath)
(define fs-basename fs/basename)
(define fs-dirname fs/dirname)
(define fs-ext fs/ext)
(define fs-joinpath fs/joinpath)
(define fs-normalize fs/normalize)
(define fs-parents fs/parents)
(define fs-relpath fs/relpath)
(define fs-rm fs/rm)
(define fs-find fs/find)
(define fs-root fs/root)
(define fs-dir fs/dir)

(define fs-read-file fs-read-file-raw)
(define fs-write-file fs-write-file-raw)
(define fs-read-bytes fs-read-bytes-raw)
(define fs/read-file fs-read-file-raw)
(define fs/write-file fs-write-file-raw)
(define fs/read-bytes fs-read-bytes-raw)
