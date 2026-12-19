; Four-word end-around checksum body:
;   add s,w0 ; adc w1 ; adc w2 ; adc w3 ; adc 0
; must equal four applications of
;   (s, c) = overflowing_add(s, w); s = s + c
; with no wrapping in the final materialisation. All carries are single bits.
(set-logic QF_BV)

(declare-fun s () (_ BitVec 64))
(declare-fun w0 () (_ BitVec 64))
(declare-fun w1 () (_ BitVec 64))
(declare-fun w2 () (_ BitVec 64))
(declare-fun w3 () (_ BitVec 64))

(define-fun bit64 ((b (_ BitVec 1))) (_ BitVec 64) ((_ zero_extend 63) b))
(define-fun b1 ((x (_ BitVec 64))) (_ BitVec 65) ((_ zero_extend 1) x))

; The reference recurrence over two-operand overflowing_add.
(define-fun ref1 ((a (_ BitVec 64)) (b (_ BitVec 64))) (_ BitVec 64)
  (let ((f (bvadd (b1 a) (b1 b))))
    (bvadd ((_ extract 63 0) f) (bit64 ((_ extract 64 64) f)))))
(define-fun ref4 () (_ BitVec 64)
  (ref1 (ref1 (ref1 (ref1 s w0) w1) w2) w3))

; The machine chain. Each step is a 65-bit add whose carry-in is the previous
; carry bit, exactly what x86 add/adc computes. The final adc 0 materialises it.
(define-fun f0 () (_ BitVec 65) (bvadd (b1 s) (b1 w0)))
(define-fun s0 () (_ BitVec 64) ((_ extract 63 0) f0))
(define-fun c0 () (_ BitVec 1) ((_ extract 64 64) f0))
(define-fun f1 () (_ BitVec 65) (bvadd (bvadd (b1 s0) (b1 w1)) ((_ zero_extend 64) c0)))
(define-fun s1 () (_ BitVec 64) ((_ extract 63 0) f1))
(define-fun c1 () (_ BitVec 1) ((_ extract 64 64) f1))
(define-fun f2 () (_ BitVec 65) (bvadd (bvadd (b1 s1) (b1 w2)) ((_ zero_extend 64) c1)))
(define-fun s2 () (_ BitVec 64) ((_ extract 63 0) f2))
(define-fun c2 () (_ BitVec 1) ((_ extract 64 64) f2))
(define-fun f3 () (_ BitVec 65) (bvadd (bvadd (b1 s2) (b1 w3)) ((_ zero_extend 64) c2)))
(define-fun s3 () (_ BitVec 64) ((_ extract 63 0) f3))
(define-fun c3 () (_ BitVec 1) ((_ extract 64 64) f3))
(define-fun f4 () (_ BitVec 65) (bvadd (b1 s3) ((_ zero_extend 64) c3)))
(define-fun s4 () (_ BitVec 64) ((_ extract 63 0) f4))

; Every extracted flag is 0 or 1 when widened (is_flag).
(assert (not (and
  (or (= (bit64 c0) #x0000000000000000) (= (bit64 c0) #x0000000000000001))
  (or (= (bit64 c1) #x0000000000000000) (= (bit64 c1) #x0000000000000001))
  (or (= (bit64 c2) #x0000000000000000) (= (bit64 c2) #x0000000000000001))
  (or (= (bit64 c3) #x0000000000000000) (= (bit64 c3) #x0000000000000001))
  (= s4 ref4)
  (= ((_ extract 64 64) f4) #b0))))
(check-sat)
