;; rvim/uv_loop — Loop, metrics, idle/prepare/check, fs-poll, and handle/timer/fs-event getters.

(require-builtin rvim/uv)

(provide
  uv/backend-fd
  uv/backend-timeout
  uv/loop-alive
  uv/loop-close
  uv/loop-configure
  uv/loop-mode
  uv/metrics-idle-time
  uv/metrics-info
  uv/print-active-handles
  uv/print-all-handles
  uv/run
  uv/stop
  uv/update-time
  uv/walk
  uv/get-type
  uv/handle-get-type
  uv/timer-get-repeat
  uv/fs-event-getpath
  uv/new-fs-poll
  uv/fs-poll-start
  uv/fs-poll-stop
  uv/fs-poll-getpath
  uv/new-idle
  uv/idle-start
  uv/idle-stop
  uv/new-prepare
  uv/prepare-start
  uv/prepare-stop
  uv/new-check
  uv/check-start
  uv/check-stop)

(define uv/backend-fd uv-backend-fd)
(define uv/backend-timeout uv-backend-timeout)
(define uv/loop-alive uv-loop-alive)
(define uv/loop-close uv-loop-close)
(define uv/loop-configure uv-loop-configure)
(define uv/loop-mode uv-loop-mode)
(define uv/metrics-idle-time uv-metrics-idle-time)
(define uv/metrics-info uv-metrics-info)
(define uv/print-active-handles uv-print-active-handles)
(define uv/print-all-handles uv-print-all-handles)
(define uv/run uv-run)
(define uv/stop uv-stop)
(define uv/update-time uv-update-time)
(define uv/walk uv-walk)
(define uv/get-type uv-get-type)
(define uv/handle-get-type uv-handle-get-type)
(define uv/timer-get-repeat uv-timer-get-repeat)
(define uv/fs-event-getpath uv-fs-event-getpath)
(define uv/new-fs-poll uv-new-fs-poll)
(define uv/fs-poll-start uv-fs-poll-start)
(define uv/fs-poll-stop uv-fs-poll-stop)
(define uv/fs-poll-getpath uv-fs-poll-getpath)
(define uv/new-idle uv-new-idle)
(define uv/idle-start uv-idle-start)
(define uv/idle-stop uv-idle-stop)
(define uv/new-prepare uv-new-prepare)
(define uv/prepare-start uv-prepare-start)
(define uv/prepare-stop uv-prepare-stop)
(define uv/new-check uv-new-check)
(define uv/check-start uv-check-start)
(define uv/check-stop uv-check-stop)
