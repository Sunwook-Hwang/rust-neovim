;; rvim/notify — Notification facade over rvim/api (zero Lua bridge).

(require-builtin rvim/api)
(require-builtin rvim/steel)

(provide
  log
  log-levels
  notify
  notify-once
  set-notify-handler!)

(define log-levels
  (hash
    "TRACE" 0
    "DEBUG" 1
    "INFO"  2
    "WARN"  3
    "ERROR" 4
    "OFF"   5))

(define log
  (hash "levels" log-levels))

(define *notified-once* (hash))

;; The handler is held in Rust so every nvim_notify call reaches it; #f clears it.
(define (set-notify-handler! handler)
  (steel-notify-handler! handler)
  void)

;; A handler gets the arguments as given (string levels, procedures in opts);
;; nvim_notify gets a numeric level, mapping names like "WARN".
(define (notify msg . rest)
  (let* ((level (if (null? rest) (hash-get log-levels "INFO") (car rest)))
         (opts (if (or (null? rest) (null? (cdr rest))) (hash) (cadr rest)))
         (handled (steel-notify-call msg level opts)))
    (if handled
        (car handled)
        (nvim_notify msg
                     (if (string? level) (or (hash-try-get log-levels level) level) level)
                     opts))))

(define (notify-once msg . rest)
  (if (hash-contains? *notified-once* msg)
      #f
      (begin
        (set! *notified-once* (hash-insert *notified-once* msg #t))
        (apply notify (cons msg rest))
        #t)))
