; Negative control for copy_extent.smt2: raise the inline threshold to 33
; while keeping two 16-byte chunks. Byte 16 of a 33-byte copy is left
; unwritten. Must be sat.
(set-logic ALL)

(declare-fun mem0 () (Array Int (_ BitVec 8)))
(declare-fun n () Int)
(declare-fun d () Int)
(declare-fun a () Int)

(assert (and (>= n 0) (<= n 33)))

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
