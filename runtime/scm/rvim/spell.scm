;; rvim/spell — Native Steel binding for `vim.spell.check` (zero Lua bridge).

(require-builtin rvim/codecs)

(provide
  spell/check)

(define (spell/check text)
  (spell-check text))
