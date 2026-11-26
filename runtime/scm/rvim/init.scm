;; rvim/init — Core facade re-export entry point.

(require "rvim/keymap")
(require "rvim/opt")
(require "rvim/autocmd")
(require "rvim/fn")
(require "rvim/cmd")
(require "rvim/notify")
(require "rvim/json")
(require "rvim/fs")
(require "rvim/ui")
(require "rvim/hl")

(provide
  ;; rvim/keymap
  keymap/set
  keymap/del
  ;; rvim/opt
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
  env/set
  ;; rvim/autocmd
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
  usercmd/buf-delete
  ;; rvim/fn
  fn/call
  fn/call-dict
  fn/executable?
  fn/expand
  fn/fnamemodify
  fn/stdpath
  fn/getcwd
  ;; rvim/cmd
  cmd/exec
  cmd/run
  ;; rvim/notify
  log-levels
  notify
  notify-once
  set-notify-handler!
  ;; rvim/json
  json/encode
  json/decode
  ;; rvim/fs
  fs/basename
  fs/dirname
  fs/joinpath
  fs/normalize
  fs/parents
  fs/find
  fs/root
  fs/dir
  ;; rvim/ui
  ui/select
  ui/input
  ui/open
  ui/set-select-handler!
  ui/set-input-handler!
  ;; rvim/hl
  hl/set
  hl/get
  hl/on-yank
  hl/hl-op)
