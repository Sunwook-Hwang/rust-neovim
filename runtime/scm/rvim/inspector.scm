;; rvim/inspector — Steel port of `vim.inspect_pos()` / `vim.show_pos()`
;; (`upstream/neovim/runtime/lua/vim/_inspector.lua`), backing `:Inspect`.

(require-builtin rvim/api)
(require "rvim/treesitter-nodes")

(provide
  inspect-pos
  show-pos)

;; Steel mode's native highlighter keeps its highlights as real extmarks in this
;; namespace. Lua's highlighter draws ephemeral ones that `nvim_buf_get_extmarks`
;; never returns, so they stay out of the Extmarks section here too.
(define inspector/ts-highlighter-ns "reovim.treesitter.highlighter")
(define inspector/semantic-tokens-ns "nvim.lsp.semantic_tokens")
;; `vim.hl.priorities.treesitter`
(define inspector/ts-priority 100)

(define (inspector/->list x)
  (if (vector? x) (vector->list x) x))

(define (inspector/fn name . args)
  (nvim_call_function name (list->vector args)))

(define (inspector/prefix? s prefix)
  (and (>= (string-length s) (string-length prefix))
       (equal? (substring s 0 (string-length prefix)) prefix)))

;; The name `hl` resolves to after following links.
(define (inspector/hl-link hl)
  (inspector/fn "synIDattr" (inspector/fn "synIDtrans" (nvim_get_hl_id_by_name hl)) "name"))

(define (inspector/cursor buf)
  (let ((win (if (= buf 0) (nvim_get_current_win) (inspector/fn "bufwinid" buf))))
    (when (= win -1)
      (error "row/col is required for buffers not visible in a window"))
    (let ((cursor (inspector/->list (nvim_win_get_cursor win))))
      (list (- (car cursor) 1) (cadr cursor)))))

(define (inspector/treesitter buf row col)
  (map (lambda (capture)
         (let ((hl (string-append "@" (hash-get capture "capture") "." (hash-get capture "lang")))
               (metadata (hash-get capture "metadata")))
           (hash "hl_group" hl
                 "hl_group_link" (inspector/hl-link hl)
                 "lang" (hash-get capture "lang")
                 "priority" (or (hash-try-get metadata "priority") inspector/ts-priority))))
       (inspector/->list (treesitter/get-captures-at-pos buf row col))))

(define (inspector/syntax row col)
  (map (lambda (id)
         (let ((hl (inspector/fn "synIDattr" id "name")))
           (hash "hl_group" hl "hl_group_link" (inspector/hl-link hl))))
       (inspector/->list (inspector/fn "synstack" (+ row 1) (+ col 1)))))

