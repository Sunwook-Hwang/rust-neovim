;; rvim/cmd — Ex command execution facade over rvim/api (zero Lua bridge).

(require-builtin rvim/api)

(provide
  cmd/exec
  cmd/run)

(define (cmd/exec src . rest)
  (let ((opts (if (null? rest) (hash) (car rest))))
    (nvim_exec2 src opts)))

(define (cmd/run cmd-dict . rest)
  (let ((opts (if (null? rest) (hash) (car rest))))
    (nvim_cmd cmd-dict opts)))
