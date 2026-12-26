// Fused multiply-add and multiply-subtract on half lanes against a scalar
// model: `simd_fma` on 2, 4, 8 and 16 lanes in functions with and without
// FEAT_FP16, and the NEON vector, by-lane, by-scalar and scalar forms.
// Special values in every combination, then random triples. Prints a hash
// of the FEAT_FP16 results with NaNs made equal, so LLVM and Forge also
// compare. Without FEAT_FP16 only Forge is held to the model: LLVM computes
// in `f32` there and rounds twice, as for 0x790c * 0xb180 + 0x88dd.
#![feature(core_intrinsics, f16, repr_simd, stdarch_neon_f16)]
#![allow(internal_features)]

#[cfg(target_arch = "aarch64")]
mod half {
    use std::arch::aarch64::*;
    use std::hint::black_box;
    use std::intrinsics::simd::{simd_fma, simd_relaxed_fma};
    use std::mem::transmute;

    #[repr(simd)]
    #[derive(Clone, Copy)]
    struct Half<const N: usize>([f16; N]);

    const EDGES: [u16; 19] = [
        0x0000, 0x8000, 0x0001, 0x8001, 0x03ff, 0x0400, 0x3555, 0x3801, 0x3bff, 0x3c00, 0x3c01, 0xbc00, 0x4200, 0x7bff, 0xfbff, 0x7c00, 0xfc00,
        0x7e00, 0x7d01,
    ];

    fn quiet(x: f16) -> u16 {
        if x.is_nan() { 0x7e00 } else { x.to_bits() }
    }

    /// The product of two halves is exact in an `f64`, and the sum rounds to
    /// the same half as the exact sum does.
    fn model(a: f16, b: f16, c: f16) -> u16 {
        quiet((f64::from(a) * f64::from(b) + f64::from(c)) as f16)
    }

    #[inline(never)]
    fn generic<const N: usize>(a: Half<N>, b: Half<N>, c: Half<N>) -> Half<N> {
        unsafe { simd_fma(a, b, c) }
    }

    #[inline(never)]
    fn scalar(a: f16, b: f16, c: f16) -> f16 {
        a.mul_add(b, c)
    }

    #[inline(never)]
    fn relaxed<const N: usize>(a: Half<N>, b: Half<N>, c: Half<N>) -> Half<N> {
        unsafe { simd_relaxed_fma(a, b, c) }
    }

    #[inline(never)]
    #[target_feature(enable = "fp16")]
    fn native<const N: usize>(a: Half<N>, b: Half<N>, c: Half<N>) -> Half<N> {
        unsafe { simd_fma(a, b, c) }
    }

    fn lanes<const N: usize>(at: &dyn Fn(usize) -> f16) -> Half<N> {
        black_box(Half(std::array::from_fn(at)))
    }

    fn out<const N: usize>(v: Half<N>) -> [f16; N] {
        unsafe { std::mem::transmute_copy(&v) }
    }

