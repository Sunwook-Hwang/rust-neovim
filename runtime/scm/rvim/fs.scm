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

;; Path functions below are line-for-line ports of runtime/lua/vim/fs.lua (non-Windows
;; branch: `\` is not a separator, as in nvim on Linux and macOS).

;; Index of the last "/" in `s`, or #f.
(define (last-slash s)
  (let loop ((i (- (string-length s) 1)))
    (cond
      ((< i 0) #f)
      ((char=? (string-ref s i) #\/) i)
      (else (loop (- i 1))))))

(define (ends-with-slash? s)
  (let ((len (string-length s)))
    (and (> len 0) (char=? (string-ref s (- len 1)) #\/))))

(define (starts-with? s prefix)
  (let ((n (string-length prefix)))
    (and (>= (string-length s) n) (equal? (substring s 0 n) prefix))))

;; vim.fs.dirname
(define (fs/dirname path)
  (let ((slash (last-slash path))
        (len (string-length path)))
    (cond
      ((not slash) ".")
      ;; "/" or "/name" (exactly one slash, the leading one)
      ((= slash 0) "/")
      ((ends-with-slash? path) (substring path 0 (- len 1)))
      ;; `file:match('^(/?.+)/')`: everything before the last slash
      (else (substring path 0 slash)))))

;; vim.fs.basename
(define (fs/basename path)
  (let ((slash (last-slash path)))
    (cond
      ((ends-with-slash? path) "")
      ((not slash) path)
      (else (substring path (+ slash 1) (string-length path))))))

;; Collapse runs of "/" into one (`gsub('//+', '/')`).
(define (squeeze-slashes s)
  (let loop ((chars (string->list s)) (prev-slash? #f) (acc '()))
    (cond
      ((null? chars) (list->string (reverse acc)))
      ((char=? (car chars) #\/)
       (loop (cdr chars) #t (if prev-slash? acc (cons #\/ acc))))
      (else (loop (cdr chars) #f (cons (car chars) acc))))))

;; vim.fs.joinpath
(define (fs/joinpath . parts)
  (squeeze-slashes
   (string-join (filter (lambda (p) (and (string? p) (> (string-length p) 0))) parts) "/")))

;; `expand_home`: a leading "~" becomes the home directory (uv.os_homedir: $HOME first).
(define (home-dir)
  (let* ((env (nvim_call_function "getenv" (vector "HOME")))
         (home (if (and (string? env) (> (string-length env) 0))
                   env
                   (nvim_call_function "expand" (vector "~"))))
         (len (string-length home)))
    (if (and (> len 0) (char=? (string-ref home (- len 1)) #\/))
        (substring home 0 (- len 1))
        home)))

(define (expand-home path)
  (if (starts-with? path "~")
      (string-append (home-dir) (substring path 1 (string-length path)))
      path))

;; `path:gsub('%$([%w_]+)', uv.os_getenv)`: unset variables are left as written.
(define (env-name-char? c)
  (let ((n (char->integer c)))
    (or (and (>= n 48) (<= n 57)) (and (>= n 65) (<= n 90)) (and (>= n 97) (<= n 122)) (= n 95))))

(define (expand-env-vars path)
  (let loop ((chars (string->list path)) (acc '()))
    (cond
      ((null? chars) (list->string (reverse acc)))
      ((and (char=? (car chars) #\$) (pair? (cdr chars)) (env-name-char? (cadr chars)))
       (let take ((rest (cdr chars)) (name '()))
         (if (and (pair? rest) (env-name-char? (car rest)))
             (take (cdr rest) (cons (car rest) name))
             (let* ((var (list->string (reverse name)))
                    (value (nvim_call_function "getenv" (vector var)))
                    (text (if (string? value) value (string-append "$" var))))
               (loop rest (append (reverse (string->list text)) acc))))))
      (else (loop (cdr chars) (cons (car chars) acc))))))

;; `path_resolve_dot`
(define (resolve-dot path)
  (let ((absolute? (path-absolute? path)))
    (string-append (if absolute? "/" "")
                   (string-join (collapse-segments (split-many path "/") '() absolute?) "/"))))

;; vim.fs.normalize (opts: expand_env)
(define (fs/normalize path . rest)
  (let* ((opts (if (null? rest) (hash) (car rest)))
         (expand-env? (if (and (hash? opts) (hash-contains? opts "expand_env"))
                          (hash-get opts "expand_env")
                          #t)))
    (if (equal? path "")
        ""
        (let* ((p1 (expand-home path))
               (p2 (if expand-env? (expand-env-vars p1) p1))
               (double-slash? (and (starts-with? p2 "//") (not (starts-with? p2 "///"))))
               (p3 (string-append (if double-slash? "/" "") (resolve-dot p2))))
          (if (equal? p3 "") "." p3)))))

;; 5. fs/parents
(define (fs/parents start)
  (define (walk cur acc)
    (let ((parent (fs/dirname cur)))
      (if (equal? parent cur)
          (reverse acc)
          (walk parent (cons parent acc)))))
  (walk start '()))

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
             (if (equal? (nvim_get_option_value "buftype" (hash "buf" source)) "")
                 (nvim_buf_get_name source)
                 (nvim_call_function "getcwd" (vector))))
            ((string? source) source)
            (else (error! "fs/root: source must be a string or buffer number"))))
         (opts (hash "path" (fs/abspath path) "upward" #t))
         (markers (cond
                    ((list? marker) marker)
                    ((vector? marker) (vector->list marker))
                    (else (list marker)))))
    (let search ((remaining markers))
      (if (null? remaining)
          #f
          (let* ((mark (car remaining))
                 (found (fs/find (if (vector? mark) (vector->list mark) mark) opts)))
            (if (null? found)
                (search (cdr remaining))
                (fs/dirname (car found))))))))

;; 9. fs/abspath (matches vim.fs.abspath)
(define (fs/abspath path)
  (unless (string? path)
    (error! "fs/abspath: path must be a string"))
  (let ((p (expand-home path)))
    (if (path-absolute? p)
        p
        (let ((cwd (nvim_call_function "getcwd" (vector))))
          (if (equal? p ".")
              cwd
              (fs/joinpath cwd p))))))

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
