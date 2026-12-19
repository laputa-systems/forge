; Negative control for end_around.smt2: set the carry when s+w >= 2^64-1
; (off by one instead of >= 2^64). Then low + c wraps for some input.
(set-logic QF_BV)

(declare-fun s () (_ BitVec 64))
(declare-fun w () (_ BitVec 64))
(declare-fun nxt () (_ BitVec 64))

(define-fun b1 ((x (_ BitVec 64))) (_ BitVec 65) ((_ zero_extend 1) x))
(define-fun bit64 ((b (_ BitVec 1))) (_ BitVec 64) ((_ zero_extend 63) b))

(define-fun full () (_ BitVec 65) (bvadd (b1 s) (b1 w)))
(define-fun low () (_ BitVec 64) ((_ extract 63 0) full))
(define-fun c_wrong () (_ BitVec 1)
  (ite (bvuge full ((_ zero_extend 1) #xffffffffffffffff)) #b1 #b0))

(define-fun sum65 () (_ BitVec 65) (bvadd (b1 low) (b1 (bit64 c_wrong))))
(define-fun sum () (_ BitVec 64) ((_ extract 63 0) sum65))
(define-fun ref_next () (_ BitVec 65) (bvadd (b1 sum) (b1 nxt)))
(define-fun fused () (_ BitVec 65)
  (bvadd (bvadd (b1 low) (b1 nxt)) ((_ zero_extend 64) c_wrong)))

(assert (or
  (not (= ((_ extract 64 64) sum65) #b0))
  (not (= fused ref_next))))
(check-sat)
