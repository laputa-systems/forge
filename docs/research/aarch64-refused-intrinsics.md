# AArch64 functions that Forge refuses

700 functions of `core::arch::aarch64` stop a build with "LLVM intrinsic ... is not supported by rustc_codegen_forge yet". None gives a wrong result. Found by compiling each function at O0 to O3 with Rust nightly-2026-11-13 and Forge at bbd7aa11 plus the fixes for half multiply-add and for minimum and maximum with a NaN. Left out: memory tagging, and functions that take a pointer to a generic type. Functions with a const argument were tried with a few values, so a family can hold one or two more than its line names.

The source of 1,525 published crates was searched for these names. No call was found that a normal build reaches:

- `wide` 1.8.0 holds `vuqaddq_*` and `vsqaddq_*` in its mixed-sign saturating add.
- `magetypes` 0.9.33 holds `vmin_f64`, `vmax_f64`, `vminnm_f64` and `vmaxnm_f64` in its minimum and maximum of one double.
- `archmage` 0.9.33 and `safe_unaligned_simd` 0.2.5 wrap the `vld2/3/4_dup` functions.

All of these are `#[inline]`, so a build stops only when something calls them. Private code was not searched.

## 1. Load and store of one lane or one repeated element (stable). Most likely to turn up: ordinary code for pixels and interleaved data uses these

230 functions

