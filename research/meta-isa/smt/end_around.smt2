; End-around carry no-wrap:
; For two-operand s + w, let low be the low word and c the carry. Then
; low + c never wraps, and fusing `low + c` into the next word as
; `adc low, next` equals `overflowing_add(low + c, next)`.
(set-logic QF_BV)

(declare-fun s () (_ BitVec 64))
(declare-fun w () (_ BitVec 64))
(declare-fun nxt () (_ BitVec 64))

(define-fun b1 ((x (_ BitVec 64))) (_ BitVec 65) ((_ zero_extend 1) x))
(define-fun bit64 ((b (_ BitVec 1))) (_ BitVec 64) ((_ zero_extend 63) b))

(define-fun full () (_ BitVec 65) (bvadd (b1 s) (b1 w)))
(define-fun low () (_ BitVec 64) ((_ extract 63 0) full))
(define-fun c () (_ BitVec 1) ((_ extract 64 64) full))

; Materialised end-around sum: low + c in 65 bits, high bit must be zero.
(define-fun sum65 () (_ BitVec 65) (bvadd (b1 low) (b1 (bit64 c))))
(define-fun sum () (_ BitVec 64) ((_ extract 63 0) sum65))

; Reference next overflowing_add(sum, nxt).
(define-fun ref_next () (_ BitVec 65) (bvadd (b1 sum) (b1 nxt)))

; Fused adc low, nxt with incoming CF=c.
(define-fun fused () (_ BitVec 65)
  (bvadd (bvadd (b1 low) (b1 nxt)) ((_ zero_extend 64) c)))

(assert (or
  (not (= ((_ extract 64 64) sum65) #b0))
  (not (= fused ref_next))))
(check-sat)
