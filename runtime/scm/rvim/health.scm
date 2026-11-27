;; rvim/health — Pure Steel implementation of Neovim's `vim.health` API (zero Lua bridge).
;; Mirrors `upstream/neovim/runtime/lua/vim/health.lua`:
;;   health/start, health/info, health/ok, health/warn, health/error
;; plus report inspection/reset helpers for callers and differential tests.

(require-builtin rvim/api)
(require-builtin rvim/string)

(provide
  health/start
  health/info
  health/ok
  health/warn
  health/error
  health/get-report
  health/get-summary
  health/reset!)

(define *health-output* '())
(define *health-warn-count* 0)
(define *health-error-count* 0)

(define (health/reset!)
  (set! *health-output* '())
  (set! *health-warn-count* 0)
  (set! *health-error-count* 0)
  void)

(define (health/get-report)
  (reverse *health-output*))

(define (health/get-summary)
  (hash "warn" *health-warn-count* "error" *health-error-count*))

(define (split-newlines s)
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

(define (join-newlines lines)
  (if (null? lines)
      ""
      (let loop ((rest (cdr lines)) (acc (car lines)))
        (if (null? rest)
            acc
            (loop (cdr rest) (string-append acc "\n" (car rest)))))))

(define (leading-ws-len line ch)
  (let ((len (string-length line)))
    (let loop ((i 0))
      (if (and (< i len) (equal? (substring line i (+ i 1)) ch))
          (loop (+ i 1))
          i))))

(define (leading-space-or-tab line)
  (let ((len (string-length line)))
    (let loop ((i 0))
      (if (< i len)
          (let ((c (substring line i (+ i 1))))
            (if (or (equal? c " ") (equal? c "\t"))
                (loop (+ i 1))
                (substring line 0 i)))
          line))))

(define (text-indent size s)
  (let* ((lines (split-newlines s))
         (prefix #f)
         (old-indent #f))
    ;; Scan non-empty lines to find common leading indent char and minimum count.
    (let scan ((rem lines))
      (unless (null? rem)
        (let ((line (car rem)))
          (when (> (string-length line) 0)
            (let* ((ws (leading-space-or-tab line))
                   (ws-len (string-length ws)))
              (if (= ws-len 0)
                  (set! old-indent 0)
                  (begin
                    (unless prefix
                      (set! prefix (substring ws 0 1)))
                    (let ((n (leading-ws-len ws prefix)))
                      (set! old-indent (if old-indent (min old-indent n) n)))))))
          (unless (equal? old-indent 0)
            (scan (cdr rem))))))
    (let ((eff-old (if old-indent old-indent 0))
          (eff-pfx (if prefix prefix " ")))
      (if (= eff-old size)
          s
          (let* ((new-ind (string/rep eff-pfx size))
                 (old-pat (string/rep eff-pfx eff-old))
                 (old-pat-len (string-length old-pat)))
            (join-newlines
              (map
                (lambda (line)
                  (if (= (string-length line) 0)
                      ""
                      (let ((rest
                              (if (and (>= (string-length line) old-pat-len)
                                       (equal? (substring line 0 old-pat-len) old-pat))
                                  (substring line old-pat-len (string-length line))
                                  line)))
                        (string-append new-ind rest))))
                lines)))))))

(define (indent-after-line1 s columns)
  (vector-ref (string/gsub (text-indent columns s) "^%s+" "") 0))

(define (help-to-link s)
  (nvim_call_function
    "substitute"
    (vector s "\\v:h%[elp] ([^|][^\"\\r\\n ]+)" ":help |\\1|" "g")))

(define (normalize-advice-list raw)
  (cond
    ((not raw) '())
    ((string? raw) (list raw))
    ((list? raw) raw)
    ((vector? raw) (vector->list raw))
    (else '())))

(define (format-report-message status msg rest-args)
  (let* ((head (if (equal? status "")
                   "- "
                   (string-append "- " status " ")))
         (base (string-append head (indent-after-line1 msg 2)))
         (advice-raw (if (null? rest-args) #f (car rest-args)))
         (with-advice
           (if advice-raw
               (let ((items (normalize-advice-list advice-raw)))
                 (let loop ((rem items) (acc (string-append base "\n  - ADVICE:")))
                   (if (null? rem)
                       acc
                       (let ((item (car rem)))
                         (loop (cdr rem)
                               (if item
                                   (string-append acc "\n    - " (indent-after-line1 item 6))
                                   acc))))))
               base)))
    (help-to-link with-advice)))

(define (collect-output! text)
  (for-each
    (lambda (line)
      (set! *health-output* (cons line *health-output*)))
    (split-newlines text)))

(define (health/start name)
  (collect-output! (string-append "\n" name " ~"))
  void)

(define (health/info msg)
  (collect-output! (format-report-message "" msg '()))
  void)

(define (health/ok msg)
  (collect-output! (format-report-message "✅ OK" msg '()))
  void)

(define (health/warn msg . rest)
  (collect-output! (format-report-message "⚠️ WARNING" msg rest))
  (set! *health-warn-count* (+ *health-warn-count* 1))
  void)

(define (health/error msg . rest)
  (collect-output! (format-report-message "❌ ERROR" msg rest))
  (set! *health-error-count* (+ *health-error-count* 1))
  void)
