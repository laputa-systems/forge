#![no_std]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn query(leaf: u32, subleaf: u32, out: *mut u32) {
    let r = core::arch::x86_64::__cpuid_count(leaf, subleaf);
    unsafe { out.cast::<[u32; 4]>().write([r.eax, r.ebx, r.ecx, r.edx]); }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn query_other_form(leaf: u32, out: *mut u32) {
    let (eax, ebx, ecx, edx): (u32, u64, u32, u32);
    unsafe {
        core::arch::asm!(
            "xchg {tmp:r}, rbx", "cpuid", "xchg {tmp:r}, rbx",
            tmp = inout(reg) 0_u64 => ebx,
            inout("eax") leaf => eax, inout("ecx") 0_u32 => ecx, lateout("edx") edx,
            options(nostack, preserves_flags),
        );
        out.cast::<[u32; 4]>().write([eax, ebx as u32, ecx, edx]);
    }
}
// Emit but do not execute. These require an OS-managed process/guest.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fsgsbase_asm_encoding() -> u64 {
    let (fs, gs): (u64, u64);
    unsafe {
        core::arch::asm!("rdfsbase {fs}", "rdgsbase {gs}", "wrfsbase {fs}", "wrgsbase {gs}",
            fs = out(reg) fs, gs = out(reg) gs, options(nostack, preserves_flags));
    }
    fs ^ gs
}
