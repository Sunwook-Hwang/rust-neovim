;; rvim/opt — Options, scoped variables, and environment facade over rvim/api (zero Lua bridge).

(require-builtin rvim/api)

(provide
  opt/get
  opt/set
  o/get
  o/set
  bo/get
  bo/set
  wo/get
  wo/set
  g/get
  g/set
  g/del
  b/get
  b/set
  b/del
  w/get
  w/set
  w/del
  env/get
  env/set)

;; Options (vim.opt / vim.o / vim.bo / vim.wo)

(define (opt/get name . rest)
  (let ((opts (if (null? rest) (hash) (car rest))))
    (nvim_get_option_value name opts)))

(define (opt/set name val . rest)
  (let ((opts (if (null? rest) (hash) (car rest))))
    (nvim_set_option_value name val opts)))

(define (o/get name)
  (nvim_get_option_value name (hash)))

(define (o/set name val)
  (nvim_set_option_value name val (hash)))

(define (bo/get name . rest)
  (let ((buf (if (null? rest) 0 (car rest))))
    (nvim_get_option_value name (hash "buf" buf))))

(define (bo/set name val . rest)
  (let ((buf (if (null? rest) 0 (car rest))))
    (nvim_set_option_value name val (hash "buf" buf))))

(define (wo/get name . rest)
  (let ((win (if (null? rest) 0 (car rest))))
    (nvim_get_option_value name (hash "win" win))))

(define (wo/set name val . rest)
  (let ((win (if (null? rest) 0 (car rest))))
    (nvim_set_option_value name val (hash "win" win))))

;; Global variables (vim.g)

(define (g/get name)
  (nvim_get_var name))

(define (g/set name val)
  (nvim_set_var name val))

(define (g/del name)
  (nvim_del_var name))

;; Buffer variables (vim.b)

(define (b/get name . rest)
  (let ((buf (if (null? rest) 0 (car rest))))
    (nvim_buf_get_var buf name)))

(define (b/set name val . rest)
  (let ((buf (if (null? rest) 0 (car rest))))
    (nvim_buf_set_var buf name val)))

(define (b/del name . rest)
  (let ((buf (if (null? rest) 0 (car rest))))
    (nvim_buf_del_var buf name)))

;; Window variables (vim.w)

(define (w/get name . rest)
  (let ((win (if (null? rest) 0 (car rest))))
    (nvim_win_get_var win name)))

(define (w/set name val . rest)
  (let ((win (if (null? rest) 0 (car rest))))
    (nvim_win_set_var win name val)))

(define (w/del name . rest)
  (let ((win (if (null? rest) 0 (car rest))))
    (nvim_win_del_var win name)))

;; Environment variables (vim.env)

(define (env/get name)
  (nvim_call_function "getenv" (vector name)))

(define (env/set name val)
  (nvim_call_function "setenv" (vector name val)))
