;; rvim/treesitter-language — Tree-sitter language registry, inspection & ABI version helpers
;; Mirrors `vim.treesitter.language.*` and `vim.treesitter.{language_version,minimum_language_version}`.

(require-builtin rvim/treesitter)

(provide
  treesitter/language-version
  treesitter/minimum-language-version
  treesitter/language-get-filetypes
  treesitter/language-register
  treesitter/language-inspect
  treesitter/language-require-language)

(define treesitter/language-version (ts-language-version))
(define treesitter/minimum-language-version (ts-minimum-language-version))

(define (treesitter/language-get-filetypes lang)
  (vector->list (ts-language-get-filetypes lang)))

(define (treesitter/language-register lang filetypes)
  (ts-language-register lang filetypes))

(define (treesitter/language-inspect lang)
  (ts-language-inspect lang))

(define (treesitter/language-require-language lang . rest)
  (let* ((path (if (>= (length rest) 1) (list-ref rest 0) #f))
         (silent (if (>= (length rest) 2) (list-ref rest 1) #f))
         (symbol-name (if (>= (length rest) 3) (list-ref rest 2) #f)))
    (if silent
        (with-handler
          (lambda (_err) #f)
          (ts-language-require lang path #t symbol-name)
          #t)
        (ts-language-require lang path #t symbol-name))))
