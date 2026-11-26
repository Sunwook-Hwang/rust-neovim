;; rvim/keymap — Keymap facade backed directly by Rust `rvim/fast` (zero Lua bridge, zero hash churn).

(require-builtin rvim/fast)

(provide
  keymap/set
  keymap/del)

(define keymap/set fast-keymap-set)
(define keymap/del fast-keymap-del)