- `ld2r` (24; stable neon): vld2_dup_f64 vld2q_dup_f64 vld2q_dup_s64 vld2q_dup_u64 vld2_dup_f32 vld2q_dup_f32 vld2_dup_s8 vld2q_dup_s8 vld2_dup_s16 vld2q_dup_s16 vld2_dup_s32 vld2q_dup_s32 vld2_dup_s64 vld2_dup_u64 vld2_dup_u8 vld2q_dup_u8 vld2_dup_u16 vld2q_dup_u16 vld2_dup_u32 vld2q_dup_u32 vld2_dup_p8 vld2q_dup_p8 vld2_dup_p16 vld2q_dup_p16
- `ld2lane` (24; stable neon): vld2_lane_f64 vld2_lane_s64 vld2_lane_u64 vld2q_lane_f64 vld2q_lane_s8 vld2q_lane_s64 vld2q_lane_u8 vld2q_lane_u64 vld2q_lane_p8 vld2_lane_f32 vld2q_lane_f32 vld2_lane_s8 vld2_lane_s16 vld2q_lane_s16 vld2_lane_s32 vld2q_lane_s32 vld2_lane_u8 vld2_lane_u16 vld2q_lane_u16 vld2_lane_u32 vld2q_lane_u32 vld2_lane_p8 vld2_lane_p16 vld2q_lane_p16
- `ld3r` (24; stable neon): vld3_dup_f64 vld3q_dup_f64 vld3q_dup_s64 vld3q_dup_u64 vld3_dup_f32 vld3q_dup_f32 vld3_dup_s8 vld3q_dup_s8 vld3_dup_s16 vld3q_dup_s16 vld3_dup_s32 vld3q_dup_s32 vld3_dup_s64 vld3_dup_u64 vld3_dup_u8 vld3q_dup_u8 vld3_dup_u16 vld3q_dup_u16 vld3_dup_u32 vld3q_dup_u32 vld3_dup_p8 vld3q_dup_p8 vld3_dup_p16 vld3q_dup_p16
- `ld4r` (24; stable neon): vld4_dup_f64 vld4q_dup_f64 vld4q_dup_s64 vld4q_dup_u64 vld4_dup_f32 vld4q_dup_f32 vld4_dup_s8 vld4q_dup_s8 vld4_dup_s16 vld4q_dup_s16 vld4_dup_s32 vld4q_dup_s32 vld4_dup_s64 vld4_dup_u64 vld4_dup_u8 vld4q_dup_u8 vld4_dup_u16 vld4q_dup_u16 vld4_dup_u32 vld4q_dup_u32 vld4_dup_p8 vld4q_dup_p8 vld4_dup_p16 vld4q_dup_p16
- `ld4lane` (24; stable neon): vld4_lane_f64 vld4_lane_s64 vld4_lane_u64 vld4q_lane_f64 vld4q_lane_s8 vld4q_lane_s64 vld4q_lane_u8 vld4q_lane_u64 vld4q_lane_p8 vld4_lane_f32 vld4q_lane_f32 vld4_lane_s8 vld4_lane_s16 vld4q_lane_s16 vld4_lane_s32 vld4q_lane_s32 vld4_lane_u8 vld4_lane_u16 vld4q_lane_u16 vld4_lane_u32 vld4q_lane_u32 vld4_lane_p8 vld4_lane_p16 vld4q_lane_p16
- `st3lane` (24; stable neon): vst3_lane_f64 vst3_lane_s64 vst3_lane_u64 vst3q_lane_f64 vst3q_lane_s8 vst3q_lane_s64 vst3q_lane_u8 vst3q_lane_u64 vst3q_lane_p8 vst3_lane_f32 vst3q_lane_f32 vst3_lane_s8 vst3_lane_s16 vst3q_lane_s16 vst3_lane_s32 vst3q_lane_s32 vst3_lane_u8 vst3_lane_u16 vst3q_lane_u16 vst3_lane_u32 vst3q_lane_u32 vst3_lane_p8 vst3_lane_p16 vst3q_lane_p16
- `st4lane` (24; stable neon): vst4_lane_f64 vst4_lane_s64 vst4_lane_u64 vst4q_lane_f64 vst4q_lane_s8 vst4q_lane_s64 vst4q_lane_u8 vst4q_lane_u64 vst4q_lane_p8 vst4_lane_f32 vst4q_lane_f32 vst4_lane_s8 vst4_lane_s16 vst4q_lane_s16 vst4_lane_s32 vst4q_lane_s32 vst4_lane_u8 vst4_lane_u16 vst4q_lane_u16 vst4_lane_u32 vst4q_lane_u32 vst4_lane_p8 vst4_lane_p16 vst4q_lane_p16
- `ld3lane` (23; stable neon): vld3_lane_f64 vld3_lane_s64 vld3q_lane_f64 vld3q_lane_s8 vld3q_lane_s64 vld3q_lane_u8 vld3q_lane_u64 vld3q_lane_p8 vld3_lane_f32 vld3q_lane_f32 vld3_lane_s8 vld3_lane_s16 vld3q_lane_s16 vld3_lane_s32 vld3q_lane_s32 vld3_lane_u8 vld3_lane_u16 vld3q_lane_u16 vld3_lane_u32 vld3q_lane_u32 vld3_lane_p8 vld3_lane_p16 vld3q_lane_p16
- `st2lane` (22; stable neon): vst2_lane_u64 vst2q_lane_f64 vst2q_lane_s8 vst2q_lane_s64 vst2q_lane_u8 vst2q_lane_u64 vst2q_lane_p8 vst2_lane_f32 vst2q_lane_f32 vst2_lane_s8 vst2_lane_s16 vst2q_lane_s16 vst2_lane_s32 vst2q_lane_s32 vst2_lane_u8 vst2_lane_u16 vst2q_lane_u16 vst2_lane_u32 vst2q_lane_u32 vst2_lane_p8 vst2_lane_p16 vst2q_lane_p16
- `ld2lane` (2; stable neon,aes): vld2_lane_p64 vld2q_lane_p64
- `ld2r` (2; stable neon,aes): vld2q_dup_p64 vld2_dup_p64
- `ld3lane` (2; stable neon,aes): vld3_lane_p64 vld3q_lane_p64
- `ld3r` (2; stable neon,aes): vld3q_dup_p64 vld3_dup_p64
- `ld4lane` (2; stable neon,aes): vld4_lane_p64 vld4q_lane_p64
- `ld4r` (2; stable neon,aes): vld4q_dup_p64 vld4_dup_p64
- `st3lane` (2; stable neon,aes): vst3_lane_p64 vst3q_lane_p64
- `st4lane` (2; stable neon,aes): vst4_lane_p64 vst4q_lane_p64
- `st2lane` (1; stable neon,aes): vst2q_lane_p64

## 2. Conversions with a rounding mode or fixed point, absolute compares, narrowing with rounding, mixed-sign saturating add, min and max of one double (stable). Plausible in image, audio and maths code

130 functions

