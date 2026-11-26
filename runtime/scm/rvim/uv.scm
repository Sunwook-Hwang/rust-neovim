;; rvim/uv — Thin facade over transitional rvim/bridge vim.uv (FLASH 33-symbol surface).
;; Swaps atomically to Chunk D's native rvim/uv (M4).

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

(define (uv/fs-stat . args)
  (lua/call "vim.uv" "fs_stat" (apply vector args)))

(define (uv/fs-lstat . args)
  (lua/call "vim.uv" "fs_lstat" (apply vector args)))

(define (uv/fs-fstat . args)
  (lua/call "vim.uv" "fs_fstat" (apply vector args)))

(define (uv/fs-scandir . args)
  (lua/call "vim.uv" "fs_scandir" (apply vector args)))

(define (uv/fs-scandir-next . args)
  (lua/call "vim.uv" "fs_scandir_next" (apply vector args)))

(define (uv/fs-open . args)
  (lua/call "vim.uv" "fs_open" (apply vector args)))

(define (uv/fs-close . args)
  (lua/call "vim.uv" "fs_close" (apply vector args)))

(define (uv/fs-read . args)
  (lua/call "vim.uv" "fs_read" (apply vector args)))

(define (uv/fs-write . args)
  (lua/call "vim.uv" "fs_write" (apply vector args)))

(define (uv/fs-mkdir . args)
  (lua/call "vim.uv" "fs_mkdir" (apply vector args)))

(define (uv/fs-rmdir . args)
  (lua/call "vim.uv" "fs_rmdir" (apply vector args)))

(define (uv/fs-unlink . args)
  (lua/call "vim.uv" "fs_unlink" (apply vector args)))

(define (uv/fs-rename . args)
  (lua/call "vim.uv" "fs_rename" (apply vector args)))

(define (uv/fs-copyfile . args)
  (lua/call "vim.uv" "fs_copyfile" (apply vector args)))

(define (uv/fs-realpath . args)
  (lua/call "vim.uv" "fs_realpath" (apply vector args)))

(define (uv/fs-readlink . args)
  (lua/call "vim.uv" "fs_readlink" (apply vector args)))

(define (uv/fs-symlink . args)
  (lua/call "vim.uv" "fs_symlink" (apply vector args)))

(define (uv/fs-access . args)
  (lua/call "vim.uv" "fs_access" (apply vector args)))

(define (uv/fs-chmod . args)
  (lua/call "vim.uv" "fs_chmod" (apply vector args)))

;; Handles, processes, timers, and system utilities (14)

(define (uv/new-tcp . args)
  (lua/call "vim.uv" "new_tcp" (apply vector args)))

(define (uv/new-fs-event . args)
  (lua/call "vim.uv" "new_fs_event" (apply vector args)))

(define (uv/new-timer . args)
  (lua/call "vim.uv" "new_timer" (apply vector args)))

(define (uv/new-work . args)
  (lua/call "vim.uv" "new_work" (apply vector args)))

(define (uv/new-pipe . args)
  (lua/call "vim.uv" "new_pipe" (apply vector args)))

(define (uv/spawn . args)
  (lua/call "vim.uv" "spawn" (apply vector args)))

(define (uv/kill . args)
  (lua/call "vim.uv" "kill" (apply vector args)))

(define (uv/now)
  (lua/call "vim.uv" "now" (vector)))

(define (uv/hrtime)
  (lua/call "vim.uv" "hrtime" (vector)))

(define (uv/cwd)
  (lua/call "vim.uv" "cwd" (vector)))

(define (uv/os-homedir)
  (lua/call "vim.uv" "os_homedir" (vector)))

(define (uv/os-tmpdir)
  (lua/call "vim.uv" "os_tmpdir" (vector)))

(define (uv/os-uname)
  (lua/call "vim.uv" "os_uname" (vector)))

(define (uv/cpu-info)
  (lua/call "vim.uv" "cpu_info" (vector)))
