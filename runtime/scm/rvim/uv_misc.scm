;; rvim/uv/misc — Time, OS, process, memory, system, DNS, WTF-8, and loop table.

(require-builtin rvim/uv)

(provide
  uv/now
  uv/hrtime
  uv/sleep
  uv/gettimeofday
  uv/clock-gettime
  uv/uptime
  uv/loadavg
  uv/cwd
  uv/chdir
  uv/exepath
  uv/os-homedir
  uv/os-tmpdir
  uv/os-uname
  uv/os-gethostname
  uv/os-getpid
  uv/os-getppid
  uv/os-get-passwd
  uv/os-getenv
  uv/os-setenv
  uv/os-unsetenv
  uv/os-environ
  uv/os-getpriority
  uv/os-setpriority
  uv/getpid
  uv/getuid
  uv/getgid
  uv/setuid
  uv/setgid
  uv/get-process-title
  uv/set-process-title
  uv/cpu-info
  uv/available-parallelism
  uv/cpumask-size
  uv/resident-set-memory
  uv/get-free-memory
  uv/get-total-memory
  uv/get-constrained-memory
  uv/get-available-memory
  uv/getrusage
  uv/getrusage-thread
  uv/version
  uv/version-string
  uv/disable-stdio-inheritance
  uv/guess-handle
  uv/translate-sys-error
  uv/pipe
  uv/socketpair
  uv/random
  uv/getaddrinfo
  uv/interface-addresses
  uv/if-indextoname
  uv/if-indextoiid
  uv/utf16-length-as-wtf8
  uv/utf16-to-wtf8
  uv/wtf8-length-as-utf16
  uv/wtf8-to-utf16
  loop)

(define loop
  (hash "cwd" uv-cwd "now" uv-now "hrtime" uv-hrtime))

(define uv/now uv-now)
(define uv/hrtime uv-hrtime)
(define uv/sleep uv-sleep)
(define uv/gettimeofday uv-gettimeofday)
(define uv/clock-gettime uv-clock-gettime)
(define uv/uptime uv-uptime)
(define uv/loadavg uv-loadavg)
(define uv/cwd uv-cwd)
(define uv/chdir uv-chdir)
(define uv/exepath uv-exepath)
(define uv/os-homedir uv-os-homedir)
(define uv/os-tmpdir uv-os-tmpdir)
(define uv/os-uname uv-os-uname)
(define uv/os-gethostname uv-os-gethostname)
(define uv/os-getpid uv-os-getpid)
(define uv/os-getppid uv-os-getppid)
(define uv/os-get-passwd uv-os-get-passwd)
(define uv/os-getenv uv-os-getenv)
(define uv/os-setenv uv-os-setenv)
(define uv/os-unsetenv uv-os-unsetenv)
(define uv/os-environ uv-os-environ)
(define uv/os-getpriority uv-os-getpriority)
(define uv/os-setpriority uv-os-setpriority)
(define uv/getpid uv-getpid)
(define uv/getuid uv-getuid)
(define uv/getgid uv-getgid)
(define uv/setuid uv-setuid)
(define uv/setgid uv-setgid)
(define uv/get-process-title uv-get-process-title)
(define uv/set-process-title uv-set-process-title)
(define uv/cpu-info uv-cpu-info)
(define uv/available-parallelism uv-available-parallelism)
(define uv/cpumask-size uv-cpumask-size)
(define uv/resident-set-memory uv-resident-set-memory)
(define uv/get-free-memory uv-get-free-memory)
(define uv/get-total-memory uv-get-total-memory)
(define uv/get-constrained-memory uv-get-constrained-memory)
(define uv/get-available-memory uv-get-available-memory)
(define uv/getrusage uv-getrusage)
(define uv/getrusage-thread uv-getrusage-thread)
(define uv/version uv-version)
(define uv/version-string uv-version-string)
(define uv/disable-stdio-inheritance uv-disable-stdio-inheritance)
(define uv/guess-handle uv-guess-handle)
(define uv/translate-sys-error uv-translate-sys-error)
(define uv/pipe uv-pipe)
(define uv/socketpair uv-socketpair)
(define uv/random uv-random)
(define uv/getaddrinfo uv-getaddrinfo)
(define uv/interface-addresses uv-interface-addresses)
(define uv/if-indextoname uv-if-indextoname)
(define uv/if-indextoiid uv-if-indextoiid)
(define uv/utf16-length-as-wtf8 uv-utf16-length-as-wtf8)
(define uv/utf16-to-wtf8 uv-utf16-to-wtf8)
(define uv/wtf8-length-as-utf16 uv-wtf8-length-as-utf16)
(define uv/wtf8-to-utf16 uv-wtf8-to-utf16)
