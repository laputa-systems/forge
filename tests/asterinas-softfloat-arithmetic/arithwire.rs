#![no_std]

macro_rules! ops {
    ($t:ty,$add:ident,$sub:ident,$mul:ident,$div:ident) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $add(a: $t, b: $t) -> $t { a + b }
        #[unsafe(no_mangle)]
        pub extern "C" fn $sub(a: $t, b: $t) -> $t { a - b }
        #[unsafe(no_mangle)]
        pub extern "C" fn $mul(a: $t, b: $t) -> $t { a * b }
        #[unsafe(no_mangle)]
        pub extern "C" fn $div(a: $t, b: $t) -> $t { a / b }
    };
}
ops!(f32, add32, sub32, mul32, div32);
ops!(f64, add64, sub64, mul64, div64);
