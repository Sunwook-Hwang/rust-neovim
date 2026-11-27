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
(require "rvim/snippet")
(require-builtin rvim/steel)
(require-builtin rvim/stdlib-native)
(require-builtin rvim/treesitter-nodes)

(provide
  defaults/inspect
  defaults/inspect-tree
  defaults/edit-query
  defaults/open
  defaults/visual-search
  defaults/gx
  defaults/comment-operator
  defaults/comment-operator-line
  defaults/comment-textobject
  defaults/snippet-tab
  defaults/snippet-jump
  defaults/ts-select
  defaults/ts-select-or-lsp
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

(define (defaults/->list x)
  (if (vector? x) (vector->list x) x))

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

(steel-export! 'rvim_defaults_inspect defaults/inspect)
(steel-export! 'rvim_defaults_inspect_tree defaults/inspect-tree)
(steel-export! 'rvim_defaults_edit_query defaults/edit-query)
(steel-export! 'rvim_defaults_open defaults/open)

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

;; ---- commenting (`vim._comment`) -------------------------------------------

;; 'commentstring' of the current buffer, or #f after the empty-option warning.
(define (defaults/commentstring)
  (let ((cs (nvim_get_option_value "commentstring" (hash "buf" 0))))
    (if (equal? cs "")
        (begin
          (nvim_echo (list (list "Option 'commentstring' is empty." "WarningMsg")) #t (hash))
          #f)
        cs)))

;; `{ left, right }` around the first `%s`; empty parts for an empty 'commentstring'.
;; `stridx` returns a byte offset while Steel `substring`/`string-length` index characters,
;; so convert via `charidx` before slicing multibyte commentstrings like `«%s»`.
(define (defaults/comment-parts cs)
  (cond
    ((not cs) (list "" ""))
    ((< (fn/call "stridx" cs "%s") 0)
     (error (string-append (fn/call "string" cs) " is not a valid 'commentstring'.")))
    (else
      (let ((i (fn/call "charidx" cs (fn/call "stridx" cs "%s"))))
        (list (substring cs 0 i) (substring cs (+ i 2) (string-length cs)))))))

(define (defaults/line-commented? line parts)
  (let ((t (shared/trim line))
        (l (shared/trim (car parts)))
        (r (shared/trim (cadr parts))))
    (and (shared/startswith t l)
         (shared/endswith (substring t (string-length l) (string-length t)) r))))

(define *comment-apply-args* #f)

(define (defaults/comment-apply)
  (let ((args *comment-apply-args*))
    (set! *comment-apply-args* #f)
    (when args
      (fn/call "nvim_buf_set_lines" 0 (car args) (cadr args) #f (caddr args)))
    0))

(steel-export! 'rvim_comment_apply defaults/comment-apply)

;; `toggle_lines(line_start, line_end)`, replacing the lines under 'lockmarks' without
;; going through `json_encode` (which rejects non-UTF-8 buffer bytes with E474).
;; Read and write through `fn/call` so raw non-UTF-8 bytes round-trip via Steel's PUA encoding.
(define (defaults/comment-toggle-range from to)
  (let* ((lines (defaults/->list (fn/call "getline" from to)))
         (cs (defaults/commentstring))
         (_ (defaults/comment-parts cs))
         (new (if cs
                  (defaults/->list (comment-toggle-lines cs lines))
                  ;; Empty parts treat every line as commented: only blank lines change.
                  (map (lambda (l) (if (equal? (shared/trim l) "") "" l)) lines))))
    (set! *comment-apply-args* (list (- from 1) to new))
    (nvim_command "lockmarks call v:steel.rvim_comment_apply()")))

;; 'operatorfunc' (`operator(mode)`).
(define (defaults/comment-opfunc mode)
  (let ((lf (fn/call "line" "'["))
        (cf (fn/call "col" "'["))
        (lt (fn/call "line" "']"))
        (ct (fn/call "col" "']")))
    (if (or (> lf lt) (and (= lf lt) (> cf ct)))
        ""
        (begin (defaults/comment-toggle-range lf lt) ""))))

(steel-export! 'rvim_comment_operator defaults/comment-opfunc)

;; `gc` expression: set 'operatorfunc' and start the operator.
(define (defaults/comment-operator)
  (nvim_set_option_value "operatorfunc" "v:steel.rvim_comment_operator" (hash))
  "g@")

;; `gcc` expression.
(define (defaults/comment-operator-line)
  (string-append (defaults/comment-operator) "_"))

;; `gc` textobject: select the commented lines around the cursor linewise.
(define (defaults/comment-textobject)
  (let* ((cur (fn/call "line" "."))
         (parts (defaults/comment-parts (defaults/commentstring)))
         (commented? (lambda (lnum) (defaults/line-commented? (fn/call "getline" lnum) parts)))
         (n-lines (nvim_buf_line_count 0)))
    (when (commented? cur)
      (let ((from (let loop ((l cur)) (if (and (>= l 2) (commented? (- l 1))) (loop (- l 1)) l)))
            (to (let loop ((l cur)) (if (and (<= l (- n-lines 1)) (commented? (+ l 1))) (loop (+ l 1)) l))))
        (nvim_command (string-append "normal! " (number->string from) "GV" (number->string to) "G"))))))

;; ---- snippets ---------------------------------------------------------------

;; `<Tab>`/`<S-Tab>` expression: jump when a snippet tabstop exists in `dir`, else the key.
;; `<Tab>` / `<S-Tab>` in Insert and Select mode, run from a `<Cmd>`: jump when the snippet
;; has a tabstop that way, else insert the key itself ahead of the remaining typeahead.
(define (defaults/snippet-tab dir)
  (if (snippet/active? (hash "direction" dir))
      (snippet/jump dir)
      (nvim_command (if (> dir 0)
                        "call feedkeys(\"\\<Tab>\", 'ni')"
                        "call feedkeys(\"\\<S-Tab>\", 'ni')"))))

(define (defaults/snippet-jump dir)
  (snippet/jump dir))

;; ---- incremental selection (`vim.treesitter._select`) -------------------------

(define (defaults/ts-select op)
  (ts-select op (or (v/get "count1") 1)))

;; `an`/`in`: tree-sitter when the buffer has a parser, else `vim.lsp.buf.selection_range`.
(define (defaults/ts-select-or-lsp op dir)
  (when (not (ts-select op (or (v/get "count1") 1)))
    (let ((clients (lsp-get-clients (hash "bufnr" 0 "method" "textDocument/selectionRange"))))
      (when (or (null? clients) (and (vector? clients) (= (vector-length clients) 0)))
        (nvim_echo
          (list (list "vim.lsp: method \"textDocument/selectionRange\" is not supported by any server activated for this buffer"
                      "WarningMsg"))
          #t (hash))))))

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

;; `vim.diagnostic.jump`: `diagnostic/jump` only finds the target, from `pos`. Start at the
;; cursor, then set the jumplist mark and move there like `goto_diagnostic`.
(define (defaults/diag-pos)
  (let ((cur (defaults/->list (nvim_win_get_cursor 0))))
    (list (- (car cur) 1) (cadr cur))))

(define (defaults/diag-goto d)
  (when (hash? d)
    (nvim_command "normal! m'")
    (nvim_win_set_cursor 0 (list (+ (hash-ref d "lnum") 1) (hash-ref d "col")))))

(define (defaults/diag-jump count)
  (defaults/diag-goto
    (diagnostic/jump (hash "bufnr" 0
                           "count" (* count (or (v/get "count1") 1))
                           "pos" (defaults/diag-pos)))))

;; `]D` / `[D`: count = +-maxint with wrap = false steps until no diagnostic is left and keeps
;; the last one found.
(define (defaults/diag-jump-edge dir)
  (let loop ((pos (defaults/diag-pos)) (last #f))
    (let ((d (diagnostic/jump (hash "bufnr" 0 "count" dir "pos" pos "wrap" #f))))
      (if (hash? d)
          (loop (list (hash-ref d "lnum") (hash-ref d "col")) d)
          (defaults/diag-goto last)))))

(define (defaults/diag-jump-first)
  (defaults/diag-jump-edge -1))

(define (defaults/diag-jump-last)
  (defaults/diag-jump-edge 1))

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
