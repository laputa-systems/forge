#![no_std]
#![feature(compiler_builtins)]
#![allow(internal_features)]
#![compiler_builtins]

// SAFETY: This isolated object supplies the only __muldf3 and is never linked.
#[unsafe(no_mangle)]
pub extern "C" fn __muldf3(a: f64, _: f64) -> f64 {
    a
}

// SAFETY: This is the sole multiply symbol in the probe.
#[unsafe(no_mangle)]
pub extern "C" fn multiply(a: f64, b: f64) -> f64 {
    a * b
}
