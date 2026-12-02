;; rvim/treesitter-nodes — Native Tree-sitter parser, LanguageTree, highlighter,
;; node/range utilities, captures, foldexpr, inspect_tree, and node selection.

(require-builtin rvim/treesitter-nodes)
(require-builtin rvim/treesitter)
(require-builtin rvim/api)
(require "rvim/treesitter-query")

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
         ;; Upstream returns nil (with or without `opts.error = false`) when no parser can be
         ;; created, e.g. for a language that does not load.
         (parsed (with-handler (lambda (_e) #f) (ts-get-string-parser src lang))))
    (and parsed (hash-insert parsed "bufnr" bufnr))))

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
         (src (buf->source bufnr))
         (anonymous (and (hash-contains? opts "include_anonymous")
                         (hash-ref opts "include_anonymous")
                         #t)))
    (ts-node-at-pos src lang row col anonymous)))

(define (treesitter/get-node-range node)
  (ts-get-node-range node))

(define (treesitter/get-range node . rest)
  (let ((source (if (pair? rest) (car rest) void)))
    (apply ts-get-range
           (cons node (if (pair? rest)
                          (cons (if (number? source) (buf->source source) source) (cdr rest))
                          rest)))))

;; Like upstream: `metadata.text` wins; a buffer source reads the metadata-adjusted range,
;; a string source the node's own bytes.
(define (treesitter/get-node-text node source . opts)
  (let* ((o (if (and (pair? opts) (hash? (car opts))) (car opts) (hash)))
         (meta (if (and (hash-contains? o "metadata") (hash? (hash-ref o "metadata")))
                   (hash-ref o "metadata")
                   (hash))))
    (cond
      [(hash-contains? meta "text") (hash-ref meta "text")]
      [(number? source)
       (let ((r (treesitter/get-range node source meta)))
         (ts-get-node-text (vector (vector-ref r 0) (vector-ref r 1) (vector-ref r 3) (vector-ref r 4))
                           (buf->source source)))]
      [else (ts-get-node-text node source)])))

(define (treesitter/is-ancestor dest source)
  (ts-is-ancestor dest source))

(define (treesitter/is-in-node-range node line col)
  (ts-is-in-node-range node line col))

(define (treesitter/node-contains node range)
  (ts-node-contains node range))

;; Upstream reads the buffer's active highlighter: no highlighter, no captures.
(define (treesitter/get-captures-at-pos bufnr row col)
  (let* ((buf (if (equal? bufnr 0) (nvim_get_current_buf) bufnr))
         (hl (ts-highlighter-state buf)))
    (if (hash-ref hl "active")
        (ts-captures-at-source-pos (buf->source buf) (hash-ref hl "lang") row col)
        (vector))))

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
  (apply treesitter/dev-inspect-tree args))

;; `vim.treesitter.select(target, count)`: target is parent, child, next, prev, extend_next or
;; extend_prev; selects the node in Visual mode.
(define (treesitter/select . args)
  (ts-select (car args) (if (pair? (cdr args)) (cadr args) 1))
  void)
