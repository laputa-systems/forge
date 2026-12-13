#![no_std]
#![allow(improper_ctypes_definitions)]

// These are primitive-operation witnesses for the integer calls in the typed
// add inventory. They do not stand in for the actual compiler_builtins
// instances and never define a quad provider symbol.
#[unsafe(no_mangle)]
pub extern "C" fn leaf_sub_i32(a: i32, b: i32) -> i32 {
    a.wrapping_sub(b)
}

#[unsafe(no_mangle)]
pub extern "C" fn leaf_sub_u32(a: u32, b: u32) -> u32 {
    a.wrapping_sub(b)
}

#[unsafe(no_mangle)]
pub extern "C" fn leaf_sub_u128(a: u128, b: u128) -> u128 {
    a.wrapping_sub(b)
}

#[unsafe(no_mangle)]
#[cfg_attr(negative_local_call, inline(never))]
pub extern "C" fn leaf_clz_u128(a: u128) -> u32 {
    a.leading_zeros()
}

#[unsafe(no_mangle)]
pub extern "C" fn leaf_lt_u128(a: &u128, b: &u128) -> bool {
    *a < *b
}

#[unsafe(no_mangle)]
pub extern "C" fn leaf_gt_u128(a: &u128, b: &u128) -> bool {
    *a > *b
}

#[unsafe(no_mangle)]
pub extern "C" fn leaf_ge_u128(a: &u128, b: &u128) -> bool {
    *a >= *b
}

// A same-object call isn't an unresolved external. Keep a negative control
// so the code audit cannot regress to only testing nm -u.
#[cfg(negative_local_call)]
#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn negative_calls_leaf(lo: u128) -> u32 {
    leaf_clz_u128(lo).wrapping_add(1)
}
