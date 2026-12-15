use std::arch::asm;

macro_rules! conditional {
    ($instruction:literal, $taken:expr) => {{
        let result: u64;
        // SAFETY: Every branch stays within the block and initializes the output.
        unsafe {
            asm!(
                ".arch_extension hbc",
                "b 3 f",
                "2:",
                "mov {result}, #42",
                "b 4 f",
                "3:",
                "mov {result}, #1",
                "cmp xzr, xzr",
                concat!($instruction, " 2 b"),
                "4:",
                result = out(reg) result,
            );
        }
        assert_eq!(result, if $taken { 42 } else { 1 }, $instruction);
    }};
}

fn main() {
    macro_rules! pair {
        ($dotted:literal, $undotted:literal, $taken:expr) => {{
            conditional!($dotted, $taken);
            conditional!($undotted, $taken);
        }};
    }
    pair!("b.eq", "beq", true);
    pair!("b.ne", "bne", false);
    pair!("b.cs", "bcs", true);
    pair!("b.hs", "bhs", true);
    pair!("b.cc", "bcc", false);
    pair!("b.lo", "blo", false);
    pair!("b.mi", "bmi", false);
    pair!("b.pl", "bpl", true);
    pair!("b.vs", "bvs", false);
    pair!("b.vc", "bvc", true);
    pair!("b.hi", "bhi", false);
    pair!("b.ls", "bls", true);
    pair!("b.ge", "bge", true);
    pair!("b.lt", "blt", false);
    pair!("b.gt", "bgt", false);
    pair!("b.le", "ble", true);
    pair!("b.al", "bal", true);
    pair!("b.nv", "bnv", true);
    conditional!("bc.eq", true);
    conditional!("bc.ne", false);
    conditional!("bc.cs", true);
    conditional!("bc.hs", true);
    conditional!("bc.cc", false);
    conditional!("bc.lo", false);
    conditional!("bc.mi", false);
    conditional!("bc.pl", true);
    conditional!("bc.vs", false);
    conditional!("bc.vc", true);
    conditional!("bc.hi", false);
    conditional!("bc.ls", true);
    conditional!("bc.ge", true);
    conditional!("bc.lt", false);
    conditional!("bc.gt", false);
    conditional!("bc.le", true);
    conditional!("bc.al", true);
    conditional!("bc.nv", true);
    let mut result: u64;
    // SAFETY: The call stays within the block, and x30 is declared clobbered.
    unsafe {
        asm!(
            "b 3 f", "2:", "mov {result}, #42", "b 4 f", "3:", "bl 2 b", "4:",
            result = out(reg) result, out("x30") _,
        );
    }
    assert_eq!(result, 42);
    // SAFETY: Each conditional branch skips its trap and initializes the output.
    unsafe {
        asm!(
            "mov {result}, #0", "cbz {result}, #2 f", "brk #0", "2:",
            "mov {result}, #1", "cbnz {result}, 3 f", "brk #0", "3:",
            "tbz {result}, #1, 4 f", "brk #0", "4:",
            "tbnz {result}, #0, 5 f", "brk #0", "5:",
            result = out(reg) result,
        );
    }
    assert_eq!(result, 1);
    let address: u64;
    let page: u64;
    let signed: i64;
    // SAFETY: The literal is in this block, and every output is initialized.
    unsafe {
        asm!(
            "b 3 f", "2:", ".quad 12345", "3:",
            "adr {address}, 2 b", "adrp {page}, 2 b", "prfm pldl1keep, 2 b", "ldrsw {signed}, 2 b", "ldr {result}, 2 b",
            address = out(reg) address, page = out(reg) page, signed = out(reg) signed, result = out(reg) result,
        );
    }
    assert_eq!(result, 12345);
    assert_eq!(signed, 12345);
    assert_eq!(address & !4095, page);
    // SAFETY: The branch stays within the block and initializes the output.
    unsafe {
        asm!(
            "b 3 f", "0x2:", "mov {result}, #42", "b 4 f", "3:",
            "b (0b10 /* direction */ b + 0)", "4:",
            result = out(reg) result,
        );
    }
    assert_eq!(result, 42);
    println!("aarch64 spaced labels: all forms passed");
}