- `facge` (12; stable neon): vcage_f64 vcageq_f64 vcaged_f64 vcages_f32 vcale_f64 vcaleq_f64 vcaled_f64 vcales_f32 vcage_f32 vcageq_f32 vcale_f32 vcaleq_f32
- `facgt` (12; stable neon): vcagt_f64 vcagtq_f64 vcagtd_f64 vcagts_f32 vcalt_f64 vcaltq_f64 vcaltd_f64 vcalts_f32 vcagt_f32 vcagtq_f32 vcalt_f32 vcaltq_f32
- `rsubhn` (12; stable neon): vrsubhn_high_s16 vrsubhn_high_s32 vrsubhn_high_s64 vrsubhn_high_u16 vrsubhn_high_u32 vrsubhn_high_u64 vrsubhn_s16 vrsubhn_s32 vrsubhn_s64 vrsubhn_u16 vrsubhn_u32 vrsubhn_u64
- `usqadd` (12; stable neon): vsqadd_u8 vsqaddq_u8 vsqadd_u16 vsqaddq_u16 vsqadd_u32 vsqaddq_u32 vsqadd_u64 vsqaddq_u64 vsqaddb_u8 vsqaddh_u16 vsqaddd_u64 vsqadds_u32
- `suqadd` (12; stable neon): vuqadd_s8 vuqaddq_s8 vuqadd_s16 vuqaddq_s16 vuqadd_s32 vuqaddq_s32 vuqadd_s64 vuqaddq_s64 vuqaddb_s8 vuqaddh_s16 vuqaddd_s64 vuqadds_s32
- `raddhn` (12; stable neon): vraddhn_high_s16 vraddhn_high_s32 vraddhn_high_s64 vraddhn_high_u16 vraddhn_high_u32 vraddhn_high_u64 vraddhn_s16 vraddhn_s32 vraddhn_s64 vraddhn_u16 vraddhn_u32 vraddhn_u64
- `vcvtfxs2fp` (6; stable neon): vcvt_n_f64_s64 vcvtq_n_f64_s64 vcvts_n_f32_s32 vcvtd_n_f64_s64 vcvt_n_f32_s32 vcvtq_n_f32_s32
- `vcvtfxu2fp` (6; stable neon): vcvt_n_f64_u64 vcvtq_n_f64_u64 vcvts_n_f32_u32 vcvtd_n_f64_u64 vcvt_n_f32_u32 vcvtq_n_f32_u32
- `vcvtfp2fxs` (6; stable neon): vcvt_n_s64_f64 vcvtq_n_s64_f64 vcvts_n_s32_f32 vcvtd_n_s64_f64 vcvt_n_s32_f32 vcvtq_n_s32_f32
- `vcvtfp2fxu` (6; stable neon): vcvt_n_u64_f64 vcvtq_n_u64_f64 vcvts_n_u32_f32 vcvtd_n_u64_f64 vcvt_n_u32_f32 vcvtq_n_u32_f32
- `fcvtas` (3; stable neon): vcvta_s64_f64 vcvtas_s32_f32 vcvtad_s64_f64
- `fcvtau` (3; stable neon): vcvta_u64_f64 vcvtas_u32_f32 vcvtad_u64_f64
- `fcvtms` (3; stable neon): vcvtm_s64_f64 vcvtms_s32_f32 vcvtmd_s64_f64
- `fcvtmu` (3; stable neon): vcvtm_u64_f64 vcvtms_u32_f32 vcvtmd_u64_f64
- `fcvtns` (3; stable neon): vcvtn_s64_f64 vcvtns_s32_f32 vcvtnd_s64_f64
- `fcvtnu` (3; stable neon): vcvtn_u64_f64 vcvtns_u32_f32 vcvtnd_u64_f64
- `fcvtps` (3; stable neon): vcvtp_s64_f64 vcvtps_s32_f32 vcvtpd_s64_f64
- `fcvtpu` (3; stable neon): vcvtp_u64_f64 vcvtps_u32_f32 vcvtpd_u64_f64
- `fcvtxn` (3; stable neon): vcvtx_f32_f64 vcvtx_high_f32_f64 vcvtxd_f32_f64
- `fabd` (2; stable neon): vabd_f64 vabdd_f64
- `fmax` (1; stable neon): vmax_f64
- `fmaxnm` (1; stable neon): vmaxnm_f64
- `fmin` (1; stable neon): vmin_f64
- `fminnm` (1; stable neon): vminnm_f64
- `roundeven` (1; stable neon): vrndns_f32

