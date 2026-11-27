;; rvim/uv_thread — Thread, async handle, and semaphore exports backed by
;; `crates/core/src/runtime_rs/uv/steel/threads.rs`.

(require-builtin rvim/uv)

(provide
  uv/new-async
  uv/async-send
  uv/async-close
  uv/async-is-closing
  uv/new-thread
  uv/thread-self
  uv/thread-equal
  uv/thread-join
  uv/thread-detach
  uv/thread-getpriority
  uv/thread-setpriority
  uv/thread-getaffinity
  uv/thread-setaffinity
  uv/thread-getcpu
  uv/thread-getname
  uv/thread-setname
  uv/new-sem
  uv/sem-post
  uv/sem-wait
  uv/sem-trywait)

(define uv/new-async uv-new-async)
(define uv/async-send uv-async-send)
(define uv/async-close uv-async-close)
(define uv/async-is-closing uv-async-is-closing)

(define uv/new-thread uv-new-thread)
(define uv/thread-self uv-thread-self)
(define uv/thread-equal uv-thread-equal)
(define uv/thread-join uv-thread-join)
(define uv/thread-detach uv-thread-detach)
(define uv/thread-getpriority uv-thread-getpriority)
(define uv/thread-setpriority uv-thread-setpriority)
(define uv/thread-getaffinity uv-thread-getaffinity)
(define uv/thread-setaffinity uv-thread-setaffinity)
(define uv/thread-getcpu uv-thread-getcpu)
(define uv/thread-getname uv-thread-getname)
(define uv/thread-setname uv-thread-setname)

(define uv/new-sem uv-new-sem)
(define uv/sem-post uv-sem-post)
(define uv/sem-wait uv-sem-wait)
(define uv/sem-trywait uv-sem-trywait)
