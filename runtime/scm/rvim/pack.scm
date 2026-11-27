;; rvim/pack — Pure Steel implementation of Neovim's `vim.pack` API (zero Lua bridge).
;; Mirrors `upstream/neovim/runtime/lua/vim/pack.lua`:
;;   pack/add, pack/del, pack/get, pack/update

(require-builtin rvim/api)
(require-builtin rvim/uv)
(require-builtin rvim/system)
(require-builtin rvim/string)
(require "rvim/fs")
(require "rvim/json")
(require "rvim/notify")

(provide
  pack/add
  pack/del
  pack/get
  pack/update)

(define *active-plugins* (hash))
(define *active-order* '())

(define (get-plug-dir)
  (fs/joinpath (nvim_call_function "stdpath" (vector "data")) "site" "pack" "core" "opt"))

(define (get-lock-path)
  (fs/joinpath (nvim_call_function "stdpath" (vector "config")) "nvim-pack-lock.json"))

(define (stat-ok? st)
  (and (hash? st) (hash-contains? st "type")))

(define (dir-exists? p)
  (let ((st (uv-fs-stat p)))
    (and (stat-ok? st) (equal? (hash-get st "type") "directory"))))

(define (file-exists? p)
  (let ((st (uv-fs-stat p)))
    (and (stat-ok? st) (equal? (hash-get st "type") "file"))))

(define (trim-ws s)
  (if (string? s)
      (vector-ref (string/gsub s "^%s*(.-)%s*$" "%1") 0)
      ""))

(define (split-nonempty-lines s)
  (if (not (string? s))
      '()
      (let ((len (string-length s)))
        (define (loop i start acc)
          (cond
            ((= i len)
             (let ((seg (trim-ws (substring s start len))))
               (reverse (if (> (string-length seg) 0) (cons seg acc) acc))))
            ((equal? (substring s i (+ i 1)) "\n")
             (let ((seg (trim-ws (substring s start i))))
               (loop (+ i 1) (+ i 1) (if (> (string-length seg) 0) (cons seg acc) acc))))
            (else
             (loop (+ i 1) start acc))))
        (loop 0 0 '()))))

(define (run-git args cwd)
  (let* ((opts (if (string? cwd) (hash "cwd" cwd) (hash)))
         (job (system-run (cons "git" args) opts))
         (res (system-wait job 30000)))
    (if (hash? res)
        res
        (hash "code" 1 "stdout" "" "stderr" "git command timed out"))))

(define (git-stdout args cwd)
  (let ((res (run-git args cwd)))
    (if (= (hash-get res "code") 0)
        (let ((out (hash-get res "stdout")))
          (if (string? out) (trim-ws out) ""))
        #f)))

(define (git-head-rev path)
  (let ((rev (git-stdout (list "rev-parse" "HEAD") path)))
    (if (string? rev) rev "")))

(define (git-get-branches path)
  (let ((res (run-git (list "for-each-ref" "--format=%(refname:short)" "refs/heads" "refs/remotes/origin") path)))
    (if (= (hash-get res "code") 0)
        (let ((raw (split-nonempty-lines (hash-get res "stdout"))))
          (let loop ((rem raw) (seen (hash)) (acc '()))
            (if (null? rem)
                (reverse acc)
                (let* ((b (car rem))
                       (clean (vector-ref (string/gsub b "^origin/" "") 0)))
                  (if (or (equal? clean "HEAD") (equal? clean "origin") (hash-contains? seen clean))
                      (loop (cdr rem) seen acc)
                      (loop (cdr rem) (hash-insert seen clean #t) (cons clean acc)))))))
        '())))

(define (git-get-tags path)
  (let ((res (run-git (list "tag" "--list") path)))
    (if (= (hash-get res "code") 0)
        (split-nonempty-lines (hash-get res "stdout"))
        '())))

(define (read-lockfile)
  (let ((lp (get-lock-path)))
    (if (file-exists? lp)
        (let ((raw (fs/read-file lp)))
          (if (string? raw)
              (let ((parsed (with-handler (lambda (_) #f) (json/decode raw))))
                (if (and (hash? parsed) (hash-contains? parsed "plugins") (hash? (hash-get parsed "plugins")))
                    (hash-get parsed "plugins")
                    (hash)))
              (hash)))
        (hash))))

(define (write-lockfile plugins-map)
  (let* ((lp (get-lock-path))
         (dir (fs/dirname lp)))
    (when (string? dir)
      (nvim_call_function "mkdir" (vector dir "p")))
    (fs/write-file lp (json/encode (hash "plugins" plugins-map)))
    void))

(define (derive-name src)
  (let* ((s1 (vector-ref (string/gsub src "/+$" "") 0))
         (s2 (vector-ref (string/gsub s1 "%.git$" "") 0)))
    (fs/basename s2)))

(define (normalize-spec raw)
  (cond
    ((string? raw)
     (hash "src" raw "name" (derive-name raw)))
    ((hash? raw)
     (let* ((src (if (hash-contains? raw "src") (hash-get raw "src") (error "pack/add: spec missing src")))
            (name (if (and (hash-contains? raw "name") (string? (hash-get raw "name")))
                      (hash-get raw "name")
                      (derive-name src)))
            (out (hash "src" src "name" name)))
       (when (and (hash-contains? raw "version") (not (void? (hash-get raw "version"))) (hash-get raw "version"))
         (set! out (hash-insert out "version" (hash-get raw "version"))))
       (when (and (hash-contains? raw "data") (not (void? (hash-get raw "data"))))
         (set! out (hash-insert out "data" (hash-get raw "data"))))
       out))
    (else
     (error "pack/add: each spec must be a string or hash table"))))

(define (trigger-pack-event event-name kind spec path)
  (with-handler
    (lambda (_) void)
    (nvim_exec_autocmds
      event-name
      (hash "data" (hash "kind" kind "spec" spec "path" path))))
  void)

(define (to-list xs)
  (cond
    ((list? xs) xs)
    ((vector? xs) (vector->list xs))
    (else '())))

(define (member-str? s lst)
  (cond
    ((null? lst) #f)
    ((equal? s (car lst)) #t)
    (else (member-str? s (cdr lst)))))

(define (pack/add specs . rest)
  (let* ((opts (if (and (not (null? rest)) (hash? (car rest))) (car rest) (hash)))
         (load? (if (hash-contains? opts "load")
                    (not (equal? (hash-get opts "load") #f))
                    #t))
         (plug-dir (get-plug-dir))
         (lock (read-lockfile))
         (needs-lock? #f)
         (norm-specs (map normalize-spec (to-list specs))))
    (nvim_call_function "mkdir" (vector plug-dir "p"))
    (for-each
      (lambda (spec)
        (let* ((name (hash-get spec "name"))
               (src (hash-get spec "src"))
               (ver (and (hash-contains? spec "version") (hash-get spec "version")))
               (path (fs/joinpath plug-dir name))
               (installed? (dir-exists? path)))
          (unless installed?
            (trigger-pack-event "PackChangedPre" "install" spec path)
            (let ((clone-res (run-git (list "clone" "--quiet" src path) #f)))
              (unless (= (hash-get clone-res "code") 0)
                (error (string-append "pack/add: git clone failed for " name ": "
                                      (if (string? (hash-get clone-res "stderr"))
                                          (hash-get clone-res "stderr")
                                          "")))))
            (when (and (string? ver) (> (string-length ver) 0))
              (let ((co-res (run-git (list "checkout" "--quiet" ver) path)))
                (unless (= (hash-get co-res "code") 0)
                  (error (string-append "pack/add: git checkout failed for " name " (" ver ")")))))
            (trigger-pack-event "PackChanged" "install" spec path)
            (set! needs-lock? #t))
          (let* ((rev (git-head-rev path))
                 (entry (hash "src" src "rev" rev)))
            (when (and (string? ver) (> (string-length ver) 0))
              (set! entry (hash-insert entry "version" ver)))
            (when (not (hash-contains? lock name))
              (set! needs-lock? #t))
            (set! lock (hash-insert lock name entry)))
          (unless (hash-contains? *active-plugins* path)
            (set! *active-order* (append *active-order* (list path))))
          (set! *active-plugins*
                (hash-insert *active-plugins* path (hash "spec" spec "path" path)))
          (with-handler
            (lambda (_) void)
            (nvim_command (string-append (if load? "packadd " "packadd! ") name)))))
      norm-specs)
    (when needs-lock?
      (write-lockfile lock))
    void))

(define (pack/get . rest)
  (let* ((names-raw (if (null? rest) #f (car rest)))
         (has-names? (and names-raw (not (void? names-raw)) (or (list? names-raw) (vector? names-raw))))
         (names (if has-names? (to-list names-raw) #f))
         (opts (if (and (not (null? rest)) (not (null? (cdr rest))) (hash? (cadr rest)))
                   (cadr rest)
                   (hash)))
         (include-info? (if (hash-contains? opts "info")
                            (not (equal? (hash-get opts "info") #f))
                            #t))
         (lock (read-lockfile))
         (plug-dir (get-plug-dir))
         (by-name (hash))
         (ordered '()))
    ;; Active plugins first in insertion order
    (for-each
      (lambda (path)
        (when (hash-contains? *active-plugins* path)
          (let* ((rec (hash-get *active-plugins* path))
                 (spec (hash-get rec "spec"))
                 (name (hash-get spec "name")))
            (when (or (not has-names?) (member-str? name names))
              (let* ((ldata (if (hash-contains? lock name) (hash-get lock name) (hash)))
                     (rev (if (and (hash? ldata) (hash-contains? ldata "rev"))
                              (hash-get ldata "rev")
                              (git-head-rev path)))
                     (item (hash "spec" spec "path" path "rev" rev "active" #t)))
                (set! by-name (hash-insert by-name name item))
                (set! ordered (append ordered (list name))))))))
      *active-order*)
    ;; Inactive plugins from lockfile
    (for-each
      (lambda (name)
        (let ((path (fs/joinpath plug-dir name)))
          (when (and (not (hash-contains? *active-plugins* path))
                     (not (hash-contains? by-name name))
                     (or (not has-names?) (member-str? name names)))
            (let* ((ldata (hash-get lock name))
                   (spec (hash "name" name "src" (hash-get ldata "src")))
                   (spec2 (if (and (hash-contains? ldata "version") (hash-get ldata "version"))
                              (hash-insert spec "version" (hash-get ldata "version"))
                              spec))
                   (item (hash "spec" spec2 "path" path "rev" (hash-get ldata "rev") "active" #f)))
              (set! by-name (hash-insert by-name name item))
              (set! ordered (append ordered (list name)))))))
      (hash-keys->list lock))
    ;; Validate requested names and align order
    (let ((final-names
            (if has-names?
                (begin
                  (for-each
                    (lambda (n)
                      (unless (hash-contains? by-name n)
                        (error (string-append "Plugin `" n "` is not installed"))))
                    names)
                  names)
                ordered)))
      (map
        (lambda (n)
          (let ((item (hash-get by-name n)))
            (if include-info?
                (let ((p (hash-get item "path")))
                  (hash-insert
                    (hash-insert item "branches" (git-get-branches p))
                    "tags" (git-get-tags p)))
                item)))
        final-names))))

(define (pack/update . rest)
  (let* ((names-raw (if (null? rest) #f (car rest)))
         (has-names? (and names-raw (not (void? names-raw)) (or (list? names-raw) (vector? names-raw))))
         (names (if has-names? (to-list names-raw) #f))
         (opts (if (and (not (null? rest)) (not (null? (cdr rest))) (hash? (cadr rest)))
                   (cadr rest)
                   (hash)))
         (force? (and (hash-contains? opts "force") (hash-get opts "force")))
         (offline? (and (hash-contains? opts "offline") (hash-get opts "offline")))
         (target (if (and (hash-contains? opts "target") (string? (hash-get opts "target")))
                     (hash-get opts "target")
                     "version"))
         (plugs (pack/get (if has-names? names #f) (hash "info" #f)))
         (lock (read-lockfile))
         (needs-lock? #f))
    (if (null? plugs)
        (notify "Nothing to update" (hash-get log-levels "WARN"))
        (begin
          (for-each
            (lambda (p)
              (let* ((spec (hash-get p "spec"))
                     (name (hash-get spec "name"))
                     (path (hash-get p "path"))
                     (ldata (if (hash-contains? lock name) (hash-get lock name) (hash)))
                     (head-before (git-head-rev path)))
                (unless offline?
                  (run-git (list "fetch" "--quiet" "--tags" "--force" "origin") path))
                (let* ((target-ref
                         (cond
                           ((equal? target "lockfile")
                            (if (hash-contains? ldata "rev") (hash-get ldata "rev") head-before))
                           ((and (hash-contains? spec "version") (string? (hash-get spec "version")))
                            (hash-get spec "version"))
                           (else
                            (let ((r (git-stdout (list "rev-parse" "FETCH_HEAD") path)))
                              (if (string? r) r head-before)))))
                       (target-sha (or (git-stdout (list "rev-parse" target-ref) path) head-before)))
                  (when (and force? (not (equal? head-before target-sha)))
                    (trigger-pack-event "PackChangedPre" "update" spec path)
                    (run-git (list "checkout" "--quiet" target-sha) path)
                    (let ((new-rev (git-head-rev path)))
                      (set! lock (hash-insert lock name (hash-insert ldata "rev" new-rev)))
                      (set! needs-lock? #t))
                    (trigger-pack-event "PackChanged" "update" spec path)))))
            plugs)
          (when needs-lock?
            (write-lockfile lock))))
    void))

(define (rm-rf path)
  (let ((res (system-run (list "rm" "-rf" path) (hash))))
    (system-wait res 10000)
    void))

(define (pack/del names . rest)
  (let* ((name-list (to-list names))
         (opts (if (and (not (null? rest)) (hash? (car rest))) (car rest) (hash)))
         (force? (and (hash-contains? opts "force") (hash-get opts "force")))
         (plugs (pack/get name-list (hash "info" #f)))
         (lock (read-lockfile))
         (failed '()))
    (if (null? plugs)
        (notify "Nothing to remove" (hash-get log-levels "WARN"))
        (begin
          (for-each
            (lambda (p)
              (let* ((spec (hash-get p "spec"))
                     (name (hash-get spec "name"))
                     (path (hash-get p "path"))
                     (active? (hash-contains? *active-plugins* path)))
                (if (or (not active?) force?)
                    (begin
                      (trigger-pack-event "PackChangedPre" "delete" spec path)
                      (rm-rf path)
                      (set! *active-plugins* (hash-remove *active-plugins* path))
                      (set! lock (hash-remove lock name))
                      (notify (string-append "Removed plugin '" name "'") (hash-get log-levels "INFO"))
                      (trigger-pack-event "PackChanged" "delete" spec path))
                    (set! failed (append failed (list name))))))
            plugs)
          (write-lockfile lock)
          (unless (null? failed)
            (let loop ((rem (cdr failed)) (acc (car failed)))
              (if (null? rem)
                  (error (string-append
                           "Some plugins are active and were not deleted: " acc
                           ". Remove them from init.lua, restart, and try again."))
                  (loop (cdr rem) (string-append acc ", " (car rem))))))))
    void))
