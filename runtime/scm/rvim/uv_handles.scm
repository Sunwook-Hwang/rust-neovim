;; rvim/uv/handles — Core handles, TCP/Pipe streams, timers, fs-event, process, and work.

(require-builtin rvim/uv)

(provide
  uv/close
  uv/is-closing
  uv/new-tcp
  uv/tcp-bind
  uv/tcp-connect
  uv/tcp-connect-host
  uv/tcp-getsockname
  uv/tcp-getpeername
  uv/tcp-listen
  uv/tcp-accept
  uv/tcp-read-start
  uv/tcp-read-stop
  uv/tcp-write
  uv/tcp-shutdown
  uv/tcp-write-queue-size
  uv/new-fs-event
  uv/fs-event-start
  uv/fs-event-stop
  uv/new-timer
  uv/timer-start
  uv/timer-stop
  uv/timer-again
  uv/timer-set-repeat
  uv/timer-get-due-in
  uv/new-work
  uv/work-queue
  uv/queue-work
  uv/new-pipe
  uv/pipe-open
  uv/pipe-bind
  uv/pipe-connect
  uv/pipe-listen
  uv/pipe-accept
  uv/pipe-read-start
  uv/pipe-read-stop
  uv/pipe-write
  uv/pipe-shutdown
  uv/spawn
  uv/process-get-pid
  uv/process-kill
  uv/kill)

(define uv/close uv-close)
(define uv/is-closing uv-is-closing)
(define uv/new-tcp uv-new-tcp)
(define uv/tcp-bind uv-tcp-bind)
(define uv/tcp-connect uv-tcp-connect)
(define uv/tcp-connect-host uv-tcp-connect-host)
(define uv/tcp-getsockname uv-tcp-getsockname)
(define uv/tcp-getpeername uv-tcp-getpeername)
(define uv/tcp-listen uv-tcp-listen)
(define uv/tcp-accept uv-tcp-accept)
(define uv/tcp-read-start uv-tcp-read-start)
(define uv/tcp-read-stop uv-tcp-read-stop)
(define uv/tcp-write uv-tcp-write)
(define uv/tcp-shutdown uv-tcp-shutdown)
(define uv/tcp-write-queue-size uv-tcp-get-write-queue-size)
(define uv/new-fs-event uv-new-fs-event)
(define uv/fs-event-start uv-fs-event-start)
(define uv/fs-event-stop uv-fs-event-stop)
(define uv/new-timer uv-new-timer)
(define uv/timer-start uv-timer-start)
(define uv/timer-stop uv-timer-stop)
(define uv/timer-again uv-timer-again)
(define uv/timer-set-repeat uv-timer-set-repeat)
(define uv/timer-get-due-in uv-timer-due-in)
(define uv/new-work uv-new-work)
(define uv/work-queue uv-work-queue)
(define uv/queue-work uv-work-queue)
(define uv/new-pipe uv-new-pipe)
(define uv/pipe-open uv-pipe-open)
(define uv/pipe-bind uv-pipe-bind)
(define uv/pipe-connect uv-pipe-connect)
(define uv/pipe-listen uv-pipe-listen)
(define uv/pipe-accept uv-pipe-accept)
(define uv/pipe-read-start uv-pipe-read-start)
(define uv/pipe-read-stop uv-pipe-read-stop)
(define uv/pipe-write uv-pipe-write)
(define uv/pipe-shutdown uv-pipe-shutdown)
(define uv/spawn uv-spawn)
(define uv/process-get-pid uv-process-get-pid)
(define uv/process-kill uv-process-kill)
(define uv/kill uv-kill)
