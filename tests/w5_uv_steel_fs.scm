;; Load through an editor engine with rvim/uv registered. Start with a unique
;; mkdtemp template, poll w5-fs-done? through the main loop, then clean up.
(require-builtin rvim/uv)

(define w5-fs-pending 0)
(define w5-fs-root #f)
(define w5-fs-path #f)
(define w5-fs-fd #f)

(define (w5-fs-done?)
  (= w5-fs-pending 0))

(define (w5-fs-test-start template)
  (set! w5-fs-pending 4)
  (set! w5-fs-root (uv-fs-mkdtemp template))
  (set! w5-fs-path (string-append w5-fs-root "/a"))
  (set! w5-fs-fd (uv-fs-open w5-fs-path "wx+" 384))
  (let* ((absent-path (string-append w5-fs-root "/missing"))
         (error-message (string-append "ENOENT: no such file or directory: " absent-path)))
    (define scan-request #f)
    (assert! (= (uv-fs-write w5-fs-fd (list "hel" "lo") 0) 5))
    (assert! (equal? (uv-fs-read w5-fs-fd 5 40) ""))
    (assert! (equal? (uv-fs-stat absent-path) #f))
    (assert! (equal? (uv-fs-lstat absent-path) #f))
    (assert! (equal? (uv-fs-readlink absent-path) #f))
    (assert! (equal? (uv-fs-realpath absent-path) #f))
    (assert! (equal? (uv-fs-scandir absent-path) #f))
    (assert! (equal? (uv-fs-open absent-path "r" 0) #f))
    (assert! (equal? (uv-fs-unlink absent-path) #f))
    (assert! (equal? (uv-fs-rmdir absent-path) #f))
    (assert! (equal? (uv-fs-stat-result absent-path) (values void error-message "ENOENT")))
    (assert! (equal? (uv-fs-lstat-result absent-path) (values void error-message "ENOENT")))
    (assert! (equal? (uv-fs-scandir-result absent-path) (values void error-message "ENOENT")))
    (assert! (equal? (uv-fs-open-result absent-path "r" 0) (values void error-message "ENOENT")))
    (assert! (equal? (uv-fs-access absent-path "R") #f))
    (assert! (equal? (uv-fs-access w5-fs-root "r") #t))

    (let ((scans (uv-fs-scandir w5-fs-root)))
      (assert! (equal? (uv-fs-scandir-next scans) (values "a" "file")))
      (assert! (equal? (uv-fs-scandir-next scans) (values))))

    (set! scan-request
          (uv-fs-scandir w5-fs-root
                         (lambda (err scan)
                           (assert! (equal? err void))
                           (assert! (eq? scan scan-request))
                           (assert! (equal? (uv-fs-scandir-next scan) (values "a" "file")))
                           (assert! (equal? (uv-fs-scandir-next scan) (values)))
                           (set! w5-fs-pending (- w5-fs-pending 1)))))
    (assert! (not (boolean? scan-request)))

    (uv-fs-stat absent-path
                (lambda arguments
                  (assert! (equal? arguments (list error-message)))
                  (set! w5-fs-pending (- w5-fs-pending 1))))
    (uv-fs-access absent-path "R"
                  (lambda (err allowed)
                    (assert! (equal? err void))
                    (assert! (equal? allowed #f))
                    (set! w5-fs-pending (- w5-fs-pending 1))))
    (uv-fs-read w5-fs-fd 5
                (lambda (err data)
                  (assert! (equal? err void))
                  (assert! (equal? data "hello"))
                  (set! w5-fs-pending (- w5-fs-pending 1))))))

(define (w5-fs-test-cleanup)
  (assert! (w5-fs-done?))
  (assert! (uv-fs-close w5-fs-fd))
  (assert! (uv-fs-unlink w5-fs-path))
  (assert! (uv-fs-rmdir w5-fs-root)))
