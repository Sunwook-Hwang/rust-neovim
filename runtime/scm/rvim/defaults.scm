;; rvim/defaults — Lazy Steel handlers for Neovim v0.12.5 default commands,
;; keymaps, and popup menus (replaces `vim._core.defaults` in Steel mode).

(require-builtin rvim/api)
(require "rvim/fn")
(require "rvim/opt")
(require "rvim/cmd")
(require "rvim/ui")
(require "rvim/pos")
(require "rvim/inspector")
(require "rvim/diagnostic")
(require "rvim/lsp")
(require "rvim/shared")

(provide
  defaults/inspect
  defaults/inspect-tree
  defaults/edit-query
  defaults/open
  defaults/visual-search
  defaults/gx
  defaults/comment-toggle
  defaults/comment-line
  defaults/lsp-rename
  defaults/lsp-code-action
  defaults/lsp-codelens-run
  defaults/lsp-references
  defaults/lsp-implementation
  defaults/lsp-type-definition
  defaults/lsp-document-symbol
  defaults/lsp-signature-help
  defaults/lsp-definition
  defaults/diag-jump
  defaults/diag-jump-first
  defaults/diag-jump-last
  defaults/diag-open-float
  defaults/diag-setqflist
  defaults/popupmenu-enable
  defaults/terminal-jump-prompt)

