;; rvim/watch — Pure Steel implementation of Neovim's `vim._watch` API (zero Lua bridge).
;; Mirrors `upstream/neovim/runtime/lua/vim/_watch.lua`:
;;   watch/FileChangeType, watch/watch, watch/watchdirs, watch/inotify

(require-builtin rvim/api)
(require-builtin rvim/uv)
(require-builtin rvim/system)
(require-builtin rvim/string)
(require-builtin rvim/schedule-native)
(require "rvim/fs")
(require "rvim/notify")

(provide
  watch/FileChangeType
  watch/watch
  watch/watchdirs
  watch/inotify)

(define watch/FileChangeType
  (hash
    "Created" 1
    "Changed" 2
    "Deleted" 3))

(define (stat-ok? st)
  (and (hash? st) (hash-contains? st "type")))

(define (uv-err? val)
  (and (list? val) (not (null? val)) (equal? (car val) #f)))

(define (uv-err-msg val)
  (if (and (uv-err? val) (>= (length val) 2)) (cadr val) "unknown error"))

(define (uv-err-name val)
  (if (and (uv-err? val) (>= (length val) 3)) (caddr val) ""))

(define (pattern-match? pat path)
  (cond
    ((not pat) #f)
    ((procedure? pat) (not (not (pat path))))
    ((and (hash? pat) (hash-contains? pat "match") (procedure? (hash-get pat "match")))
     (not (not ((hash-get pat "match") path))))
    (else #f)))

(define (skip-path? path opts)
  (if (not (hash? opts))
      #f
      (let ((inc (and (hash-contains? opts "include_pattern") (hash-get opts "include_pattern")))
            (exc (and (hash-contains? opts "exclude_pattern") (hash-get opts "exclude_pattern"))))
        (cond
          ((and inc (not (void? inc)) (not (pattern-match? inc path))) #t)
          ((and exc (not (void? exc)) (pattern-match? exc path)) #t)
          (else #f)))))

(define (watch/watch path opts callback)
  (unless (string? path)
    (error "watch/watch: expected string path"))
  (unless (procedure? callback)
    (error "watch/watch: expected callback procedure"))
  (let* ((eff-opts (if (hash? opts) opts (hash)))
         (norm-path (fs/normalize path))
         (uvflags (if (and (hash-contains? eff-opts "uvflags")
                           (hash? (hash-get eff-opts "uvflags")))
                      (hash-get eff-opts "uvflags")
                      (hash)))
         (handle (uv-new-fs-event))
         (st0 (uv-fs-stat norm-path))
         (watching-dir? (and (stat-ok? st0) (equal? (hash-get st0 "type") "directory")))
         (start-res
           (uv-fs-event-start
             handle
             norm-path
             uvflags
             (lambda (err filename events)
               (when (and (string? err) (> (string-length err) 0))
                 (error (string-append "watch/watch: " err)))
               (let ((fullpath (if (and (string? filename) watching-dir?)
                                   (fs/normalize (fs/joinpath norm-path filename))
                                   norm-path)))
                 (unless (skip-path? fullpath eff-opts)
                   (let ((change-type
                           (cond
                             ((and (hash? events) (hash-contains? events "rename") (hash-get events "rename"))
                              (let ((st (uv-fs-stat fullpath)))
                                (if (stat-ok? st)
                                    (hash-get watch/FileChangeType "Created")
                                    (hash-get watch/FileChangeType "Deleted"))))
                             ((and (hash? events) (hash-contains? events "change") (hash-get events "change"))
                              (hash-get watch/FileChangeType "Changed"))
                             (else #f))))
                     (when change-type
                       (callback fullpath change-type)))))))))
    (if (uv-err? start-res)
        (begin
          (when (equal? (uv-err-name start-res) "ENOENT")
            (notify-once (string-append "watch.watch: " (uv-err-msg start-res))
                         (hash-get log-levels "INFO")))
          (unless (uv-is-closing handle)
            (uv-close handle))
          (lambda () void))
        (lambda ()
          (uv-fs-event-stop handle)
          (unless (uv-is-closing handle)
            (uv-close handle))
          void))))

(define (watch/watchdirs path opts callback)
  (unless (string? path)
    (error "watch/watchdirs: expected string path"))
  (unless (procedure? callback)
    (error "watch/watchdirs: expected callback procedure"))
  (let* ((eff-opts (if (hash? opts) opts (hash)))
         (debounce (if (and (hash-contains? eff-opts "debounce")
                            (integer? (hash-get eff-opts "debounce")))
                       (hash-get eff-opts "debounce")
                       500))
         (handles (hash))
         (timer (uv-new-timer))
         (filechanges (hash)))
    (define (process-changes)
      (let ((snapshot filechanges))
        (set! filechanges (hash))
        (for-each
          (lambda (fullpath)
            (let* ((changed? (hash-get snapshot fullpath))
                   (st (uv-fs-stat fullpath))
                   (change-type
                     (if (stat-ok? st)
                         (begin
                           (when (and (equal? (hash-get st "type") "directory")
                                      (not (hash-contains? handles fullpath)))
                             (let ((h (uv-new-fs-event)))
                               (set! handles (hash-insert handles fullpath h))
                               (uv-fs-event-start h fullpath (hash) (make-on-change fullpath))))
                           (if changed?
                               (hash-get watch/FileChangeType "Changed")
                               (hash-get watch/FileChangeType "Created")))
                         (begin
                           (when (hash-contains? handles fullpath)
                             (let ((h (hash-get handles fullpath)))
                               (unless (uv-is-closing h)
                                 (uv-close h)))
                             (set! handles (hash-remove handles fullpath)))
                           (hash-get watch/FileChangeType "Deleted")))))
              (callback fullpath change-type)))
          (hash-keys->list snapshot))))
    (define (make-on-change dirpath)
      (lambda (err filename events)
        (when (and (string? err) (> (string-length err) 0))
          (error (string-append "watch/watchdirs: " err)))
        (when (string? filename)
          (let ((fullpath (fs/joinpath dirpath filename)))
            (unless (skip-path? fullpath eff-opts)
              (unless (hash-contains? filechanges fullpath)
                (set! filechanges
                      (hash-insert filechanges fullpath
                                   (and (hash? events)
                                        (hash-contains? events "change")
                                        (hash-get events "change")))))
              (uv-timer-start timer debounce 0 process-changes))))))
    (let* ((root-handle (uv-new-fs-event))
           (start-res (uv-fs-event-start root-handle path (hash) (make-on-change path))))
      (set! handles (hash-insert handles path root-handle))
      (when (and (uv-err? start-res) (equal? (uv-err-name start-res) "ENOENT"))
        (notify-once (string-append "watch.watchdirs: " (uv-err-msg start-res))
                     (hash-get log-levels "INFO"))))
    (for-each
      (lambda (pair)
        (let ((name (car pair))
              (t (cadr pair)))
          (when (equal? t "directory")
            (let ((filepath (fs/joinpath path name)))
              (unless (skip-path? filepath eff-opts)
                (let ((h (uv-new-fs-event)))
                  (set! handles (hash-insert handles filepath h))
                  (uv-fs-event-start h filepath (hash) (make-on-change filepath))))))))
      (fs/dir path (hash "depth" 100)))
    (lambda ()
      (for-each
        (lambda (k)
          (let ((h (hash-get handles k)))
            (unless (uv-is-closing h)
              (uv-close h))))
        (hash-keys->list handles))
      (set! handles (hash))
      (uv-timer-stop timer)
      (unless (uv-is-closing timer)
        (uv-close timer))
      void)))

(define (split-ws s)
  (let ((len (string-length s)))
    (define (loop i start acc)
      (cond
        ((= i len)
         (reverse (if (< start len) (cons (substring s start len) acc) acc)))
        ((let ((c (substring s i (+ i 1))))
           (or (equal? c " ") (equal? c "\t") (equal? c "\r")))
         (loop (+ i 1) (+ i 1) (if (< start i) (cons (substring s start i) acc) acc)))
        (else
         (loop (+ i 1) start acc))))
    (loop 0 0 '())))

(define (split-nonempty-lines s)
  (let ((len (string-length s)))
    (define (loop i start acc)
      (cond
        ((= i len)
         (reverse (if (< start len) (cons (substring s start len) acc) acc)))
        ((equal? (substring s i (+ i 1)) "\n")
         (loop (+ i 1) (+ i 1) (if (< start i) (cons (substring s start i) acc) acc)))
        (else
         (loop (+ i 1) start acc))))
    (loop 0 0 '())))

(define (on-inotify-line line opts callback)
  (let ((parts (split-ws line)))
    (when (>= (length parts) 3)
      (let* ((dir (car parts))
             (event (cadr parts))
             (file (car (reverse parts)))
             (fullpath (fs/joinpath dir file)))
        (unless (skip-path? fullpath opts)
          (let ((change-type
                  (cond
                    ((or (equal? event "CREATE") (equal? event "MOVED_TO"))
                     (hash-get watch/FileChangeType "Created"))
                    ((or (equal? event "DELETE") (equal? event "MOVED_FROM"))
                     (hash-get watch/FileChangeType "Deleted"))
                    ((equal? event "MODIFY")
                     (hash-get watch/FileChangeType "Changed"))
                    (else #f))))
            (when change-type
              (callback fullpath change-type))))))))

(define (watch/inotify path opts callback)
  (let* ((eff-opts (if (hash? opts) opts (hash)))
         (argv (list "inotifywait"
                     "--quiet"
                     "--no-dereference"
                     "--monitor"
                     "--recursive"
                     "--event" "create"
                     "--event" "delete"
                     "--event" "modify"
                     "--event" "move"
                     (string-append "@" path "/.git")
                     path))
         (obj (system-run
                argv
                (hash
                  "env" (hash "LC_NUMERIC" "C")
                  "stderr" (lambda (err data)
                             (when (and (string? err) (> (string-length err) 0))
                               (error err))
                             (when (and (string? data) (> (string-length (vector-ref (string/gsub data "^%s*(.-)%s*$" "%1") 0)) 0))
                               (schedule
                                 (lambda ()
                                   (notify (string-append "inotify: " data)
                                           (hash-get log-levels "ERROR"))))))
                  "stdout" (lambda (err data)
                             (when (and (string? err) (> (string-length err) 0))
                               (error err))
                             (when (string? data)
                               (for-each
                                 (lambda (line) (on-inotify-line line eff-opts callback))
                                 (split-nonempty-lines data))))))))
    (lambda ()
      (system-kill obj 2)
      void)))
