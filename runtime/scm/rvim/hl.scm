;; rvim/hl — Highlight facade over rvim/api (zero Lua bridge).
;; Mirrors `upstream/neovim/runtime/lua/vim/hl.lua`:
;;   hl/priorities, hl/range, hl/on-yank
;; plus low-level helpers hl/set, hl/get, hl/hl-op.

(require-builtin rvim/api)
(require-builtin rvim/string)
(require "rvim/schedule")

(provide
  hl/set
  hl/get
  hl/priorities
  hl/range
  hl/on-yank
  hl/hl-op
  hl-on-yank
  highlight)

(define highlight
  (hash "on_yank" (lambda args (apply hl/on-yank args))))

(define hl/priorities
  (hash
    "syntax" 50
    "treesitter" 100
    "semantic_tokens" 125
    "diagnostics" 150
    "user" 200))

(define *yank-ns* #f)
(define *yank-gen* 0)

(define (get-yank-ns)
  (unless *yank-ns*
    (set! *yank-ns* (nvim_create_namespace "rvim.hl.on_yank")))
  *yank-ns*)

(define (to-list v)
  (cond
    ((list? v) v)
    ((vector? v) (vector->list v))
    (else '())))

(define (pos->zero-based pos)
  (let ((lst (to-list pos)))
    (let ((row (max 0 (- (cadr lst) 1)))
          (col (max 0 (- (caddr lst) 1))))
      (list row col))))

(define (hl/set ns-id name val)
  (nvim_set_hl ns-id name val))

(define (hl/get ns-id opts)
  (nvim_get_hl ns-id opts))

(define (hl/hl-op buf ns-id hl-group start-row start-col end-row end-col . rest)
  (let* ((opts (if (null? rest) (hash) (car rest)))
         (priority (if (and (hash? opts) (hash-contains? opts "priority"))
                       (hash-get opts "priority")
                       200))
         (ext-opts (hash
                     "hl_group" hl-group
                     "end_row" end-row
                     "end_col" end-col
                     "priority" priority
                     "strict" #f)))
    (nvim_buf_set_extmark buf ns-id start-row start-col ext-opts)))

(define (resolve-endpoint buf ep v-maxcol)
  (if (string? ep)
      (to-list (nvim_call_function "getpos" (vector ep)))
      (let* ((lst (to-list ep))
             (r (+ (car lst) 1))
             (c-raw (cadr lst))
             (c (if (or (= c-raw -1) (= c-raw v-maxcol))
                    v-maxcol
                    (+ c-raw 1))))
        (list buf r c 0))))

(define (clamp-pos buf p line-count v-maxcol)
  (let* ((b (list-ref p 0))
         (r (min (list-ref p 1) line-count))
         (c0 (list-ref p 2))
         (off (list-ref p 3)))
    (if (or (<= r 0) (<= c0 0))
        (list b r c0 off)
        (let* ((line (let ((ls (to-list (nvim_buf_get_lines buf (- r 1) r #f))))
                       (if (null? ls) "" (car ls))))
               (max-col (+ (string/byte-len line) 1))
               (c (if (= c0 v-maxcol) v-maxcol (min c0 max-col))))
          (list b r c off)))))

(define (hl/range buf ns higroup start finish . rest)
  (let* ((eff-buf (if (= buf 0) (nvim_get_current_buf) buf))
         (opts (if (and (not (null? rest)) (hash? (car rest))) (car rest) (hash)))
         (regtype (if (and (hash-contains? opts "regtype") (string? (hash-get opts "regtype")))
                      (hash-get opts "regtype")
                      "v"))
         (inclusive? (and (hash-contains? opts "inclusive") (hash-get opts "inclusive")))
         (priority (if (and (hash-contains? opts "priority") (integer? (hash-get opts "priority")))
                       (hash-get opts "priority")
                       (hash-get hl/priorities "user")))
         (timeout (if (and (hash-contains? opts "timeout") (integer? (hash-get opts "timeout")))
                      (hash-get opts "timeout")
                      -1))
         (v-maxcol (nvim_get_vvar "maxcol"))
         (line-count (nvim_buf_line_count eff-buf))
         (pos1 (clamp-pos eff-buf (resolve-endpoint eff-buf start v-maxcol) line-count v-maxcol))
         (pos2 (clamp-pos eff-buf (resolve-endpoint eff-buf finish v-maxcol) line-count v-maxcol)))
    (if (or (<= (list-ref pos1 1) 0) (<= (list-ref pos1 2) 0)
            (<= (list-ref pos2 1) 0) (<= (list-ref pos2 2) 0))
        void
        (let* ((raw-region
                 (to-list
                   (nvim_call_function
                     "getregionpos"
                     (vector
                       (apply vector pos1)
                       (apply vector pos2)
                       (hash "type" regtype "exclusive" (not inclusive?) "eol" #t)))))
               (regions
                 (if (or (equal? regtype "v") (equal? regtype "V"))
                     (let* ((first-seg (to-list (car raw-region)))
                            (last-seg (to-list (car (reverse raw-region))))
                            (r1 (to-list (car first-seg)))
                            (r2 (to-list (cadr last-seg)))
                            (e-row (list-ref r2 1))
                            (e-col (list-ref r2 2))
                            (bump-eol?
                              (or (equal? regtype "V")
                                  (and (= e-row (list-ref pos1 1)) (= (list-ref pos1 2) v-maxcol))
                                  (and (= e-row (list-ref pos2 1)) (= (list-ref pos2 2) v-maxcol)))))
                       (list (list r1 (if bump-eol?
                                          (list (list-ref r2 0) (+ e-row 1) 0 (list-ref r2 3))
                                          r2))))
                     (map (lambda (seg)
                            (let ((s (to-list seg)))
                              (list (to-list (car s)) (to-list (cadr s)))))
                          raw-region)))
               (extmarks
                 (map
                   (lambda (seg)
                     (let* ((s (car seg))
                            (e (cadr seg))
                            (s-row (- (list-ref s 1) 1))
                            (s-col (- (list-ref s 2) 1))
                            (e-row (- (list-ref e 1) 1))
                            (e-col (list-ref e 2)))
                       (nvim_buf_set_extmark
                         eff-buf ns s-row s-col
                         (hash "hl_group" higroup
                               "end_row" e-row
                               "end_col" e-col
                               "priority" priority
                               "strict" #f))))
                   regions))
               (clear-fn
                 (lambda ()
                   (when (nvim_buf_is_valid eff-buf)
                     (for-each
                       (lambda (mark) (nvim_buf_del_extmark eff-buf ns mark))
                       extmarks))
                   void)))
          (if (not (= timeout -1))
              (list (defer-fn clear-fn timeout) clear-fn)
              void)))))

(define (hl/on-yank . rest)
  (let* ((opts (if (and (pair? rest) (hash? (car rest))) (car rest) (hash)))
         (higroup (if (and (hash-contains? opts "higroup") (string? (hash-get opts "higroup")))
                      (hash-get opts "higroup")
                      "IncSearch"))
         (priority (if (and (hash-contains? opts "priority") (integer? (hash-get opts "priority")))
                       (hash-get opts "priority")
                       200))
         (timeout (if (and (hash-contains? opts "timeout") (integer? (hash-get opts "timeout")))
                      (hash-get opts "timeout")
                      150))
         (on-macro? (and (hash-contains? opts "on_macro")
                         (hash-get opts "on_macro")))
         (executing (nvim_call_function "reg_executing" (vector))))
    (if (or (and (not on-macro?) (string? executing) (> (string-length executing) 0))
            (and (hash-contains? opts "on_visual")
                 (eq? (hash-get opts "on_visual") #f)
                 (let ((event (nvim_get_vvar "event")))
                   (and (hash? event) (hash-try-get event "visual")))))
        void
        (let* ((buf (nvim_get_current_buf))
               (ns (get-yank-ns))
               (start-pos (pos->zero-based (nvim_call_function "getpos" (vector "'["))))
               (end-pos (pos->zero-based (nvim_call_function "getpos" (vector "']"))))
               (s-row (car start-pos))
               (s-col (cadr start-pos))
               (e-row (car end-pos))
               (e-col (+ (cadr end-pos) 1))
               (gen (+ *yank-gen* 1)))
          (set! *yank-gen* gen)
          (nvim_buf_clear_namespace buf ns 0 -1)
          (hl/hl-op buf ns higroup s-row s-col e-row e-col (hash "priority" priority))
          (when (>= timeout 0)
            (defer-fn
              (lambda ()
                (when (and (= *yank-gen* gen) (nvim_buf_is_valid buf))
                  (nvim_buf_clear_namespace buf ns 0 -1)))
              timeout))
          void))))

(define hl-on-yank hl/on-yank)