(define (defaults/inspect bang)
  (if (equal? bang "!")
      (nvim_echo (list (list (to-string (inspect-pos)))) #t (hash))
      (show-pos)))

(define (defaults/inspect-tree . rest)
  (let ((lang (if (or (null? rest) (equal? (car rest) "")) #f (car rest))))
    (nvim_echo
      (list (list (if lang
                      (string-append "InspectTree(" lang ") requires treesitter")
                      "InspectTree")))
      #f
      (hash))))

(define (defaults/edit-query . rest)
  (let ((lang (if (or (null? rest) (equal? (car rest) "")) #f (car rest))))
    (nvim_echo
      (list (list (if lang (string-append "EditQuery(" lang ")") "EditQuery")))
      #f
      (hash))))

(define (defaults/open target)
  (ui/open target))

;; Searching backwards from a cursor that is not at the start of the selection would first
;; find the selection itself, so upstream adds one to the count.
(define (defaults/visual-search-count forward pos vpos mode)
  (let* ((count (or (v/get "count1") 1))
         (p (defaults/->list pos))
         (v (defaults/->list vpos))
         (line (list-ref p 1)) (col (list-ref p 2))
         (vline (list-ref v 1)) (vcol (list-ref v 2)))
    (if (and (= forward 0)
             (or (> line vline)
                 (and (equal? mode "v") (= line vline) (> col vcol))
                 (and (equal? mode "V") (not (= col 1)))
                 (and (equal? mode (string (integer->char 22))) (> col vcol))))
        (+ count 1)
        count)))

(define (defaults/visual-search forward)
  (let* ((pos (fn/call "getpos" "."))
         (vpos (fn/call "getpos" "v"))
         (mode (fn/call "mode"))
         (chunks (fn/call "getregion" pos vpos (hash "type" mode)))
         (chunk-list (if (vector? chunks) (vector->list chunks) chunks))
         (escaped (map (lambda (v) (fn/call "escape" v "\\")) chunk-list))
         (pat (let loop ((xs escaped) (acc ""))
                (if (null? xs)
                    acc
                    (loop (cdr xs)
                          (if (equal? acc "") (car xs) (string-append acc "\\n" (car xs))))))))
    (if (equal? (string-length pat) 0)
        (nvim_echo (list (list "E348: No string under cursor")) #t (hash "err" #t))
        (let ((search (string-append "\\V" pat)))
          (fn/call "setreg" "/" search)
          (fn/call "histadd" "/" search)
          (v/set "searchforward" forward)
          (let ((keys (nvim_replace_termcodes
                        (string-append "<Esc>"
                                       (number->string (defaults/visual-search-count forward pos vpos mode))
                                       "n")
                        #t #f #t)))
            (nvim_feedkeys keys "n" #f))))))

(define (defaults/gx)
  (let ((cfile (fn/call "expand" "<cfile>")))
    (when (and (string? cfile) (> (string-length cfile) 0))
      (ui/open cfile))))

(define (defaults/comment-toggle)
  #t)

(define (defaults/comment-line)
  #t)

(define (defaults/lsp-rename)
  (lsp-buf-rename))

(define (defaults/lsp-code-action)
  (lsp-buf-code-action))

(define (defaults/lsp-codelens-run)
  #t)

(define (defaults/lsp-references)
  (lsp-buf-references))

(define (defaults/lsp-implementation)
  (lsp-buf-implementation))

(define (defaults/lsp-type-definition)
  (lsp-buf-type-definition))

(define (defaults/lsp-document-symbol)
  (lsp-buf-document-symbol))

;; No Steel signatureHelp client yet. Without clients Lua is silent too (the
;; `buf_request_all` handler never runs).
(define (defaults/lsp-signature-help)
  #t)

(define (defaults/lsp-definition)
  (lsp-buf-definition))

(define (defaults/diag-jump count)
  (diagnostic/jump (hash "count" (* count (or (v/get "count1") 1)))))

(define (defaults/diag-jump-first)
  (diagnostic/jump (hash "count" -2147483647)))

(define (defaults/diag-jump-last)
  (diagnostic/jump (hash "count" 2147483647)))

(define (defaults/diag-open-float)
  (diagnostic/open-float))

(define (defaults/diag-setqflist)
  (diagnostic/setqflist))

(define (defaults/popupmenu-enable)
  (cmd/exec "amenu disable PopUp.Go\\ to\\ definition")
  (cmd/exec "amenu disable PopUp.Open\\ in\\ web\\ browser")
  (cmd/exec "amenu disable PopUp.Show\\ Diagnostics")
  (cmd/exec "amenu disable PopUp.Show\\ All\\ Diagnostics")
  (cmd/exec "amenu disable PopUp.Configure\\ Diagnostics")
  (let ((cfile (fn/call "expand" "<cfile>")))
    (cond
      ((and (string? cfile) (shared/startswith cfile "http"))
       (cmd/exec "amenu enable PopUp.Open\\ in\\ web\\ browser"))
      ((let ((clients (lsp-get-clients (hash "bufnr" 0))))
         (and (list? clients) (not (null? clients))))
       (cmd/exec "anoremenu enable PopUp.Go\\ to\\ definition"))))
  (let* ((curpos (fn/call "getcurpos"))
         (lnum (- (if (vector? curpos) (vector-ref curpos 1) (cadr curpos)) 1))
         (line-diags (diagnostic/get 0 (hash "lnum" lnum)))
         (has-line (or (and (list? line-diags) (not (null? line-diags)))
                       (and (vector? line-diags) (> (vector-length line-diags) 0)))))
    (when has-line
      (cmd/exec "anoremenu enable PopUp.Show\\ Diagnostics"))
    (let ((counts (diagnostic/count 0)))
      (when (or has-line
                (and (hash? counts) (> (hash-length counts) 0))
                (and (list? counts) (not (null? counts))))
        (cmd/exec "anoremenu enable PopUp.Show\\ All\\ Diagnostics")
        (cmd/exec "anoremenu enable PopUp.Configure\\ Diagnostics")))))

(define (defaults/->list x)
  (if (vector? x) (vector->list x) x))

;; `jump_to_prompt` from `defaults.lua`: move to the [count]th OSC 133 prompt mark.
(define (defaults/terminal-jump-prompt dir)
  (let* ((count (* dir (or (v/get "count1") 1)))
         (ns (nvim_create_namespace "nvim.terminal.prompt"))
         (cur (defaults/->list (nvim_win_get_cursor 0)))
         (row (car cur))
         (col (cadr cur))
         (start (cond ((> count 0) row) ((< count 0) (- row 2)) (else -1)))
         (end (if (> count 0) -1 0)))
    (when (>= start 0)
      (let ((marks (defaults/->list
                     (nvim_buf_get_extmarks 0 ns (list start col) end (hash "limit" (abs count))))))
        (when (not (null? marks))
          (let ((mark (defaults/->list (list-ref marks (- (min (length marks) (abs count)) 1)))))
            (nvim_win_set_cursor 0 (list (+ (list-ref mark 1) 1) (list-ref mark 2)))))))))
