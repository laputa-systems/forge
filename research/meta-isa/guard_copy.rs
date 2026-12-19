//! Native page-end and overlap test for small_copy's inline copy expansion.
//! Build with the Forge plugin at opt-level 3 and run on Linux x86-64.
//!
//!   rustc +nightly-2026-11-13 --edition=2024 --target x86_64-unknown-linux-musl \
//!     -Copt-level=3 -Cpanic=abort -Cdebuginfo=0 \
//!     -Zcodegen-backend=$PWD/.work/r1/plugin/release/librustc_codegen_forge.so \
//!     research/meta-isa/guard_copy.rs -o .work/r1/guard_copy
//!   .work/r1/guard_copy
use std::ffi::c_void;
use std::hint::black_box;
use std::ptr;

const PROT_NONE: i32 = 0;
const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_PRIVATE: i32 = 2;
const MAP_ANONYMOUS: i32 = 0x20;
const PAGE: usize = 4096;

unsafe extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
}

#[derive(Clone, Copy)]
struct Mapping {
    base: *mut u8,
    data: *mut u8,
    data_end: *mut u8,
    len: usize,
}

fn map(guard_before: bool) -> Mapping {
    unsafe {
        let base = mmap(ptr::null_mut(), 2 * PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        assert_ne!(base, usize::MAX as *mut c_void, "mmap failed");
        let base = base as *mut u8;
        let (data, data_end) = if guard_before {
            assert_eq!(mprotect(base as *mut c_void, PAGE, PROT_NONE), 0);
            (base.add(PAGE), base.add(2 * PAGE))
        } else {
            assert_eq!(mprotect(base.add(PAGE) as *mut c_void, PAGE, PROT_NONE), 0);
            (base, base.add(PAGE))
        };
        Mapping { base, data, data_end, len: 2 * PAGE }
    }
}

fn unmap(m: Mapping) {
    unsafe { assert_eq!(munmap(m.base as *mut c_void, m.len), 0) };
}

#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guard_copy(dst: *mut u8, src: *const u8, n: usize) {
    unsafe {
        let d = std::slice::from_raw_parts_mut(dst, n);
        let s = std::slice::from_raw_parts(src, n);
        d.copy_from_slice(s);
    }
}

#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guard_move(dst: *mut u8, src: *const u8, n: usize) {
    unsafe { ptr::copy(src, dst, n) };
}

fn pat(x: usize, n: usize) -> u8 {
    let mut v = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (n as u64).wrapping_mul(0xd1b5_4a32_d192_ed03);
    v ^= v >> 29;
    (v >> 13) as u8
}

fn main() {
    let copy: unsafe extern "C" fn(*mut u8, *const u8, usize) = black_box(guard_copy);
    let mov: unsafe extern "C" fn(*mut u8, *const u8, usize) = black_box(guard_move);
    let mut cases = 0u64;

    // Page ends: ranges end at a following guard page or start at a preceding
    // guard page, for both source and destination, lengths 0..=33.
    let src_end = map(false);
    let src_start = map(true);
    let dst_end = map(false);
    let dst_start = map(true);
    let placements = [
        (src_end, true, dst_end, true, "end/end"),
        (src_start, false, dst_start, false, "start/start"),
        (src_end, true, dst_start, false, "end/start"),
        (src_start, false, dst_end, true, "start/end"),
    ];
    for n in 0..=33usize {
        for &(sm, src_end_side, dm, dst_end_side, name) in &placements {
            unsafe {
                let s = if src_end_side { sm.data_end.sub(n) } else { sm.data };
                let d = if dst_end_side { dm.data_end.sub(n) } else { dm.data };
                if n > 0 {
                    for i in 0..n {
                        *s.add(i) = pat(i, n);
                        *d.add(i) = 0xa5;
                    }
                }
                copy(black_box(d), black_box(s), black_box(n));
                for i in 0..n {
                    assert_eq!(*d.add(i), pat(i, n), "copy {name} n={n} i={i}");
                }
            }
            cases += 1;
        }
    }
    unmap(src_end);
    unmap(src_start);
    unmap(dst_end);
    unmap(dst_start);

    // Overlap: source and destination in one guarded page, every displacement
    // around the source range, lengths 0..=33. Bytes outside the destination
    // range must stay unchanged, and copies must read the original source
    // even when destination overlaps it.
    let base = unsafe {
        let p = mmap(ptr::null_mut(), 3 * PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        assert_ne!(p, usize::MAX as *mut c_void, "mmap overlap failed");
        assert_eq!(mprotect(p, PAGE, PROT_NONE), 0);
        assert_eq!(mprotect((p as *mut u8).add(2 * PAGE) as *mut c_void, PAGE, PROT_NONE), 0);
        p as *mut u8
    };
    let page = unsafe { base.add(PAGE) };
    let center = 2048usize;
    let lo = center - 160;
    let hi = center + 160;
    for n in 0..=33usize {
        let mut deltas: Vec<isize> = vec![-100, -31, -3, -2, -1, 1, 2, 3, 31, 100];
        if n > 0 {
            for d in [-(n as isize), -((n as isize) - 1), (n as isize) - 1, n as isize] {
                if !deltas.contains(&d) {
                    deltas.push(d);
                }
            }
        }
        for &delta in &deltas {
            let before: Vec<u8> = (lo..hi).map(|i| pat(i, n)).collect();
            unsafe {
                for i in lo..hi {
                    *page.add(i) = pat(i, n);
                }
                let s = page.add(center);
                let d = page.add((center as isize + delta) as usize);
                mov(black_box(d), black_box(s), black_box(n));
                for i in 0..n {
                    let got = *d.add(i);
                    assert_eq!(got, before[center + i - lo], "move n={n} delta={delta} i={i}");
                }
                for i in lo..hi {
                    let inside = i >= ((center as isize + delta) as usize) && i < ((center as isize + delta) as usize + n);
                    if !inside {
                        assert_eq!(*page.add(i), before[i - lo], "clobber n={n} delta={delta} i={i}");
                    }
                }
            }
            cases += 1;
        }
    }
    let data_end = unsafe { page.add(PAGE) };
    unmap(Mapping { base, data: page, data_end, len: 3 * PAGE });

    // Overlap at the end guard page: source and destination both end at or
    // before the guard, so any over-read or over-write crosses PROT_NONE.
    let guard = map(false);
    for n in 0..=33usize {
        for delta in [-31isize, -2, -1, 0, 1, 2, 31] {
            if delta > 0 {
                continue; // destination would cross the guard
            }
            let s_off = (guard.data_end as usize - (guard.data as usize)) - n;
            let d_off = (s_off as isize + delta) as usize;
            unsafe {
                for i in 0..n {
                    *guard.data.add(d_off + i) = 0x5a;
                }
                for i in 0..n {
                    *guard.data.add(s_off + i) = pat(i + 1000, n);
                }
                guard_move(black_box(guard.data.add(d_off)), black_box(guard.data.add(s_off)), black_box(n));
                for i in 0..n {
                    assert_eq!(*guard.data.add(d_off + i), pat(i + 1000, n), "guard move n={n} delta={delta} i={i}");
                }
            }
            cases += 1;
        }
    }
    unmap(guard);

    println!("guard_copy: {cases} cases passed");
}
