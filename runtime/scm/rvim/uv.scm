;; rvim/uv — Public aliases for the native uv module.

(require-builtin rvim/uv)

(provide
  uv/fs-stat
  uv/fs-stat-result
  uv/fs-lstat
  uv/fs-lstat-result
  uv/fs-fstat
  uv/fs-fstat-result
  uv/fs-scandir
  uv/fs-scandir-result
  uv/fs-scandir-next
  uv/fs-open
  uv/fs-open-result
  uv/fs-close
  uv/fs-close-result
  uv/fs-read
  uv/fs-read-result
  uv/fs-write
  uv/fs-write-result
  uv/fs-mkdir
  uv/fs-mkdir-result
  uv/fs-rmdir
  uv/fs-rmdir-result
  uv/fs-unlink
  uv/fs-unlink-result
  uv/fs-rename
  uv/fs-rename-result
  uv/fs-copyfile
  uv/fs-copyfile-result
  uv/fs-realpath
  uv/fs-realpath-result
  uv/fs-readlink
  uv/fs-readlink-result
  uv/fs-symlink
  uv/fs-symlink-result
  uv/fs-access
  uv/fs-chmod
  uv/fs-chmod-result
  uv/new-tcp
  uv/new-fs-event
  uv/new-timer
  uv/new-work
  uv/work-queue
  uv/new-pipe
  uv/spawn
  uv/kill
  uv/now
  uv/hrtime
  uv/cwd
  uv/os-homedir
  uv/os-tmpdir
  uv/os-uname
  uv/cpu-info
  loop)

(define loop
  (hash "cwd" uv-cwd "now" uv-now "hrtime" uv-hrtime))

;; Filesystem operations (19)

(define uv/fs-stat uv-fs-stat)
(define uv/fs-stat-result uv-fs-stat-result)

(define uv/fs-lstat uv-fs-lstat)
(define uv/fs-lstat-result uv-fs-lstat-result)

(define uv/fs-fstat uv-fs-fstat)
(define uv/fs-fstat-result uv-fs-fstat-result)

(define uv/fs-scandir uv-fs-scandir)
(define uv/fs-scandir-result uv-fs-scandir-result)

(define uv/fs-scandir-next uv-fs-scandir-next)

(define uv/fs-open uv-fs-open)
(define uv/fs-open-result uv-fs-open-result)

(define uv/fs-close uv-fs-close)
(define uv/fs-close-result uv-fs-close-result)

(define uv/fs-read uv-fs-read)
(define uv/fs-read-result uv-fs-read-result)

(define uv/fs-write uv-fs-write)
(define uv/fs-write-result uv-fs-write-result)

(define uv/fs-mkdir uv-fs-mkdir)
(define uv/fs-mkdir-result uv-fs-mkdir-result)

(define uv/fs-rmdir uv-fs-rmdir)
(define uv/fs-rmdir-result uv-fs-rmdir-result)

(define uv/fs-unlink uv-fs-unlink)
(define uv/fs-unlink-result uv-fs-unlink-result)

(define uv/fs-rename uv-fs-rename)
(define uv/fs-rename-result uv-fs-rename-result)

(define uv/fs-copyfile uv-fs-copyfile)
(define uv/fs-copyfile-result uv-fs-copyfile-result)

(define uv/fs-realpath uv-fs-realpath)
(define uv/fs-realpath-result uv-fs-realpath-result)

(define uv/fs-readlink uv-fs-readlink)
(define uv/fs-readlink-result uv-fs-readlink-result)

(define uv/fs-symlink uv-fs-symlink)
(define uv/fs-symlink-result uv-fs-symlink-result)

(define uv/fs-access uv-fs-access)

(define uv/fs-chmod uv-fs-chmod)
(define uv/fs-chmod-result uv-fs-chmod-result)

;; Handles, processes, timers, and system utilities (14)

(define uv/new-tcp uv-new-tcp)

(define uv/new-fs-event uv-new-fs-event)

(define uv/new-timer uv-new-timer)

(define uv/new-work uv-new-work)

(define uv/work-queue uv-work-queue)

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
