;; rvim/net — Pure Steel implementation of Neovim's `vim.net` API (zero Lua bridge).
;; Mirrors `upstream/neovim/runtime/lua/vim/net.lua`:
;;   net/request

(require-builtin rvim/api)
(require-builtin rvim/system)
(require-builtin rvim/string)
(require-builtin rvim/schedule-native)

(provide
  net/request)

(define (split-newlines-plain s)
  (let ((len (string-length s)))
    (define (loop i start acc)
      (cond
        ((= i len)
         (reverse (cons (substring s start len) acc)))
        ((equal? (substring s i (+ i 1)) "\n")
         (loop (+ i 1) (+ i 1) (cons (substring s start i) acc)))
        (else
         (loop (+ i 1) start acc))))
    (loop 0 0 '())))

(define (hash-opt h key default)
  (if (and (hash? h) (hash-contains? h key))
      (let ((v (hash-get h key)))
        (if (or (void? v) (equal? v #f))
            default
            v))
      default))

(define (net/request url . rest)
  (unless (string? url)
    (error "net/request: expected string url"))
  (let* ((opts (if (or (null? rest) (not (hash? (car rest))))
                   (hash)
                   (car rest)))
         (on-response (cond
                        ((and (not (null? rest)) (procedure? (car rest))) (car rest))
                        ((and (not (null? rest)) (not (null? (cdr rest))) (procedure? (cadr rest)))
                         (cadr rest))
                        (else #f)))
         (verbose? (and (hash? opts) (hash-contains? opts "verbose") (hash-get opts "verbose")))
         (retry (hash-opt opts "retry" 3))
         (outpath (hash-opt opts "outpath" #f))
         (outbuf (hash-opt opts "outbuf" #f))
         (base-args (if verbose?
                        (list "curl" "--verbose")
                        (list "curl" "--silent" "--show-error" "--fail")))
         (with-retry (append base-args (list "--location" "--retry" (number->string retry))))
         (with-out (if outpath
                       (append with-retry (list "--output" outpath))
                       with-retry))
         (argv (append with-out (list url)))
         (job (system-run
                argv
                (hash)
                (lambda (res)
                  (let* ((code (if (and (hash? res) (hash-contains? res "code"))
                                   (hash-get res "code")
                                   1))
                         (sig (if (and (hash? res) (hash-contains? res "signal"))
                                  (hash-get res "signal")
                                  0))
                         (raw-out (and (hash? res) (hash-contains? res "stdout") (hash-get res "stdout")))
                         (stdout (if (string? raw-out) raw-out ""))
                         (raw-err (and (hash? res) (hash-contains? res "stderr") (hash-get res "stderr")))
                         (stderr (if (string? raw-err) raw-err ""))
                         (err (cond
                                ((not (= sig 0))
                                 (string/format "Request killed with signal %d" sig))
                                ((not (= code 0))
                                 (if (> (string-length stderr) 0)
                                     stderr
                                     (string/format "Request failed with exit code %d" code)))
                                (else #f)))
                         (response (if (and (not err) on-response)
                                       (hash "body" stdout)
                                       #f)))
                    (schedule
                      (lambda ()
                        (when (and (= code 0) outbuf (nvim_buf_is_loaded outbuf))
                          (nvim_buf_set_lines outbuf 0 -1 #t (split-newlines-plain stdout)))))
                    (when on-response
                      (on-response err response)))))))
    (hash "close" (lambda () (system-kill job "sigint")))))