## 3. Mostly one-lane 64-bit and scalar forms of integer saturating and shifting functions, and reciprocal estimates (stable). Rare

94 functions

- `sqshlu` (12; stable neon): vqshlub_n_s8 vqshlud_n_s64 vqshluh_n_s16 vqshlus_n_s32 vqshlu_n_s8 vqshluq_n_s8 vqshlu_n_s16 vqshluq_n_s16 vqshlu_n_s32 vqshluq_n_s32 vqshlu_n_s64 vqshluq_n_s64
- `fmulx` (9; stable neon): vmulx_f64 vmulx_lane_f64 vmulx_laneq_f64 vmulxd_f64 vmulxs_f32 vmulxd_lane_f64 vmulxd_laneq_f64 vmulxs_lane_f32 vmulxs_laneq_f32
- `sqdmulls.scalar` (9; stable neon): vqdmlals_lane_s32 vqdmlals_laneq_s32 vqdmlals_s32 vqdmlsls_lane_s32 vqdmlsls_laneq_s32 vqdmlsls_s32 vqdmulls_laneq_s32 vqdmulls_lane_s32 vqdmulls_s32
- `srshl` (6; stable neon): vrshld_s64 vrshrd_n_s64 vrsrad_n_s64 vrshl_s64 vrshr_n_s64 vrsra_n_s64
- `urshl` (6; stable neon): vrshld_u64 vrshrd_n_u64 vrsrad_n_u64 vrshl_u64 vrshr_n_u64 vrsra_n_u64
- `sqadd` (5; stable neon): vqadds_s32 vqaddd_s64 vqdmlalh_lane_s16 vqdmlalh_laneq_s16 vqdmlalh_s16
- `sqsub` (5; stable neon): vqdmlslh_lane_s16 vqdmlslh_laneq_s16 vqdmlslh_s16 vqsubs_s32 vqsubd_s64
- `sqshl` (4; stable neon): vqshld_n_s64 vqshld_s64 vqshl_n_s64 vqshl_s64
- `uqshl` (4; stable neon): vqshld_n_u64 vqshld_u64 vqshl_n_u64 vqshl_u64
- `sqabs` (3; stable neon): vqabs_s64 vqabss_s32 vqabsd_s64
- `sqrshl` (3; stable neon): vqrshld_s64 vqrshls_s32 vqrshl_s64
- `uqrshl` (3; stable neon): vqrshls_u32 vqrshld_u64 vqrshl_u64
- `uqadd` (2; stable neon): vqadds_u32 vqaddd_u64
- `sqneg` (2; stable neon): vqneg_s64 vqnegd_s64
- `uqsub` (2; stable neon): vqsubs_u32 vqsubd_u64
- `frecpx` (2; stable neon): vrecpxd_f64 vrecpxs_f32
- `sshl` (2; stable neon): vshld_s64 vshl_s64
- `ushl` (2; stable neon): vshld_u64 vshl_u64
- `urecpe` (2; stable neon): vrecpe_u32 vrecpeq_u32
- `ursqrte` (2; stable neon): vrsqrte_u32 vrsqrteq_u32
- `abs` (1; stable neon): vabsd_s64
- `scalar.sqxtn` (1; stable neon): vqmovnd_s64
- `scalar.uqxtn` (1; stable neon): vqmovnd_u64
- `sqshrn` (1; stable neon): vqshrnd_n_s64
- `uqshrn` (1; stable neon): vqshrnd_n_u64
- `frecpe` (1; stable neon): vrecpe_f64
- `frecps` (1; stable neon): vrecps_f64
- `frsqrte` (1; stable neon): vrsqrte_f64
- `frsqrts` (1; stable neon): vrsqrts_f64

## 4. Half precision vectors that need FEAT_FP16 (stable). Rare, and only in code with a run-time check for the feature

84 functions

