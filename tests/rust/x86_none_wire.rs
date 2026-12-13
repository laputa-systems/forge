// A small freestanding crate for tests/run_x86_none.sh (FRG-3): integer
// arithmetic, a loop over memory, a static, a call and a branch, with no
// floating point and no hosted runtime.
#![no_std]

static TABLE: [u32; 8] = [3, 1, 4, 1, 5, 9, 2, 6];

#[unsafe(no_mangle)]
pub extern "C" fn none_sum(p: *const u64, n: usize) -> u64 {
    let mut acc = 0u64;
    let mut i = 0;
    while i < n {
        acc = acc.wrapping_mul(31).wrapping_add(unsafe { p.add(i).read() });
        i += 1;
    }
    acc
}

#[unsafe(no_mangle)]
pub extern "C" fn none_table(i: usize) -> u32 {
    unsafe { *TABLE.as_ptr().add(i & 7) }.wrapping_shl(i as u32 & 31) ^ none_collatz((i as u64).wrapping_add(1))
}

#[unsafe(no_mangle)]
pub extern "C" fn none_collatz(mut x: u64) -> u32 {
    let mut steps = 0u32;
    while x != 1 && steps < 1000 {
        x = if x & 1 == 0 { x >> 1 } else { x.wrapping_mul(3).wrapping_add(1) };
        steps += 1;
    }
    steps
}

#[unsafe(no_mangle)]
pub extern "C" fn none_copy(d: *mut u64, s: *const u64) {
    unsafe {
        let (a, b) = (s.read(), s.add(1).read());
        d.write(b);
        d.add(1).write(a);
    }
}
