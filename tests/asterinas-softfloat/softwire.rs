#![no_std]

#[unsafe(no_mangle)]
pub extern "C" fn soft_abs32(x: f32) -> f32 { x.abs() }

#[unsafe(no_mangle)]
pub extern "C" fn soft_abs64(x: f64) -> f64 { x.abs() }

#[unsafe(no_mangle)]
pub fn soft_rust_abs32(x: f32) -> f32 { x.abs() }

#[unsafe(no_mangle)]
pub fn soft_rust_abs64(x: f64) -> f64 { x.abs() }

#[unsafe(no_mangle)]
pub extern "C" fn soft_spill64(a: u64, b: f32, c: u64, d: f64, e: u64, f: u64, x: f64) -> f64 {
    if (a,b.to_bits(),c,d.to_bits(),e,f) == (1,0x8000_0000,3,0x3ff0_0000_0000_0000,5,6) {
        x.abs()
    } else {
        f64::from_bits(0x7ff8_0000_0000_00ee)
    }
}
