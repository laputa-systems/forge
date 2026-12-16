#![no_std]
#![no_main]
#![feature(f128, lang_items)]
#![allow(internal_features)]

extern crate alloc;

use alloc::boxed::Box;
use core::alloc::{GlobalAlloc, Layout};

struct Stub;

#[global_allocator]
static ALLOC: Stub = Stub;

// SAFETY: Allocation always fails, so no pointer can be returned for deallocation.
unsafe impl GlobalAlloc for Stub {
    unsafe fn alloc(&self, _: Layout) -> *mut u8 {
        core::ptr::null_mut()
    }

    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {}
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

#[lang = "eh_personality"]
extern "C" fn personality() {}

// SAFETY: This fixture is the sole definition of the linker script's entry symbol.
#[unsafe(no_mangle)]
pub extern "C" fn __multiboot_boot() -> ! {
    let n = core::hint::black_box(17_u128);
    let x = u128::MAX / n;
    let y = (x as f64) / (n as f64);
    let z = (x as f128) * (y as f128);
    let _ = Box::leak(Box::new((x, y, z)));
    loop {}
}
