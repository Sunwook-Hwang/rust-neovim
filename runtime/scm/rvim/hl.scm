;; rvim/hl — Highlight facade over rvim/api (zero Lua bridge).

(require-builtin rvim/api)

(provide
  hl/set
  hl/get
  hl/on-yank
  hl/hl-op
  hl-on-yank)

(define *yank-ns* #f)

(define (get-yank-ns)
  (unless *yank-ns*
    (set! *yank-ns* (nvim_create_namespace "rvim.hl.on_yank")))
  *yank-ns*)

(define (pos->zero-based pos)
  (let ((lst (if (vector? pos) (vector->list pos) pos)))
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

(define (hl/on-yank . rest)
  (let* ((opts (if (null? rest) (hash) (car rest)))
         (higroup (if (and (hash? opts) (hash-contains? opts "higroup"))
                      (hash-get opts "higroup")
                      "IncSearch"))
         (priority (if (and (hash? opts) (hash-contains? opts "priority"))
                       (hash-get opts "priority")
                       200))
         (on-macro? (and (hash? opts) (hash-contains? opts "on_macro")
                         (hash-get opts "on_macro")))
         (executing (nvim_call_function "reg_executing" (vector))))
    (if (and (not on-macro?) (string? executing) (> (string-length executing) 0))
        (void)
        (let* ((buf (nvim_get_current_buf))
               (ns (get-yank-ns))
               (start-pos (pos->zero-based (nvim_call_function "getpos" (vector "'["))))
               (end-pos (pos->zero-based (nvim_call_function "getpos" (vector "']"))))
               (s-row (car start-pos))
               (s-col (cadr start-pos))
               (e-row (car end-pos))
               (e-col (+ (cadr end-pos) 1)))
          (nvim_buf_clear_namespace buf ns 0 -1)
          (hl/hl-op buf ns higroup s-row s-col e-row e-col (hash "priority" priority))
          (nvim_create_autocmd
            (vector "CursorMoved" "InsertEnter" "TextChanged" "BufLeave")
            (hash
              "buffer" buf
              "once" #t
              "callback" (lambda (_ev)
                           (nvim_buf_clear_namespace buf ns 0 -1))))
          (void)))))

(define hl-on-yank hl/on-yank)