;; Every extmark overlapping (row, col), shaped like `to_map` in `_inspector.lua`.
(define (inspector/extmarks buf row col)
  (let* ((nsmap (nvim_get_namespaces))
         (ns-name (lambda (id)
                    (let loop ((names (hash-keys->list nsmap)))
                      (cond ((null? names) "")
                            ((equal? (hash-get nsmap (car names)) id) (car names))
                            (else (loop (cdr names)))))))
         (marks (inspector/->list
                  (nvim_buf_get_extmarks buf -1 (list row col) (list row col)
                                         (hash "details" #t "overlap" #t)))))
    (filter
      (lambda (mark)
        (or (< row (hash-get mark "end_row")) (< col (hash-get mark "end_col"))))
      (map (lambda (mark)
             (let* ((mark (inspector/->list mark))
                    (opts (list-ref mark 3))
                    (hl (hash-try-get opts "hl_group"))
                    (opts (if hl (hash-insert opts "hl_group_link" (inspector/hl-link hl)) opts)))
               (hash "row" (cadr mark)
                     "col" (caddr mark)
                     "end_row" (or (hash-try-get opts "end_row") (cadr mark))
                     "end_col" (or (hash-try-get opts "end_col") (caddr mark))
                     "opts" opts
                     "ns" (ns-name (hash-get opts "ns_id")))))
           marks))))

(define (inspect-pos . args)
  (let* ((buf (if (pair? args) (car args) 0))
         (pos (if (and (pair? args) (pair? (cdr args)) (pair? (cddr args)))
                  (list (cadr args) (caddr args))
                  (inspector/cursor buf)))
         (row (car pos))
         (col (cadr pos))
         (buf (if (= buf 0) (nvim_get_current_buf) buf))
         (opts (and (>= (length args) 4) (list-ref args 3)))
         (exclude-extmarks? (and (hash? opts)
                                 (hash-contains? opts "extmarks")
                                 (eq? (hash-get opts "extmarks") #f)))
         (marks (inspector/extmarks buf row col)))
    (hash "treesitter" (inspector/treesitter buf row col)
          "syntax" (inspector/syntax row col)
          "semantic_tokens"
          (filter (lambda (m) (inspector/prefix? (hash-get m "ns") inspector/semantic-tokens-ns))
                  marks)
          "extmarks"
          (if exclude-extmarks?
              '()
              (filter (lambda (m)
                        (and (not (inspector/prefix? (hash-get m "ns") inspector/semantic-tokens-ns))
                             (not (equal? (hash-get m "ns") inspector/ts-highlighter-ns))
                             (hash-try-get (hash-get m "opts") "hl_group")))
                      marks))
          "buffer" buf
          "row" row
          "col" col)))

;; `item()` from `vim.show_pos`: one `  - <hl> [links to <link>   ]<comment>` line.
(define (inspector/item data comment)
  (let ((hl (hash-get data "hl_group"))
        (link (hash-get data "hl_group_link")))
    (append
      (list (list "  - ") (list hl hl) (list " "))
      (if (equal? hl link) '() (list (list "links to " "MoreMsg") (list link link) (list "   ")))
      (if comment (list (list comment "Comment")) '())
      (list (list "\n")))))

(define (inspector/section title items render)
  (if (null? items)
      '()
      (append (list (list title "Title") (list "\n"))
              (apply append (map render items))
              (list (list "\n")))))

(define (inspector/semantic-before? a b)
  (let ((pa (hash-get (hash-get a "opts") "priority"))
        (pb (hash-get (hash-get b "opts") "priority")))
    (or (< pa pb)
        (and (= pa pb)
             (string<? (hash-get (hash-get a "opts") "hl_group")
                       (hash-get (hash-get b "opts") "hl_group"))))))

;; Insertion sort; a position has a handful of semantic tokens at most.
(define (inspector/sort items before?)
  (define (insert x sorted)
    (cond ((null? sorted) (list x))
          ((before? x (car sorted)) (cons x sorted))
          (else (cons (car sorted) (insert x (cdr sorted))))))
  (foldl insert '() items))

(define (show-pos . args)
  (let* ((items (apply inspect-pos args))
         (chunks
           (apply append
            (list
             (inspector/section "Treesitter" (hash-get items "treesitter")
               (lambda (c)
                 (inspector/item c (string-append "priority: " (number->string (hash-get c "priority"))
                                                  "   language: " (hash-get c "lang")))))
             (inspector/section "Semantic Tokens"
               (inspector/sort (hash-get items "semantic_tokens") inspector/semantic-before?)
               (lambda (m)
                 (inspector/item (hash-get m "opts")
                                 (string-append "priority: "
                                                (number->string (hash-get (hash-get m "opts") "priority"))))))
             (inspector/section "Syntax" (hash-get items "syntax")
               (lambda (s) (inspector/item s #f)))
             (inspector/section "Extmarks" (hash-get items "extmarks")
               (lambda (m) (inspector/item (hash-get m "opts") (hash-get m "ns"))))))))
    (nvim_echo
      (if (null? chunks)
          (list (list (string-append "No items found at position "
                                     (number->string (hash-get items "row")) ","
                                     (number->string (hash-get items "col"))
                                     " in buffer " (number->string (hash-get items "buffer")))))
          chunks)
      #f
      (hash "kind" "list_cmd"))))
