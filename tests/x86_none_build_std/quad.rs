#![no_std]
#![feature(f128)]

// SAFETY: This standalone probe supplies the sole C entry point.
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let x = core::hint::black_box((1u128 << 80) + 1);
    let y = core::hint::black_box(1.5f64);
    let product = (x as f128) * (y as f128);
    let expected = 0x404f_8000_0000_0000_0000_0001_8000_0000;
    if product.to_bits() != expected {
        return 1;
    }
    let a = core::hint::black_box(-3.0f128);
    let b = core::hint::black_box(2.0f128);
    if (a + b) != -1.0 || (a - b) != -5.0 || (a / b) != -1.5 || a >= b {
        return 2;
    }
    if a as i128 != -3 || b as u128 != 2 || (-a) as f64 != 3.0 {
        return 3;
    }
    0
}