    /// Every NEON form: its name, its number of lanes `n`, the result (lane
    /// `i` holds result `i % n`), the second factor and whether it subtracts.
    #[inline(never)]
    #[target_feature(enable = "neon,fp16")]
    fn neon(a: [f16; 8], b: [f16; 8], c: [f16; 8]) -> Vec<(&'static str, usize, [f16; 8], [f16; 8], bool)> {
        let (qa, qb, qc): (float16x8_t, float16x8_t, float16x8_t) = unsafe { (transmute(a), transmute(b), transmute(c)) };
        let (da, db, dc) = (vget_low_f16(qa), vget_low_f16(qb), vget_low_f16(qc));
        let q = |v: float16x8_t| -> [f16; 8] { unsafe { transmute(v) } };
        let d = |v: float16x4_t| q(vcombine_f16(v, v));
        vec![
            ("fma", 4, d(vfma_f16(dc, da, db)), b, false),
            ("fmaq", 8, q(vfmaq_f16(qc, qa, qb)), b, false),
            ("fms", 4, d(vfms_f16(dc, da, db)), b, true),
            ("fmsq", 8, q(vfmsq_f16(qc, qa, qb)), b, true),
            ("fma_lane", 4, d(vfma_lane_f16::<3>(dc, da, db)), [b[3]; 8], false),
            ("fmaq_lane", 8, q(vfmaq_lane_f16::<1>(qc, qa, db)), [b[1]; 8], false),
            ("fma_laneq", 4, d(vfma_laneq_f16::<6>(dc, da, qb)), [b[6]; 8], false),
            ("fmaq_laneq", 8, q(vfmaq_laneq_f16::<7>(qc, qa, qb)), [b[7]; 8], false),
            ("fms_lane", 4, d(vfms_lane_f16::<2>(dc, da, db)), [b[2]; 8], true),
            ("fmsq_laneq", 8, q(vfmsq_laneq_f16::<5>(qc, qa, qb)), [b[5]; 8], true),
            ("fma_n", 4, d(vfma_n_f16(dc, da, b[0])), [b[0]; 8], false),
            ("fmsq_n", 8, q(vfmsq_n_f16(qc, qa, b[4])), [b[4]; 8], true),
            ("fmah", 1, [vfmah_f16(c[0], a[0], b[0]); 8], [b[0]; 8], false),
            ("fmsh", 1, [vfmsh_f16(c[0], a[0], b[0]); 8], [b[0]; 8], true),
            ("fmah_laneq", 1, [vfmah_laneq_f16::<3>(c[0], a[0], qb); 8], [b[3]; 8], false),
        ]
    }

    pub fn run() {
        let fp16 = std::arch::is_aarch64_feature_detected!("fp16");
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut triples: Vec<[f16; 3]> = Vec::new();
        for a in EDGES {
            for b in EDGES {
                for c in EDGES {
                    triples.push([a, b, c].map(f16::from_bits));
                }
            }
        }
        for _ in 0..20_000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            triples.push([seed as u16, (seed >> 16) as u16, (seed >> 32) as u16].map(f16::from_bits));
        }
        let mut hash = 0u64;
        let mut check = |name: &str, got: &[f16], want: &dyn Fn(usize) -> u16| {
            for (i, &x) in got.iter().enumerate() {
                assert_eq!(quiet(x), want(i), "{name}, lane {i}");
                hash = (hash ^ u64::from(quiet(x))).wrapping_mul(0x100_0000_01b3);
            }
        };
        for t in triples.chunks_exact(16) {
            let at = |k: usize| move |i: usize| t[i][k];
            let want = |i: usize| model(t[i][0], t[i][1], t[i][2]);
            macro_rules! width {
                ($n:literal) => {{
                    let (a, b, c) = (lanes::<$n>(&at(0)), lanes::<$n>(&at(1)), lanes::<$n>(&at(2)));
                    if cfg!(forge) {
                        for (i, x) in out(generic(a, b, c)).into_iter().enumerate() {
                            assert_eq!(quiet(x), want(i), concat!("simd_fma without fp16 x", $n, ", lane {}"), i);
                            assert_eq!(quiet(scalar(t[i][0], t[i][1], t[i][2])), want(i), "mul_add without fp16");
                        }
                    }
                    // Rounding once or twice is up to the backend.
                    for (i, x) in out(relaxed(a, b, c)).into_iter().enumerate() {
                        let twice = quiet(black_box(t[i][0] * t[i][1]) + t[i][2]);
                        assert!(quiet(x) == want(i) || quiet(x) == twice, concat!("simd_relaxed_fma x", $n, ", lane {}"), i);
                    }
                    if fp16 {
                        check(concat!("simd_fma fp16 x", $n), &out(unsafe { native(a, b, c) }), &want);
                    }
                }};
            }
            width!(2);
            width!(4);
            width!(8);
            width!(16);
            if fp16 {
                let [a, b, c]: [[f16; 8]; 3] = std::array::from_fn(|k| black_box(std::array::from_fn(|i| t[i][k])));
                for (name, n, got, by, minus) in unsafe { neon(a, b, c) } {
                    check(name, &got, &|i| model(if minus { -a[i % n] } else { a[i % n] }, by[i % n], c[i % n]));
                }
            }
        }
        println!("half fma, fp16 {fp16}: {hash:016x}");
    }
}

fn main() {
    #[cfg(target_arch = "aarch64")]
    half::run();
}
