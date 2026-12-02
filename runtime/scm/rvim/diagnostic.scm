;; rvim/diagnostic — Native Rust diagnostic facade (zero Lua bridge).
;; Exposes all 26 `vim.diagnostic.*` entrypoints in both slash (`diagnostic/*`)
;; and dashed (`diagnostic-*`) naming.

(require-builtin rvim/diagnostic)
(require-builtin rvim/api)
(require "rvim/schedule")
(require "rvim/string")

(provide
  diagnostic/config
  diagnostic/count
  diagnostic/enable
  diagnostic/fromqflist
  diagnostic/get
  diagnostic/get-namespace
  diagnostic/get-namespaces
  diagnostic/get-next
  diagnostic/get-next-pos
  diagnostic/get-prev
  diagnostic/get-prev-pos
  diagnostic/goto-next
  diagnostic/goto-prev
  diagnostic/hide
  diagnostic/is-enabled?
  diagnostic/jump
  diagnostic/match
  diagnostic/open-float
  diagnostic/reset
  diagnostic/set
  diagnostic/setloclist
  diagnostic/setqflist
  diagnostic/severity
  diagnostic/show
  diagnostic/status
  diagnostic/toqflist
  diagnostic-config
  diagnostic-count
  diagnostic-enable
  diagnostic-fromqflist
  diagnostic-get
  diagnostic-get-namespace
  diagnostic-get-namespaces
  diagnostic-get-next
  diagnostic-get-next-pos
  diagnostic-get-prev
  diagnostic-get-prev-pos
  diagnostic-goto-next
  diagnostic-goto-prev
  diagnostic-hide
  diagnostic-is-enabled
  diagnostic-is-enabled?
  diagnostic-jump
  diagnostic-match
  diagnostic-open-float
  diagnostic-reset
  diagnostic-set
  diagnostic-setloclist
  diagnostic-setqflist
  diagnostic-severity
  diagnostic-show
  diagnostic-status
  diagnostic-toqflist)

(define (%opt h key default)
  (cond
    [(hash-contains? h key) (hash-ref h key)]
    [(hash-contains? h (string->symbol key)) (hash-ref h (string->symbol key))]
    [else default]))

(define (%first-hash rest)
  (if (and (pair? rest) (hash? (car rest))) (car rest) (hash)))

;; `vim.tbl_extend('keep', h, defaults)` for string keys.
(define (%keep h defaults)
  (foldl (lambda (k acc) (if (hash-contains? acc k) acc (hash-insert acc k (hash-ref defaults k))))
         h
         (hash-keys->list defaults)))