- `fmlal2` (6; stable fp16): vfmlal_high_f16 vfmlalq_high_f16 vfmlal_lane_high_f16 vfmlal_laneq_high_f16 vfmlalq_lane_high_f16 vfmlalq_laneq_high_f16
- `fmlal` (6; stable fp16): vfmlal_lane_low_f16 vfmlal_laneq_low_f16 vfmlalq_lane_low_f16 vfmlalq_laneq_low_f16 vfmlal_low_f16 vfmlalq_low_f16
- `fmlsl2` (6; stable fp16): vfmlsl_high_f16 vfmlslq_high_f16 vfmlsl_lane_high_f16 vfmlsl_laneq_high_f16 vfmlslq_lane_high_f16 vfmlslq_laneq_high_f16
- `fmlsl` (6; stable fp16): vfmlsl_lane_low_f16 vfmlsl_laneq_low_f16 vfmlslq_lane_low_f16 vfmlslq_laneq_low_f16 vfmlsl_low_f16 vfmlslq_low_f16
- `fmulx` (6; stable fp16): vmulx_f16 vmulxq_f16 vmulx_lane_f16 vmulx_laneq_f16 vmulxq_lane_f16 vmulxq_laneq_f16
- `facge` (4; stable fp16): vcage_f16 vcageq_f16 vcale_f16 vcaleq_f16
- `facgt` (4; stable fp16): vcagt_f16 vcagtq_f16 vcalt_f16 vcaltq_f16
- `fcvtas` (2; stable fp16): vcvta_s16_f16 vcvtaq_s16_f16
- `fcvtau` (2; stable fp16): vcvta_u16_f16 vcvtaq_u16_f16
- `fcvtms` (2; stable fp16): vcvtm_s16_f16 vcvtmq_s16_f16
- `fcvtmu` (2; stable fp16): vcvtm_u16_f16 vcvtmq_u16_f16
- `fcvtns` (2; stable fp16): vcvtn_s16_f16 vcvtnq_s16_f16
- `fcvtnu` (2; stable fp16): vcvtn_u16_f16 vcvtnq_u16_f16
- `fcvtps` (2; stable fp16): vcvtp_s16_f16 vcvtpq_s16_f16
- `fcvtpu` (2; stable fp16): vcvtp_u16_f16 vcvtpq_u16_f16
- `nearbyint` (2; stable fp16): vrndi_f16 vrndiq_f16
- `fabd` (2; stable fp16): vabd_f16 vabdq_f16
- `vcvtfxs2fp` (2; stable fp16): vcvt_n_f16_s16 vcvtq_n_f16_s16
- `vcvtfxu2fp` (2; stable fp16): vcvt_n_f16_u16 vcvtq_n_f16_u16
- `vcvtfp2fxs` (2; stable fp16): vcvt_n_s16_f16 vcvtq_n_s16_f16
- `vcvtfp2fxu` (2; stable fp16): vcvt_n_u16_f16 vcvtq_n_u16_f16
- `fmax` (2; stable fp16): vmax_f16 vmaxq_f16
- `fmaxnm` (2; stable fp16): vmaxnm_f16 vmaxnmq_f16
- `fmin` (2; stable fp16): vmin_f16 vminq_f16
- `fminnm` (2; stable fp16): vminnm_f16 vminnmq_f16
- `frecpe` (2; stable fp16): vrecpe_f16 vrecpeq_f16
- `frecps` (2; stable fp16): vrecps_f16 vrecpsq_f16
- `roundeven` (2; stable fp16): vrndn_f16 vrndnq_f16
- `frsqrte` (2; stable fp16): vrsqrte_f16 vrsqrteq_f16
- `frsqrts` (2; stable fp16): vrsqrts_f16 vrsqrtsq_f16

## 5. Functions behind a nightly feature gate (half scalars, complex arithmetic, frint32/64, SM3 and SM4, random numbers). Least likely

162 functions

