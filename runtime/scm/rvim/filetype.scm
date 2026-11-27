;; Filetype registration & matching facade (`rvim/filetype`), backed by Rust `runtime_rs::filetype`.

(require-builtin rvim/filetype-native as ft-native/)
(require-builtin rvim/api)

(provide filetype-add!
         filetype-match
         filetype-known)

(define filetype-known ft-native/filetype-known)

(define *filetype-autocmd-installed* (box #f))

(define (ensure-filetype-autocmd!)
  (unless (unbox *filetype-autocmd-installed*)
    (set-box! *filetype-autocmd-installed* #t)
    (let ([group (nvim_create_augroup "filetypedetect" (hash "clear" #f))])
      (nvim_create_autocmd
        (vector "BufRead" "BufNewFile")
        (hash "group" group
              "pattern" "*"
              "callback" (lambda (ev)
                           (let* ([buf (or (hash-try-get ev "buf") 0)]
                                  [name (nvim_buf_get_name buf)]
                                  [ft (and (string? name)
                                           (> (string-length name) 0)
                                           (ft-native/filetype-match-user (hash "filename" name)))])
                             (when (and (string? ft) (> (string-length ft) 0))
                               (nvim_set_option_value "filetype" ft (hash "buf" buf))))))))))

(define (filetype-add! spec)
  (let ([ok (ft-native/filetype-add! spec)])
    (ensure-filetype-autocmd!)
    ok))

(define (filetype-match opts)
  (if (hash? opts)
      (let ([buf (or (hash-try-get opts "buf") (hash-try-get opts 'buf))])
        (if (and buf (integer? buf))
            (let* ([has-name (or (hash-try-get opts "filename") (hash-try-get opts 'filename))]
                   [has-contents (or (hash-try-get opts "contents") (hash-try-get opts 'contents))]
                   [with-name (if has-name
                                  opts
                                  (hash-insert opts "filename" (nvim_buf_get_name buf)))]
                   [with-contents (if has-contents
                                      with-name
                                      (hash-insert with-name "contents" (nvim_buf_get_lines buf 0 -1 #f)))])
              (ft-native/filetype-match with-contents))
            (ft-native/filetype-match opts)))
      (ft-native/filetype-match opts)))
