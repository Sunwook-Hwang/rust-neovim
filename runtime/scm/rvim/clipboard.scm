;; OSC 52 clipboard facade (`rvim/clipboard`), backed by Rust `runtime_rs::plugins::osc52`.

(require-builtin rvim/api)
(require-builtin rvim/stdlib-native)
(require "rvim/wait")
(require "rvim/notify")

(provide
  osc52-copy
  osc52-paste
  osc52-copy-sequence
  osc52-parse-paste)

(define *esc* (string (integer->char 27)))

(define (osc52-copy reg)
  (lambda (lines)
    (osc52-send (osc52-copy-sequence reg lines))))

(define (osc52-paste reg)
  (let ((clipboard (if (equal? reg "+") "c" "p")))
    (lambda ()
      (let* ((contents #f)
             (id (nvim_create_autocmd
                   "TermResponse"
                   (hash
                     "callback"
                     (lambda (ev)
                       (let* ((data (if (and (hash? ev) (hash-contains? ev "data"))
                                        (hash-get ev "data")
                                        #f))
                              (resp (if (and (hash? data) (hash-contains? data "sequence"))
                                        (hash-get data "sequence")
                                        #f)))
                         (if (string? resp)
                             (let ((parsed (osc52-parse-paste resp)))
                               (if parsed
                                   (begin
                                     (set! contents parsed)
                                     #t)
                                   #f))
                             #f)))))))
        (osc52-send (string-append *esc* "]52;" clipboard ";?" *esc* "\\"))
        (let* ((res1 (wait 1000 (lambda () (not (equal? contents #f)))))
               (ok (vector-ref res1 0))
               (code (if (> (vector-length res1) 1) (vector-ref res1 1) 0)))
          (when (and (not ok) (equal? code -1))
            (nvim_echo
              (vector (vector "Waiting for OSC 52 response from the terminal. Press Ctrl-C to interrupt..."))
              #f
              (hash))
            (let ((res2 (wait 9000 (lambda () (not (equal? contents #f))))))
              (set! ok (vector-ref res2 0))
              (set! code (if (> (vector-length res2) 1) (vector-ref res2 1) 0))))
          (if (not ok)
              (begin
                (nvim_del_autocmd id)
                (cond
                  ((equal? code -1)
                   (notify "Timed out waiting for a clipboard response from the terminal"
                           (hash-get log-levels "WARN")))
                  ((equal? code -2)
                   (nvim_echo (vector (vector "")) #f (hash))))
                0)
              contents))))))