- `vcmla.rot0` (13; unstable stdarch_neon_fcma): vcmla_f16 vcmlaq_f16 vcmla_f32 vcmlaq_f32 vcmlaq_f64 vcmla_lane_f16 vcmlaq_lane_f16 vcmla_lane_f32 vcmlaq_lane_f32 vcmla_laneq_f16 vcmlaq_laneq_f16 vcmla_laneq_f32 vcmlaq_laneq_f32
- `vcmla.rot90` (13; unstable stdarch_neon_fcma): vcmla_rot90_f16 vcmlaq_rot90_f16 vcmla_rot90_f32 vcmlaq_rot90_f32 vcmlaq_rot90_f64 vcmla_rot90_lane_f16 vcmlaq_rot90_lane_f16 vcmla_rot90_lane_f32 vcmlaq_rot90_lane_f32 vcmla_rot90_laneq_f16 vcmlaq_rot90_laneq_f16 vcmla_rot90_laneq_f32 vcmlaq_rot90_laneq_f32
- `vcmla.rot180` (12; unstable stdarch_neon_fcma): vcmla_rot180_f16 vcmlaq_rot180_f16 vcmla_rot180_f32 vcmlaq_rot180_f32 vcmlaq_rot180_f64 vcmla_rot180_lane_f16 vcmlaq_rot180_lane_f16 vcmla_rot180_lane_f32 vcmla_rot180_laneq_f16 vcmlaq_rot180_laneq_f16 vcmla_rot180_laneq_f32 vcmlaq_rot180_laneq_f32
- `vcmla.rot270` (12; unstable stdarch_neon_fcma): vcmla_rot270_f16 vcmlaq_rot270_f16 vcmla_rot270_f32 vcmlaq_rot270_f32 vcmlaq_rot270_f64 vcmla_rot270_lane_f16 vcmlaq_rot270_lane_f16 vcmlaq_rot270_lane_f32 vcmla_rot270_laneq_f16 vcmlaq_rot270_laneq_f16 vcmla_rot270_laneq_f32 vcmlaq_rot270_laneq_f32
- `fmulx` (5; unstable stdarch_neon_f16): vmulx_n_f16 vmulxq_n_f16 vmulxh_f16 vmulxh_lane_f16 vmulxh_laneq_f16
- `vcadd.rot270` (5; unstable stdarch_neon_fcma): vcadd_rot270_f16 vcaddq_rot270_f16 vcadd_rot270_f32 vcaddq_rot270_f32 vcaddq_rot270_f64
- `vcadd.rot90` (5; unstable stdarch_neon_fcma): vcadd_rot90_f16 vcaddq_rot90_f16 vcadd_rot90_f32 vcaddq_rot90_f32 vcaddq_rot90_f64
- `frint32x` (4; unstable stdarch_neon_ftts): vrnd32x_f32 vrnd32xq_f32 vrnd32xq_f64 vrnd32x_f64
- `frint32z` (4; unstable stdarch_neon_ftts): vrnd32z_f32 vrnd32zq_f32 vrnd32zq_f64 vrnd32z_f64
- `frint64x` (4; unstable stdarch_neon_ftts): vrnd64x_f32 vrnd64xq_f32 vrnd64xq_f64 vrnd64x_f64
- `frint64z` (4; unstable stdarch_neon_ftts): vrnd64z_f32 vrnd64zq_f32 vrnd64zq_f64 vrnd64z_f64
- `fcvtas` (3; unstable stdarch_neon_f16): vcvtah_s16_f16 vcvtah_s32_f16 vcvtah_s64_f16
- `fcvtau` (3; unstable stdarch_neon_f16): vcvtah_u16_f16 vcvtah_u32_f16 vcvtah_u64_f16
- `vcvtfxs2fp` (3; unstable stdarch_neon_f16): vcvth_n_f16_s16 vcvth_n_f16_s32 vcvth_n_f16_s64
- `vcvtfxu2fp` (3; unstable stdarch_neon_f16): vcvth_n_f16_u16 vcvth_n_f16_u32 vcvth_n_f16_u64
- `vcvtfp2fxs` (3; unstable stdarch_neon_f16): vcvth_n_s16_f16 vcvth_n_s32_f16 vcvth_n_s64_f16
- `vcvtfp2fxu` (3; unstable stdarch_neon_f16): vcvth_n_u16_f16 vcvth_n_u32_f16 vcvth_n_u64_f16
- `fcvtms` (3; unstable stdarch_neon_f16): vcvtmh_s16_f16 vcvtmh_s32_f16 vcvtmh_s64_f16
- `fcvtmu` (3; unstable stdarch_neon_f16): vcvtmh_u16_f16 vcvtmh_u32_f16 vcvtmh_u64_f16
- `fcvtns` (3; unstable stdarch_neon_f16): vcvtnh_s16_f16 vcvtnh_s32_f16 vcvtnh_s64_f16
- `fcvtnu` (3; unstable stdarch_neon_f16): vcvtnh_u16_f16 vcvtnh_u32_f16 vcvtnh_u64_f16
- `fcvtps` (3; unstable stdarch_neon_f16): vcvtph_s16_f16 vcvtph_s32_f16 vcvtph_s64_f16
- `fcvtpu` (3; unstable stdarch_neon_f16): vcvtph_u16_f16 vcvtph_u32_f16 vcvtph_u64_f16
- `facge` (2; unstable stdarch_neon_f16): vcageh_f16 vcaleh_f16
- `facgt` (2; unstable stdarch_neon_f16): vcagth_f16 vcalth_f16
- `ld2r` (2; unstable stdarch_neon_f16): vld2_dup_f16 vld2q_dup_f16
- `ld2lane` (2; unstable stdarch_neon_f16): vld2_lane_f16 vld2q_lane_f16
- `ld3r` (2; unstable stdarch_neon_f16): vld3_dup_f16 vld3q_dup_f16
- `ld3lane` (2; unstable stdarch_neon_f16): vld3_lane_f16 vld3q_lane_f16
- `ld4r` (2; unstable stdarch_neon_f16): vld4_dup_f16 vld4q_dup_f16
- `ld4lane` (2; unstable stdarch_neon_f16): vld4_lane_f16 vld4q_lane_f16
- `st2lane` (2; unstable stdarch_neon_f16): vst2_lane_f16 vst2q_lane_f16
- `st3lane` (2; unstable stdarch_neon_f16): vst3_lane_f16 vst3q_lane_f16
- `st4lane` (2; unstable stdarch_neon_f16): vst4_lane_f16 vst4q_lane_f16
- `rndr` (1; unstable stdarch_aarch64_rand): __rndr
- `rndrrs` (1; unstable stdarch_aarch64_rand): __rndrrs
- `fabd` (1; unstable stdarch_neon_f16): vabdh_f16
- `fmax` (1; unstable stdarch_neon_f16): vmaxh_f16
- `fmaxnm` (1; unstable stdarch_neon_f16): vmaxnmh_f16
- `fmin` (1; unstable stdarch_neon_f16): vminh_f16
- `fminnm` (1; unstable stdarch_neon_f16): vminnmh_f16
- `frecpe` (1; unstable stdarch_neon_f16): vrecpeh_f16
- `frecps` (1; unstable stdarch_neon_f16): vrecpsh_f16
- `frecpx` (1; unstable stdarch_neon_f16): vrecpxh_f16
- `nearbyint` (1; unstable stdarch_neon_f16): vrndih_f16
- `roundeven` (1; unstable stdarch_neon_f16): vrndnh_f16
- `frsqrte` (1; unstable stdarch_neon_f16): vrsqrteh_f16
- `frsqrts` (1; unstable stdarch_neon_f16): vrsqrtsh_f16
- `crypto.sm3partw1` (1; unstable stdarch_neon_sm4): vsm3partw1q_u32
- `crypto.sm3partw2` (1; unstable stdarch_neon_sm4): vsm3partw2q_u32
- `crypto.sm3ss1` (1; unstable stdarch_neon_sm4): vsm3ss1q_u32
- `crypto.sm3tt1a` (1; unstable stdarch_neon_sm4): vsm3tt1aq_u32
- `crypto.sm3tt1b` (1; unstable stdarch_neon_sm4): vsm3tt1bq_u32
- `crypto.sm3tt2a` (1; unstable stdarch_neon_sm4): vsm3tt2aq_u32
- `crypto.sm3tt2b` (1; unstable stdarch_neon_sm4): vsm3tt2bq_u32
- `crypto.sm4ekey` (1; unstable stdarch_neon_sm4): vsm4ekeyq_u32
- `crypto.sm4e` (1; unstable stdarch_neon_sm4): vsm4eq_u32
