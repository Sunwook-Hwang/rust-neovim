;; rvim/treesitter — Tree-sitter facade (FLASH 3-symbol surface).
;; Transitional rvim/bridge until Chunk F's native rvim/treesitter lands (M5).

(require-builtin rvim/bridge)

(provide
  treesitter/start
  treesitter/stop
  treesitter/language)

(define (treesitter/start . rest)
  (lua/call "vim.treesitter" "start" (apply vector rest)))

(define (treesitter/stop . rest)
  (lua/call "vim.treesitter" "stop" (apply vector rest)))

(define (treesitter/language fn-name . args)
  (lua/call "vim.treesitter.language" fn-name (apply vector args)))
