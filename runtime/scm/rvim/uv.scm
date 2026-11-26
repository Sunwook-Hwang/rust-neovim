;; rvim/uv — Public aliases for the native uv module.

(require-builtin rvim/uv)
(require-builtin rvim/bridge)

(provide
  uv/fs-stat
  uv/fs-lstat
  uv/fs-fstat
  uv/fs-scandir
  uv/fs-scandir-next
  uv/fs-open
  uv/fs-close
  uv/fs-read
  uv/fs-write
  uv/fs-mkdir
  uv/fs-rmdir
  uv/fs-unlink
  uv/fs-rename
  uv/fs-copyfile
  uv/fs-realpath
  uv/fs-readlink
  uv/fs-symlink
  uv/fs-access
  uv/fs-chmod
  uv/new-tcp
  uv/new-fs-event
  uv/new-timer
  uv/new-work
  uv/new-pipe
  uv/spawn
  uv/kill
  uv/now
  uv/hrtime
  uv/cwd
  uv/os-homedir
  uv/os-tmpdir
  uv/os-uname
  uv/cpu-info)

;; Filesystem operations (19)

(define uv/fs-stat uv-fs-stat)

(define uv/fs-lstat uv-fs-lstat)

(define uv/fs-fstat uv-fs-fstat)

(define uv/fs-scandir uv-fs-scandir)

(define uv/fs-scandir-next uv-fs-scandir-next)

(define uv/fs-open uv-fs-open)

(define uv/fs-close uv-fs-close)

(define uv/fs-read uv-fs-read)

(define uv/fs-write uv-fs-write)

(define uv/fs-mkdir uv-fs-mkdir)

(define uv/fs-rmdir uv-fs-rmdir)

(define uv/fs-unlink uv-fs-unlink)

(define uv/fs-rename uv-fs-rename)

(define uv/fs-copyfile uv-fs-copyfile)

(define uv/fs-realpath uv-fs-realpath)

(define uv/fs-readlink uv-fs-readlink)

(define uv/fs-symlink uv-fs-symlink)

(define uv/fs-access uv-fs-access)

(define uv/fs-chmod uv-fs-chmod)

;; Handles, processes, timers, and system utilities (14)

(define uv/new-tcp uv-new-tcp)

(define uv/new-fs-event uv-new-fs-event)

(define uv/new-timer uv-new-timer)

(define (uv/new-work . args)
  (lua/call "vim.uv" "new_work" (apply vector args)))

(define uv/new-pipe uv-new-pipe)

(define uv/spawn uv-spawn)

(define uv/kill uv-kill)

(define uv/now uv-now)

(define uv/hrtime uv-hrtime)

(define uv/cwd uv-cwd)

(define uv/os-homedir uv-os-homedir)

(define uv/os-tmpdir uv-os-tmpdir)

(define uv/os-uname uv-os-uname)

(define uv/cpu-info uv-cpu-info)
