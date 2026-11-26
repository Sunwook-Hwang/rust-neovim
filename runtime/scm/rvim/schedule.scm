;; rvim/schedule — Main loop scheduling facade.

(require-builtin rvim/bridge)
(require-builtin rvim/schedule-native)
(require-builtin rvim/uv)

(provide
  schedule
  defer-fn
  wait
  on-key)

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

(define (wait time . rest)
  (lua/call "vim" "wait" (apply vector (cons time rest))))

(define (on-key callback . rest)
  (lua/call "vim" "on_key" (apply vector (cons callback rest))))
