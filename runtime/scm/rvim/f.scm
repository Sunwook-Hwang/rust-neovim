;; rvim/f — Pure Steel implementation of `vim.F.*` helpers (zero Lua bridge).
;;
;; Note on nil semantics: Neovim `nil` maps to Steel `void` (`void?`), distinct
;; from `#f` (Lua `false`), matching `crates/core/src/steel/convert.rs`.

(provide
  F/if-nil
  F/ok-or-nil
  F/npcall
  F/nil-wrap
  F/pack-len
  F/unpack-len)

(define (F/if-nil . args)
  (let loop ((xs args))
    (cond
      ((null? xs) void)
      ((not (void? (car xs))) (car xs))
      (else (loop (cdr xs))))))

(define (F/ok-or-nil status . rest)
  (if (or (not status) (void? status))
      void
      (cond
        ((null? rest) void)
        ((null? (cdr rest)) (car rest))
        (else rest))))

(define (F/npcall func . args)
  (with-handler
    (lambda (_err) void)
    (apply func args)))

(define (F/nil-wrap func)
  (define (wrapped . args)
    (apply F/npcall func args))
  wrapped)

(define (F/pack-len . args)
  (hash "n" (length args) "items" args))

(define (F/unpack-len packed)
  (let ((n (if (hash? packed)
               (hash-try-get packed "n")
               #f))
        (items (cond
                 ((and (hash? packed) (hash-contains? packed "items"))
                  (hash-get packed "items"))
                 ((vector? packed) (vector->list packed))
                 ((list? packed) packed)
                 (else '()))))
    (if (and n (integer? n))
        (let loop ((xs items) (k n) (acc '()))
          (if (<= k 0)
              (reverse acc)
              (if (null? xs)
                  (loop '() (- k 1) (cons void acc))
                  (loop (cdr xs) (- k 1) (cons (car xs) acc)))))
        items)))
