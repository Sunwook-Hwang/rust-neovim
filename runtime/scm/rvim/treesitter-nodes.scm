;; rvim/treesitter-nodes — Native Tree-sitter parser, LanguageTree, highlighter,
;; node/range utilities, captures, foldexpr, inspect_tree, and node selection.

(require-builtin rvim/treesitter-nodes)
(require-builtin rvim/treesitter)
(require-builtin rvim/api)

(provide
  treesitter/get-parser
  treesitter/get-string-parser
  treesitter/languagetree
  treesitter/highlighter
  treesitter/get-node
  treesitter/get-node-range
  treesitter/get-node-text
  treesitter/get-range
  treesitter/is-ancestor
  treesitter/is-in-node-range
  treesitter/node-contains
  treesitter/get-captures-at-pos
  treesitter/get-captures-at-cursor
  treesitter/foldexpr
  treesitter/inspect-tree
  treesitter/select)

(define (buf->source bufnr)
  (let* ((lines (nvim_buf_get_lines bufnr 0 -1 #f))
         (lst (if (vector? lines) (vector->list lines) lines)))
    (string-join lst "\n")))

(define (resolve-buf-lang bufnr lang-opt)
  (if (and (string? lang-opt) (> (string-length lang-opt) 0))
      lang-opt
      (let ((ft (nvim_get_option_value "filetype" (hash "buf" bufnr))))
        (or (ts-get-lang ft) ft))))

(define (treesitter/get-string-parser str lang . opts)
  (apply ts-get-string-parser (cons str (cons lang opts))))

(define (treesitter/get-parser . args)
  (let* ((bufnr (if (pair? args) (car args) 0))
         (lang-opt (if (and (pair? args) (pair? (cdr args))) (cadr args) #f))
         (lang (resolve-buf-lang bufnr lang-opt))
         (src (buf->source bufnr))
         (parsed (ts-get-string-parser src lang)))
    (hash-insert parsed "bufnr" bufnr)))

(define (treesitter/languagetree source lang . opts)
  (let ((src (if (number? source) (buf->source source) source)))
    (apply ts-get-string-parser (cons src (cons lang opts)))))

(define (treesitter/highlighter . args)
  (let ((bufnr (if (pair? args) (car args) 0)))
    (ts-highlighter-state bufnr)))

(define (treesitter/get-node . args)
  (let* ((opts (if (and (pair? args) (hash? (car args))) (car args) (hash)))
         (bufnr (if (hash-contains? opts "bufnr") (hash-get opts "bufnr") 0))
         (lang-opt (if (hash-contains? opts "lang") (hash-get opts "lang") #f))
         (lang (resolve-buf-lang bufnr lang-opt))
         (pos (if (hash-contains? opts "pos")
                  (hash-get opts "pos")
                  (let ((cur (nvim_win_get_cursor 0)))
                    (let ((r (if (vector? cur) (vector-ref cur 0) (car cur)))
                          (c (if (vector? cur) (vector-ref cur 1) (cadr cur))))
                      (list (- r 1) c)))))
         (row (if (vector? pos) (vector-ref pos 0) (car pos)))
         (col (if (vector? pos) (vector-ref pos 1) (cadr pos)))
         (src (buf->source bufnr)))
    (ts-node-at-pos src lang row col)))

(define (treesitter/get-node-range node)
  (ts-get-node-range node))

(define (treesitter/get-range node . rest)
  (apply ts-get-range (cons node rest)))

(define (treesitter/get-node-text node source . opts)
  (let ((src (if (number? source) (buf->source source) source)))
    (apply ts-get-node-text (cons node (cons src opts)))))

(define (treesitter/is-ancestor dest source)
  (ts-is-ancestor dest source))

(define (treesitter/is-in-node-range node line col)
  (ts-is-in-node-range node line col))

(define (treesitter/node-contains node range)
  (ts-node-contains node range))

(define (treesitter/get-captures-at-pos bufnr row col)
  (let* ((lang (resolve-buf-lang bufnr #f))
         (src (buf->source bufnr)))
    (ts-captures-at-source-pos src lang row col)))

(define (treesitter/get-captures-at-cursor . args)
  (let* ((winnr (if (pair? args) (car args) 0))
         (bufnr (nvim_win_get_buf winnr))
         (cur (nvim_win_get_cursor winnr))
         (row (- (if (vector? cur) (vector-ref cur 0) (car cur)) 1))
         (col (if (vector? cur) (vector-ref cur 1) (cadr cur)))
         (caps (treesitter/get-captures-at-pos bufnr row col)))
    (map (lambda (c) (hash-get c "capture")) (vector->list caps))))

(define (treesitter/foldexpr . args)
  (let ((lnum (if (pair? args) (car args) (nvim_get_vvar "lnum")))
        (minlines (nvim_get_option_value "foldminlines" (hash "win" 0)))
        (nestmax (nvim_get_option_value "foldnestmax" (hash "win" 0)))
        (ft (nvim_get_option_value "filetype" (hash "buf" 0))))
    (ts-foldexpr lnum minlines nestmax ft)))

(define (treesitter/inspect-tree . args)
  (let* ((opts (if (and (pair? args) (hash? (car args))) (car args) (hash)))
         (bufnr (if (hash-contains? opts "bufnr") (hash-get opts "bufnr") 0))
         (lang (resolve-buf-lang bufnr (if (hash-contains? opts "lang") (hash-get opts "lang") #f)))
         (src (buf->source bufnr))
         (tree-str (ts-format-tree src lang))
         (out-buf (nvim_create_buf #f #t)))
    (nvim_buf_set_lines out-buf 0 -1 #f (split-many tree-str "\n"))
    (nvim_set_option_value "filetype" "query" (hash "buf" out-buf))
    out-buf))

(define (treesitter/select . args)
  (let* ((opts (if (and (pair? args) (hash? (car args))) (car args) (hash)))
         (node (treesitter/get-node opts)))
    (if (hash? node)
        (treesitter/get-node-range node)
        void)))
