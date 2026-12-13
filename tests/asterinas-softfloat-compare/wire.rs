#![no_std]
macro_rules! cmp {
    ($name:ident, $ty:ty) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $name(a: $ty, b: $ty) -> u32 {
            let uno = a.is_nan() || b.is_nan();
            u32::from(a == b)
                | (u32::from(a != b) << 1)
                | (u32::from(a < b) << 2)
                | (u32::from(a <= b) << 3)
                | (u32::from(a > b) << 4)
                | (u32::from(a >= b) << 5)
                | (u32::from(!uno) << 6)
                | (u32::from(uno) << 7)
        }
    };
}
cmp!(cmp32, f32);
cmp!(cmp64, f64);

