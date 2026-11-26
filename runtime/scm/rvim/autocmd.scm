;; rvim/autocmd — Autocmd, augroup, and user command facade over rvim/api (zero Lua bridge).

(require-builtin rvim/api)

(provide
  autocmd/create
  autocmd/delete
  autocmd/clear
  autocmd/get
  autocmd/exec
  augroup/create
  augroup/delete
  usercmd/create
  usercmd/delete
  usercmd/buf-create
  usercmd/buf-delete)

(define (autocmd/create event opts)
  (nvim_create_autocmd event opts))

(define (autocmd/delete id)
  (nvim_del_autocmd id))

(define (autocmd/clear . rest)
  (let ((opts (if (null? rest) (hash) (car rest))))
    (nvim_clear_autocmds opts)))

(define (autocmd/get . rest)
  (let ((opts (if (null? rest) (hash) (car rest))))
    (nvim_get_autocmds opts)))

(define (autocmd/exec event . rest)
  (let ((opts (if (null? rest) (hash) (car rest))))
    (nvim_exec_autocmds event opts)))

(define (augroup/create name . rest)
  (let ((opts (if (null? rest) (hash "clear" #t) (car rest))))
    (nvim_create_augroup name opts)))

(define (augroup/delete id-or-name)
  (if (integer? id-or-name)
      (nvim_del_augroup_by_id id-or-name)
      (nvim_del_augroup_by_name id-or-name)))

(define (usercmd/create name command . rest)
  (let ((opts (if (null? rest) (hash) (car rest))))
    (nvim_create_user_command name command opts)))

(define (usercmd/delete name)
  (nvim_del_user_command name))

(define (usercmd/buf-create buf name command . rest)
  (let ((opts (if (null? rest) (hash) (car rest))))
    (nvim_buf_create_user_command buf name command opts)))

(define (usercmd/buf-delete buf name)
  (nvim_buf_del_user_command buf name))
