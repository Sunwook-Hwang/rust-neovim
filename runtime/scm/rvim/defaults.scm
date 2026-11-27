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
  defaults/popupmenu-enable)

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
                        (string-append "<Esc>" (number->string (or (v/get "count1") 1)) "n")
                        #t #f #t)))
            (nvim_feedkeys keys "n" #f))))))

(define (defaults/gx)
  (let ((cfile (fn/call "expand" "<cfile>")))
    (when (and (string? cfile) (> (string-length cfile) 0))
      (ui/open cfile))))

(define (defaults/comment-toggle)
  (void))

(define (defaults/comment-line)
  (void))

(define (defaults/lsp-rename)
  (lsp-buf-rename))

(define (defaults/lsp-code-action)
  (lsp-buf-code-action))

(define (defaults/lsp-codelens-run)
  (void))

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
  (void))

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
