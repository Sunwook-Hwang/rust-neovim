;; rvim/schedule — Native main-loop scheduling, wait, and on-key facade.

(require-builtin rvim/schedule-native)
(require-builtin rvim/uv)
(require-builtin rvim/wait)

(provide
  schedule
  schedule-wrap
  defer-fn
  wait
  wait-until
  on-key)

(define (schedule-wrap callback)
  (unless (procedure? callback)
    (error "schedule-wrap: expected a procedure"))
  (lambda args
    (schedule (lambda () (apply callback args)))))

(define (defer-fn callback timeout)
  (unless (procedure? callback)
    (error "defer-fn: expected a callback"))
  (unless (integer? timeout)
    (error "defer-fn: expected an integer timeout"))
  (let ([timer (uv-new-timer)])
    (when (list? timer)
      (error "defer-fn: could not create timer" (cadr timer)))
    (let ([status (uv-timer-start
                    timer timeout 0
                    (lambda ()
                      (with-handler
                        (lambda (_)
                          (unless (uv-is-closing timer)
                            (uv-close timer)))
                        (schedule (lambda ()
                                    (unless (uv-is-closing timer)
                                      (uv-close timer))
                                    (callback))))))])
      (when (list? status)
        (uv-close timer)
        (error "defer-fn: could not start timer" (cadr status))))
    timer))
