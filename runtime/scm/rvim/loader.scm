;; rvim/loader — Pure Steel implementation of Neovim's `vim.loader` API (zero Lua bridge).
;; Mirrors `upstream/neovim/runtime/lua/vim/loader.lua`:
;;   loader/path, loader/enable, loader/disable, loader/find, loader/reset

(require-builtin rvim/api)
(require-builtin rvim/uv)
(require-builtin rvim/string)
(require "rvim/fs")

(provide
  loader/path
  loader/enable
  loader/disable
  loader/find
  loader/reset
  loader/enabled?)

(define loader/path
  (string-append (nvim_call_function "stdpath" (vector "cache")) "/luac"))

(define *loader-enabled* #f)
(define *indexed* (hash))

(define (loader/enabled?)
  *loader-enabled*)

(define (string-ends-with? s suffix)
  (let ((slen (string-length s))
        (plen (string-length suffix)))
    (and (>= slen plen)
         (equal? (substring s (- slen plen) slen) suffix))))

(define (stat-ok? st)
  (and (hash? st) (hash-contains? st "type")))

(define (get-rtp-paths)
  (let ((raw (nvim_get_runtime_file "" #t)))
    (let loop ((rem (if (vector? raw) (vector->list raw) raw))
               (acc '()))
      (if (null? rem)
          (reverse acc)
          (let ((p (fs/normalize (car rem))))
            (if (or (string-ends-with? p "/after")
                    (and (hash-contains? *indexed* p)
                         (= (hash-length (hash-get *indexed* p)) 0)))
                (loop (cdr rem) acc)
                (loop (cdr rem) (cons p acc))))))))

(define (lsmod path)
  (if (hash-contains? *indexed* path)
      (hash-get *indexed* path)
      (let ((lua-dir (string-append path "/lua"))
            (entries (hash)))
        (let ((st (uv-fs-stat lua-dir)))
          (when (and (stat-ok? st) (equal? (hash-get st "type") "directory"))
            (let ((dir-entries (fs/dir lua-dir)))
              (for-each
                (lambda (pair)
                  (let* ((name (car pair))
                         (t (cadr pair))
                         (modpath (string-append lua-dir "/" name))
                         (eff-t (if (string? t)
                                    t
                                    (let ((s (uv-fs-stat modpath)))
                                      (if (stat-ok? s) (hash-get s "type") #f))))
                         (nlen (string-length name))
                         (topname
                           (cond
                             ((or (string-ends-with? name ".lua")
                                  (string-ends-with? name ".dll"))
                              (substring name 0 (- nlen 4)))
                             ((string-ends-with? name ".so")
                              (substring name 0 (- nlen 3)))
                             ((or (equal? eff-t "link") (equal? eff-t "directory"))
                              name)
                             (else #f))))
                    (when topname
                      (set! entries
                            (hash-insert entries topname
                                         (hash "modpath" modpath "modname" topname))))))
                dir-entries))))
        (set! *indexed* (hash-insert *indexed* path entries))
        entries)))

(define (loader/find modname . rest)
  (let* ((opts (if (and (not (null? rest)) (hash? (car rest))) (car rest) (hash)))
         (m1 (vector-ref (string/gsub modname "/" ".") 0))
         (m2 (vector-ref (string/gsub m1 "^%.+" "") 0))
         (basename (vector-ref (string/gsub m2 "%." "/") 0))
         (dot-idx (string/find m2 "." 1 #t))
         (topmod (if (and (vector? dot-idx) (> (vector-length dot-idx) 0))
                     (string/sub m2 1 (- (vector-ref dot-idx 0) 1))
                     m2))
         (raw-pats (if (and (hash-contains? opts "patterns")
                            (not (void? (hash-get opts "patterns"))))
                       (let ((p (hash-get opts "patterns")))
                         (if (vector? p) (vector->list p) p))
                       (if (equal? topmod m2)
                           (list "/init.lua" ".lua")
                           (list ".lua" "/init.lua"))))
         (patterns (map (lambda (p) (string-append "/lua/" basename p)) raw-pats))
         (all? (and (hash-contains? opts "all") (hash-get opts "all")))
         (use-rtp? (if (hash-contains? opts "rtp")
                       (not (equal? (hash-get opts "rtp") #f))
                       #t))
         (extra-paths (if (hash-contains? opts "paths")
                          (let ((ps (hash-get opts "paths")))
                            (map fs/normalize (if (vector? ps) (vector->list ps) ps)))
                          '()))
         (results '()))
    (define (continue?)
      (or (null? results) all?))
    (define (search-paths paths)
      (let loop ((rem paths))
        (when (and (not (null? rem)) (continue?))
          (let* ((path (car rem))
                 (mods (lsmod path)))
            (if (equal? topmod "*")
                (let kloop ((keys (hash-keys->list mods)))
                  (when (and (not (null? keys)) (continue?))
                    (set! results (cons (hash-get mods (car keys)) results))
                    (kloop (cdr keys))))
                (when (hash-contains? mods topmod)
                  (let ploop ((pats patterns))
                    (when (and (not (null? pats)) (continue?))
                      (let* ((modpath (string-append path (car pats)))
                             (st (uv-fs-stat modpath)))
                        (when (stat-ok? st)
                          (set! results
                                (cons (hash "modpath" modpath
                                            "modname" m2
                                            "stat" st)
                                      results))))
                      (ploop (cdr pats)))))))
          (loop (cdr rem)))))
    (when use-rtp?
      (search-paths (get-rtp-paths)))
    (when (and (continue?) (not (null? extra-paths)))
      (search-paths extra-paths))
    (reverse results)))

(define (loader/reset . rest)
  (let ((path (if (null? rest) #f (car rest))))
    (if (string? path)
        (set! *indexed* (hash-remove *indexed* (fs/normalize path)))
        (set! *indexed* (hash))))
  void)

(define (loader/enable . rest)
  (let ((enable (if (null? rest)
                    #t
                    (let ((v (car rest)))
                      (if (void? v) #t v)))))
    (unless (equal? enable *loader-enabled*)
      (set! *loader-enabled* (if enable #t #f))
      (when *loader-enabled*
        (nvim_call_function "mkdir" (vector loader/path "p")))))
  void)

(define (loader/disable)
  (loader/enable #f))
