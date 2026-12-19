; Copy extent for small_copy up to n = 32.
; Destination base d, source base 0, initial memory mem0.
; n in [0,32]:
;   n >= 16: two 16-byte chunks [0,16), [n-16,n)
;   n >=  8: two  8-byte chunks [0, 8), [n- 8,n)
;   n >=  4: two  4-byte chunks [0, 4), [n- 4,n)
;   n >=  1: bytes 0, n/2, n-1
;   n ==  0: no access
; Prove final memory equals initial memory outside [d,d+n) and equals the
; original source byte mem0[a-d] inside it, for every d (overlap included).
; Loads precede stores, so source values are always from mem0.
(set-logic ALL)

(declare-fun mem0 () (Array Int (_ BitVec 8)))
(declare-fun n () Int)
(declare-fun d () Int)
(declare-fun a () Int)

(assert (and (>= n 0) (<= n 32)))

(define-fun w () Int (ite (>= n 16) 16 (ite (>= n 8) 8 4)))
(define-fun r () Int (- a d))
(define-fun in_dst () Bool (and (>= r 0) (< r n)))
(define-fun chunk_tier () Bool
  (or (and (>= r 0) (< r w))
      (and (>= r (- n w)) (< r n))))
(define-fun byte_tier () Bool
  (or (= r 0) (= r (div n 2)) (= r (- n 1))))
(define-fun written () Bool
  (or (and (>= n 4) chunk_tier)
      (and (>= n 1) (< n 4) byte_tier)))
(define-fun final () (_ BitVec 8)
  (ite written (select mem0 r) (select mem0 a)))

(assert (not (= final
  (ite in_dst (select mem0 r) (select mem0 a)))))
(check-sat)
