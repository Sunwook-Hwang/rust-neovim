;; rvim/uv/fs — Filesystem operations (falsy #f on error + *-result error-triple variants).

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
  uv/fs-fchmod
  uv/fs-fchown
  uv/fs-chown
  uv/fs-lchown
  uv/fs-link
  uv/fs-mkdtemp
  uv/fs-mkstemp
  uv/fs-fsync
  uv/fs-fdatasync
  uv/fs-ftruncate
  uv/fs-utime
  uv/fs-futime
  uv/fs-lutime
  uv/fs-opendir
  uv/fs-readdir
  uv/fs-closedir
  uv/fs-sendfile
  uv/fs-statfs)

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
(define uv/fs-fchmod uv-fs-fchmod)
(define uv/fs-fchown uv-fs-fchown)
(define uv/fs-chown uv-fs-chown)
(define uv/fs-lchown uv-fs-lchown)
(define uv/fs-link uv-fs-link)
(define uv/fs-mkdtemp uv-fs-mkdtemp)
(define uv/fs-mkstemp uv-fs-mkstemp)
(define uv/fs-fsync uv-fs-fsync)
(define uv/fs-fdatasync uv-fs-fdatasync)
(define uv/fs-ftruncate uv-fs-ftruncate)
(define uv/fs-utime uv-fs-utime)
(define uv/fs-futime uv-fs-futime)
(define uv/fs-lutime uv-fs-lutime)
(define uv/fs-opendir uv-fs-opendir)
(define uv/fs-readdir uv-fs-readdir)
(define uv/fs-closedir uv-fs-closedir)
(define uv/fs-sendfile uv-fs-sendfile)
(define uv/fs-statfs uv-fs-statfs)
