;; rvim/treesitter — Native Tree-sitter facade backed by Rust `runtime_rs::treesitter`.

(require-builtin rvim/treesitter)

(provide
  treesitter/start
  treesitter/stop
  treesitter/language)

(define (treesitter/start . rest)
  (apply ts-start rest))

(define (treesitter/stop . rest)
  (apply ts-stop rest))

(define (treesitter/language fn-name . args)
  (cond
    [(equal? fn-name "get_lang") (apply ts-get-lang args)]
    [(equal? fn-name "add") (apply ts-language-add args)]
    [(equal? fn-name "register") (apply ts-language-register args)]
    [(equal? fn-name "get_filetypes") (apply ts-language-get-filetypes args)]
    [else (error "treesitter/language: unsupported function" fn-name)]))
