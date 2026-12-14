#![no_std]
#[unsafe(no_mangle)] pub extern "C" fn cast_i8_f32(x:i8)->f32{x as f32}
#[unsafe(no_mangle)] pub extern "C" fn cast_i8_f64(x:i8)->f64{x as f64}
#[unsafe(no_mangle)] pub extern "C" fn cast_u8_f32(x:u8)->f32{x as f32}
#[unsafe(no_mangle)] pub extern "C" fn cast_u8_f64(x:u8)->f64{x as f64}
#[unsafe(no_mangle)] pub extern "C" fn cast_i16_f32(x:i16)->f32{x as f32}
#[unsafe(no_mangle)] pub extern "C" fn cast_i16_f64(x:i16)->f64{x as f64}
#[unsafe(no_mangle)] pub extern "C" fn cast_u16_f32(x:u16)->f32{x as f32}
#[unsafe(no_mangle)] pub extern "C" fn cast_u16_f64(x:u16)->f64{x as f64}
#[unsafe(no_mangle)] pub extern "C" fn cast_i32_f32(x:i32)->f32{x as f32}
#[unsafe(no_mangle)] pub extern "C" fn cast_i32_f64(x:i32)->f64{x as f64}
#[unsafe(no_mangle)] pub extern "C" fn cast_u32_f32(x:u32)->f32{x as f32}
#[unsafe(no_mangle)] pub extern "C" fn cast_u32_f64(x:u32)->f64{x as f64}
#[unsafe(no_mangle)] pub extern "C" fn cast_i64_f32(x:i64)->f32{x as f32}
#[unsafe(no_mangle)] pub extern "C" fn cast_i64_f64(x:i64)->f64{x as f64}
#[unsafe(no_mangle)] pub extern "C" fn cast_u64_f32(x:u64)->f32{x as f32}
#[unsafe(no_mangle)] pub extern "C" fn cast_u64_f64(x:u64)->f64{x as f64}
#[unsafe(no_mangle)] pub extern "C" fn cast_isize_f32(x:isize)->f32{x as f32}
#[unsafe(no_mangle)] pub extern "C" fn cast_isize_f64(x:isize)->f64{x as f64}
#[unsafe(no_mangle)] pub extern "C" fn cast_usize_f32(x:usize)->f32{x as f32}
#[unsafe(no_mangle)] pub extern "C" fn cast_usize_f64(x:usize)->f64{x as f64}
#[unsafe(no_mangle)] pub extern "C" fn cast_f32_f64(x:f32)->f64{x as f64}
#[unsafe(no_mangle)] pub extern "C" fn cast_f64_f32(x:f64)->f32{x as f32}

