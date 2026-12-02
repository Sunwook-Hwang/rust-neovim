;; rvim/opt — Options, scoped variables, and environment facade backed by Rust `rvim/fast` + `rvim/api`.

(require-builtin rvim/api)
(require-builtin rvim/fast)

(provide
  opt/get
  opt/set
  opt-local/get
  opt-local/set
  opt-global/get
  opt-global/set
  o/get
  o/set
  bo/get
  bo/set
  wo/get
  wo/set
  go/get
  go/set
  g/get
  g/set
  g/del
  g/try-get
  g/try-del
  b/get
  b/set
  b/del
  b/try-get
  b/try-del
  w/get
  w/set
  w/del
  w/try-get
  w/try-del
  t/get
  t/set
  t/del
  v/get
  v/set
  buf/has-overlong-line?
  env/get
  env/set)

;; Options (vim.opt / vim.opt_local / vim.opt_global / vim.o / vim.bo / vim.wo / vim.go)
(define opt/get fast-opt-get)
(define opt/set fast-opt-set)
(define (opt-local/get name . rest)
  (let ((opts (if (or (null? rest) (not (hash? (car rest)))) (hash) (car rest))))
    (fast-opt-get name (hash-insert opts "scope" "local"))))
(define (opt-local/set name val . rest)
  (let ((opts (if (or (null? rest) (not (hash? (car rest)))) (hash) (car rest))))
    (fast-opt-set name val (hash-insert opts "scope" "local"))))
(define (opt-global/get name . rest)
  (let ((opts (if (or (null? rest) (not (hash? (car rest)))) (hash) (car rest))))
    (fast-opt-get name (hash-insert opts "scope" "global"))))
(define (opt-global/set name val . rest)
  (let ((opts (if (or (null? rest) (not (hash? (car rest)))) (hash) (car rest))))
    (fast-opt-set name val (hash-insert opts "scope" "global"))))
(define o/get fast-o-get)
(define o/set fast-o-set)
(define bo/get fast-bo-get)
(define bo/set fast-bo-set)
(define wo/get fast-wo-get)
(define wo/set fast-wo-set)
(define (go/get name)
  (fast-opt-get name (hash "scope" "global")))
(define (go/set name val)
  (fast-opt-set name val (hash "scope" "global")))

;; Global variables (vim.g)

(define (get-scoped-var name lookup)
  (let ((value (with-handler (lambda (err) err) (lookup))))
    (cond
      ((not (error-object? value)) value)
      ((and (string? name)
            (equal? (error-object-message value) (string-append "Key not found: " name)))
       #f)
      (else (raise-error value)))))

(define (g/get name)
  (get-scoped-var name (lambda () (nvim_get_var name))))

(define (g/set name val)
  (nvim_set_var name val))

(define (g/del name)
  (nvim_del_var name))

(define g/try-get fast-g-try-get)
(define g/try-del fast-g-try-del)
(define b/try-get fast-b-try-get)
(define b/try-del fast-b-try-del)
(define w/try-get fast-w-try-get)
(define w/try-del fast-w-try-del)
(define buf/has-overlong-line? fast-buf-has-overlong-line?)

;; Buffer variables (vim.b)

(define (b/get name . rest)
  (let ((buf (if (null? rest) 0 (car rest))))
    (get-scoped-var name (lambda () (nvim_buf_get_var buf name)))))

(define (b/set name val . rest)
  (let ((buf (if (null? rest) 0 (car rest))))
    (nvim_buf_set_var buf name val)))

(define (b/del name . rest)
  (let ((buf (if (null? rest) 0 (car rest))))
    (nvim_buf_del_var buf name)))

;; Window variables (vim.w)

(define (w/get name . rest)
  (let ((win (if (null? rest) 0 (car rest))))
    (get-scoped-var name (lambda () (nvim_win_get_var win name)))))

(define (w/set name val . rest)
  (let ((win (if (null? rest) 0 (car rest))))
    (nvim_win_set_var win name val)))

(define (w/del name . rest)
  (let ((win (if (null? rest) 0 (car rest))))
    (nvim_win_del_var win name)))

;; Tabpage variables (vim.t)

(define (t/get name . rest)
  (let ((tab (if (null? rest) 0 (car rest))))
    (get-scoped-var name (lambda () (nvim_tabpage_get_var tab name)))))

(define (t/set name val . rest)
  (let ((tab (if (null? rest) 0 (car rest))))
    (nvim_tabpage_set_var tab name val)))

(define (t/del name . rest)
  (let ((tab (if (null? rest) 0 (car rest))))
    (nvim_tabpage_del_var tab name)))

;; Vim variables (vim.v)

(define (v/get name)
  (nvim_get_vvar name))

(define (v/set name val)
  (nvim_set_vvar name val))

;; Environment variables (vim.env)

(define (env/get name)
  (fast-fn-call "getenv" name))

(define (env/set name val)
  (fast-fn-call "setenv" name val)
  void)
