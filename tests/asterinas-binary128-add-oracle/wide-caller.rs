#![no_std]

#[allow(dead_code)]
pub struct Wide {
    hi: u128,
    lo: u128,
}

unsafe extern "Rust" {
    #[link_name = "_RNvXsB_NtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support3bigNtB5_4u256INtNtNtCs0A0OkH3uqB4_4core3ops3bit3ShrmE3shr"]
    fn pinned_shift(input: Wide, count: u32) -> Wide;
}

#[unsafe(no_mangle)]
pub fn wide_caller(hi: u128, lo: u128, count: u32) -> Wide {
    unsafe { pinned_shift(Wide { hi, lo }, count) }
}