;; Opts for a native: `on_jump` stays in Steel (converting it would register a callback).
(define (%native-opts opts)
  (hash-remove (hash-remove opts "on_jump") 'on_jump))

;; The global `jump` config. Like upstream `config()`, a `float` in it becomes `on_jump`.
(define *jump-config* (hash))

(define (%float-on-jump float)
  (lambda (_d bufnr)
    (diagnostic/open-float
      (%keep (if (hash? float) float (hash)) (hash "bufnr" bufnr "scope" "cursor" "focus" #f)))))

;; The global `float` config: upstream `open_float` fills missing keys from it.
(define *float-config* (hash))

(define (diagnostic/config . rest)
  (let ((opts (if (pair? rest) (car rest) #f))
        (ns (if (and (pair? rest) (pair? (cdr rest))) (cadr rest) #f)))
    (when (and (hash? opts) (not ns) (or (hash-contains? opts "float") (hash-contains? opts 'float)))
      (let ((float (%opt opts "float" #f)))
        (set! *float-config* (if (hash? float) float (hash)))))
    (when (and (hash? opts) (not ns))
      (let ((jump (%opt opts "jump" #f)))
        (when (hash? jump)
          (let* ((float (%opt jump "float" #f))
                 (base (hash-remove (hash-remove jump "float") 'float)))
            (set! *jump-config*
                  (if float (hash-insert base "on_jump" (%float-on-jump float)) base))))))
    (let ((res (if (hash? opts)
                   (apply diagnostic-config-native (cons (hash-remove (hash-remove opts "jump") 'jump) (cdr rest)))
                   (apply diagnostic-config-native rest))))
      (if (and (not opts) (not ns) (hash? res))
          (hash-insert res "jump" *jump-config*)
          res))))

(define diagnostic-config diagnostic/config)

(define (diagnostic/count . rest)
  (apply diagnostic-count rest))

(define (diagnostic/enable . rest)
  (apply diagnostic-enable rest))

(define (diagnostic/fromqflist items)
  (diagnostic-fromqflist items))

(define (diagnostic/get . rest)
  (apply diagnostic-get rest))

(define (diagnostic/get-namespace ns)
  (diagnostic-get-namespace ns))

(define (diagnostic/get-namespaces)
  (diagnostic-get-namespaces))

(define (diagnostic/get-next . rest)
  (apply diagnostic-get-next rest))

(define (diagnostic/get-next-pos . rest)
  (apply diagnostic-get-next-pos rest))

(define (diagnostic/get-prev . rest)
  (apply diagnostic-get-prev rest))

(define (diagnostic/get-prev-pos . rest)
  (apply diagnostic-get-prev-pos rest))

;; Upstream `goto_diagnostic` after the move (done by the natives): `float` replaces
;; `on_jump`; either runs scheduled with the diagnostic and the window's buffer.
(define (%after-jump d opts)
  (when (hash? d)
    (let* ((float (%opt opts "float" #f))
           (on-jump (if float (%float-on-jump float) (%opt opts "on_jump" #f)))
           (bufnr (nvim_win_get_buf (%opt opts "winid" 0))))
      (when (procedure? on-jump)
        (schedule (lambda () (on-jump d bufnr)))))))

;; `vim.diagnostic.goto_next` / `goto_prev` (deprecated upstream): `float` defaults to #t and
;; nothing is returned.
(define (%goto native rest)
  (let* ((opts (%first-hash rest))
         (opts (if (or (hash-contains? opts "float") (hash-contains? opts 'float))
                   opts
                   (hash-insert opts "float" #t))))
    (%after-jump (native (%native-opts opts)) opts)
    void))

(define (diagnostic/goto-next . rest)
  (%goto diagnostic-goto-next-native rest))

(define (diagnostic/goto-prev . rest)
  (%goto diagnostic-goto-prev-native rest))

(define diagnostic-goto-next diagnostic/goto-next)
(define diagnostic-goto-prev diagnostic/goto-prev)

(define (diagnostic/hide . rest)
  (apply diagnostic-hide rest))

(define (diagnostic/is-enabled? . rest)
  (apply diagnostic-is-enabled? rest))

;; `vim.diagnostic.jump`: opts over the `jump` config, then the native finds the target,
;; sets the jumplist mark and moves the cursor; `float` / `on_jump` follow.
(define (diagnostic/jump . rest)
  (let* ((opts (%keep (%first-hash rest) *jump-config*))
         (d (diagnostic-jump-native (%native-opts opts))))
    (%after-jump d opts)
    d))

(define diagnostic-jump diagnostic/jump)

(define (diagnostic/open-float . rest)
  (let* ((raw-opts (%keep (if (and (pair? rest) (hash? (car rest))) (car rest) (hash)) *float-config*))
         (has-pos? (or (hash-contains? raw-opts "pos") (hash-contains? raw-opts "lnum")))
         (opts (if has-pos?
                   raw-opts
                   (let ((cur (nvim_win_get_cursor 0)))
                     (hash-insert raw-opts "pos" (list (max 0 (- (vector-ref cur 0) 1)) (vector-ref cur 1))))))
         (res (diagnostic-open-float-native opts)))
    (if (not (hash? res))
        #f
        (let* ((raw-buf (if (hash-contains? opts "bufnr") (hash-get opts "bufnr") 0))
               (eff-buf (if (= raw-buf 0) (nvim_get_current_buf) raw-buf))
               (lines-vec (hash-try-get res "lines"))
               (lines (if (vector? lines-vec) (vector->list lines-vec) '())))
          (if (or (null? lines) (not (nvim_buf_is_valid eff-buf)))
              res
              (let* ((header (hash-try-get res "header"))
                     (all-lines (if (and (string? header) (> (string-length header) 0))
                                    (cons header lines)
                                    lines))
                     ;; Upstream `_make_floating_popup_size`: display cells, not chars.
                     (width (max 1 (apply max (map nvim_strwidth all-lines))))
                     (height (max 1 (length all-lines)))
                     (fbuf (nvim_create_buf #f #t))
                     (border
                       (if (hash-contains? opts "border")
                           (hash-get opts "border")
                           (let ((wb (nvim_get_option_value "winborder" (hash))))
                             (if (and (string? wb) (> (string-length wb) 0)) wb "none"))))
                     (border-height (if (or (equal? border "none") (equal? border "")) 0 2))
                     (lines-above (max 0 (- (nvim_call_function "winline" (vector)) 1)))
                     (lines-below (max 0 (- (nvim_call_function "winheight" (vector 0)) lines-above)))
                     (anchor-bias
                       (if (and (hash-contains? opts "anchor_bias")
                                (string? (hash-get opts "anchor_bias")))
                           (hash-get opts "anchor_bias")
                           "auto"))
                     (anchor-below?
                       (cond
                         [(equal? anchor-bias "below")
                          (or (> lines-below lines-above) (<= height lines-below))]
                         [(equal? anchor-bias "above")
                          (not (or (> lines-above lines-below) (<= height lines-above)))]
                         [else (> lines-below lines-above)]))
                     (anchor-v (if anchor-below? "N" "S"))
                     (row (if anchor-below? 1 0))
                     (avail-h (max 1 (- (if anchor-below? lines-below lines-above) border-height)))
                     (eff-height (max 1 (min avail-h height)))
                     (wincol (nvim_call_function "wincol" (vector)))
                     (columns (nvim_get_option_value "columns" (hash)))
                     (anchor-h (if (<= (+ wincol width) columns) "W" "E"))
                     (col (if (equal? anchor-h "W") 0 1))
                     (win-opts (hash
                                 "relative" "cursor"
                                 "anchor" (string-append anchor-v anchor-h)
                                 "row" row
                                 "col" col
                                 "width" width
                                 "height" eff-height
                                 "style" "minimal"
                                 "border" border
                                 "focusable" #t)))
                (nvim_buf_set_lines fbuf 0 -1 #f (apply vector all-lines))
                (let* ((hl-ns (nvim_create_namespace "rvim.diagnostic.float"))
                       (has-header? (and (string? header) (> (string-length header) 0)))
                       (row-offset (if has-header? 1 0))
                       (hl-vec (hash-try-get res "highlights"))
                       (hl-list (if (vector? hl-vec) (vector->list hl-vec) '())))
                  (when has-header?
                    (nvim_buf_set_extmark fbuf hl-ns 0 0
                      (hash "end_row" 0 "end_col" (string/byte-len header)
                            "hl_group" (let ((hl (hash-try-get res "header_hl"))) (if (string? hl) hl "Bold")))))
                  (for-each
                    (lambda (span)
                      (when (and (vector? span) (>= (vector-length span) 4))
                        (let* ((row (+ row-offset (vector-ref span 0)))
                               (cs (vector-ref span 1))
                               (ce (vector-ref span 2))
                               (grp (vector-ref span 3))
                               (line-str (list-ref all-lines row))
                               (line-len (string/byte-len line-str)))
                          (when (> cs 0)
                            (nvim_buf_set_extmark fbuf hl-ns row 0
                              (hash "end_row" row "end_col" cs "hl_group" "NormalFloat")))
                          (when (> ce cs)
                            (nvim_buf_set_extmark fbuf hl-ns row cs
                              (hash "end_row" row "end_col" ce "hl_group" grp)))
                          (when (< ce line-len)
                            (nvim_buf_set_extmark fbuf hl-ns row ce
                              (hash "end_row" row "end_col" line-len "hl_group" "NormalFloat"))))))
                    hl-list))
                (let* ((open-cur (nvim_win_get_cursor 0))
                       (open-row (vector-ref open-cur 0))
                       (open-col (vector-ref open-cur 1))
                       (fwin (nvim_open_win fbuf #f win-opts))
                       (augroup-name (string-append "rvim.diagnostic.float." (number->string fwin)))
                       (augroup (nvim_create_augroup augroup-name (hash "clear" #t)))
                       (close-events
                         (if (hash-contains? opts "close_events")
                             (let ((ce (hash-get opts "close_events")))
                               (cond
                                 [(vector? ce) (vector->list ce)]
                                 [(list? ce) ce]
                                 [else '()]))
                             (list "CursorMoved" "CursorMovedI" "InsertCharPre")))
                       (close-float!
                         (lambda ()
                           (schedule
                             (lambda ()
                               (when (nvim_win_is_valid fwin)
                                 (nvim_del_augroup_by_id augroup)
                                 (nvim_win_close fwin #t)))))))
                  (nvim_buf_set_keymap fbuf "n" "q" "<cmd>bdelete<cr>"
                    (hash "silent" #t "noremap" #t "nowait" #t))
                  (nvim_create_autocmd
                    (vector "BufLeave")
                    (hash
                      "group" augroup
                      "buffer" eff-buf
                      "callback" (lambda (_ev)
                                   (schedule
                                     (lambda ()
                                       (let ((cur-buf (nvim_get_current_buf)))
                                         (when (and (not (= cur-buf eff-buf))
                                                    (not (= cur-buf fbuf))
                                                    (not (equal? (nvim_get_option_value "filetype" (hash "buf" 0)) "qf")))
                                           (close-float!))))))))
                  (unless (null? close-events)
                    (nvim_create_autocmd
                      (apply vector close-events)
                      (hash
                        "group" augroup
                        "buffer" eff-buf
                        "callback" (lambda (ev)
                                     (let ((ev-name (and (hash? ev) (hash-try-get ev "event"))))
                                       (if (or (equal? ev-name "CursorMoved")
                                               (equal? ev-name "CursorMovedI"))
                                           (let* ((cur (nvim_win_get_cursor 0))
                                                  (moved? (or (not (= (nvim_get_current_buf) eff-buf))
                                                              (not (= (vector-ref cur 0) open-row))
                                                              (not (= (vector-ref cur 1) open-col)))))
                                             (when moved?
                                               (close-float!)))
                                           (close-float!)))))))
                  (hash-insert (hash-insert res "bufnr" fbuf) "winid" fwin))))))))

(define (diagnostic/reset . rest)
  (apply diagnostic-reset rest))

(define (diagnostic/set . rest)
  (apply diagnostic-set rest))

;; `vim.diagnostic.setloclist`: items from the buffer of window `winnr` (default 0) into its
;; location list titled `title`, then `lwindow` unless `open` is #f.
(define (diagnostic/setloclist . rest)
  (let* ((opts (%first-hash rest))
         (winnr (%opt opts "winnr" 0))
         (title (%opt opts "title" "Diagnostics"))
         (items (diagnostic-setloclist-native
                  (hash-insert (%native-opts opts) "bufnr" (nvim_win_get_buf winnr)))))
    (nvim_call_function "setloclist" (vector winnr (vector) "u" (hash "title" title "items" items)))
    (when (%opt opts "open" #t)
      (nvim_command "lwindow"))
    void))

(define diagnostic-setloclist diagnostic/setloclist)

;; Upstream `get_qf_id_for_title`: the id of the first quickfix list titled `title`.
(define (%qf-id-for-title title)
  (let ((last (hash-ref (nvim_call_function "getqflist" (vector (hash "nr" "$"))) "nr")))
    (let loop ((i 1))
      (if (> i last)
          #f
          (let ((q (nvim_call_function "getqflist" (vector (hash "nr" i "id" 0 "title" 0)))))
            (if (equal? (hash-ref q "title") title) (hash-ref q "id") (loop (+ i 1))))))))

;; `vim.diagnostic.setqflist`: `diagnostic-setqflist-native` builds the items; this updates the
;; list titled `title` (or adds one), then selects it and opens it with `botright cwindow`
;; unless `open` is #f.
(define (diagnostic/setqflist . rest)
  (let* ((opts (%first-hash rest))
         (title (%opt opts "title" "Diagnostics"))
         (items (diagnostic-setqflist-native (%native-opts opts)))
         (id (%qf-id-for-title title)))
    (nvim_call_function "setqflist"
      (vector (vector)
              (if id "u" " ")
              (if id (hash "title" title "items" items "id" id) (hash "title" title "items" items))))
    (when (%opt opts "open" #t)
      (let ((nr (hash-ref (nvim_call_function "getqflist" (vector (hash "id" (or id 0) "nr" 0))) "nr")))
        (nvim_command (string-append "silent " (number->string nr) "chistory"))
        (nvim_command "botright cwindow")))
    void))

(define diagnostic-setqflist diagnostic/setqflist)

(define (diagnostic/severity)
  (diagnostic-severity))

(define (diagnostic/show . rest)
  (apply diagnostic-show rest))

(define (diagnostic/status . rest)
  (if (null? rest)
      (diagnostic-status 0)
      (diagnostic-status (car rest))))

(define (diagnostic/toqflist diagnostics)
  (diagnostic-toqflist diagnostics))

(define (diagnostic/match str . rest)
  (cond
    [(or (null? rest) (integer? (car rest)))
     (apply diagnostic-match-line (cons str rest))]
    [else
     (let* ((pat (car rest))
            (groups (if (pair? (cdr rest)) (cadr rest) '()))
            (sev-map (if (and (pair? (cdr rest)) (pair? (cddr rest)) (hash? (caddr rest)))
                         (caddr rest)
                         (diagnostic-severity)))
            (defaults (if (and (pair? (cdr rest))
                               (pair? (cddr rest))
                               (pair? (cdddr rest))
                               (hash? (cadddr rest)))
                          (cadddr rest)
                          (hash)))
            (caps (string/match str pat)))
       (if (not caps)
           #f
           (let ((cap-list (cond
                             [(list? caps) caps]
                             [(vector? caps) (vector->list caps)]
                             [else (list caps)])))
             ;; Upstream: captured fields, then `defaults` for the rest ('keep'), then
             ;; severity ERROR, col 0, end_lnum = lnum and end_col = col when still unset.
             (let loop ((gs groups) (cs cap-list) (acc (hash)))
               (if (or (null? gs) (null? cs))
                   (let* ((acc (%keep acc defaults))
                          (acc (%keep acc (hash "severity" (hash-ref (diagnostic-severity) "ERROR")
                                                "col" 0)))
                          (acc (if (and (hash-contains? acc "lnum") (not (hash-contains? acc "end_lnum")))
                                   (hash-insert acc "end_lnum" (hash-ref acc "lnum"))
                                   acc)))
                     (%keep acc (hash "end_col" (hash-ref acc "col"))))
                   (let ((g (car gs))
                         (c (car cs)))
                     (cond
                       [(member g '("lnum" "col" "end_lnum" "end_col"))
                        (let ((n (string->number c)))
                          (when (not (integer? n))
                            (error (string-append "Cannot convert " c " to integer")))
                          (loop (cdr gs) (cdr cs) (hash-insert acc g (- n 1))))]
                       [(equal? g "severity")
                        (let ((mapped (hash-try-get sev-map c)))
                          (loop (cdr gs) (cdr cs) (if mapped (hash-insert acc "severity" mapped) acc)))]
                       [(string? g) (loop (cdr gs) (cdr cs) (hash-insert acc g c))]
                       [else (loop (cdr gs) (cdr cs) acc)])))))))]))

(define diagnostic-match diagnostic/match)
(define diagnostic-open-float diagnostic/open-float)
