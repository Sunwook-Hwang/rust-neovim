;; rvim/opt — Options, scoped variables, and environment facade backed by Rust `rvim/fast` + `rvim/api`.

(require-builtin rvim/api)
(require-builtin rvim/fast)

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

;; Options (vim.opt / vim.o / vim.bo / vim.wo) — direct Rust builtins (zero hash allocation).
(define opt/get fast-opt-get)
(define opt/set fast-opt-set)
(define o/get fast-o-get)
(define o/set fast-o-set)
(define bo/get fast-bo-get)
(define bo/set fast-bo-set)
(define wo/get fast-wo-get)
(define wo/set fast-wo-set)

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
  (fast-fn-call "getenv" name))

(define (env/set name val)
  (fast-fn-call "setenv" name val)
  void)
