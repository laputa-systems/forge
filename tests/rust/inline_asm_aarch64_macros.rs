std::arch::global_asm!(r#"
.macro bal
nop
.endm
.macro take a, b
.if \a != 2
.error "first argument"
.endif
.ifnc \b,b
.error "second argument"
.endif
nop
.endm
.text
.global macro_test
macro_test:
bal
take 2 b
.purgem bal
cmp xzr, xzr
b.al 2 f; brk #0
2:
ret
"#, options(raw));

unsafe extern "C" {
    fn macro_test();
}

fn main() {
    // SAFETY: The assembly function takes no arguments and returns normally.
    unsafe { macro_test(); }
    println!("aarch64 assembly macros: arguments preserved");
}
