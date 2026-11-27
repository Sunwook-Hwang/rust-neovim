;; rvim/notify — Notification facade over rvim/api (zero Lua bridge).

(require-builtin rvim/api)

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

(define *notify-handler* #f)
(define *notified-once* (hash))

(define (set-notify-handler! handler)
  (set! *notify-handler* handler)
  void)

(define (notify msg . rest)
  (let* ((level (if (null? rest) (hash-get log-levels "INFO") (car rest)))
         (opts (if (or (null? rest) (null? (cdr rest))) (hash) (cadr rest))))
    (if (procedure? *notify-handler*)
        (*notify-handler* msg level opts)
        (nvim_notify msg level opts))))

(define (notify-once msg . rest)
  (if (hash-contains? *notified-once* msg)
      #f
      (begin
        (set! *notified-once* (hash-insert *notified-once* msg #t))
        (apply notify (cons msg rest))
        #t)))
