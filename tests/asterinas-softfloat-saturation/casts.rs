#![no_std]
#[unsafe(no_mangle)] pub extern "C" fn cast_f32_i8(x:f32)->i8{x as i8}
#[unsafe(no_mangle)] pub extern "C" fn cast_f32_u8(x:f32)->u8{x as u8}
#[unsafe(no_mangle)] pub extern "C" fn cast_f32_i16(x:f32)->i16{x as i16}
#[unsafe(no_mangle)] pub extern "C" fn cast_f32_u16(x:f32)->u16{x as u16}
#[unsafe(no_mangle)] pub extern "C" fn cast_f32_i32(x:f32)->i32{x as i32}
#[unsafe(no_mangle)] pub extern "C" fn cast_f32_u32(x:f32)->u32{x as u32}
#[unsafe(no_mangle)] pub extern "C" fn cast_f32_i64(x:f32)->i64{x as i64}
#[unsafe(no_mangle)] pub extern "C" fn cast_f32_u64(x:f32)->u64{x as u64}
#[unsafe(no_mangle)] pub extern "C" fn cast_f32_isize(x:f32)->isize{x as isize}
#[unsafe(no_mangle)] pub extern "C" fn cast_f32_usize(x:f32)->usize{x as usize}
#[unsafe(no_mangle)] pub extern "C" fn cast_f64_i8(x:f64)->i8{x as i8}
#[unsafe(no_mangle)] pub extern "C" fn cast_f64_u8(x:f64)->u8{x as u8}
#[unsafe(no_mangle)] pub extern "C" fn cast_f64_i16(x:f64)->i16{x as i16}
#[unsafe(no_mangle)] pub extern "C" fn cast_f64_u16(x:f64)->u16{x as u16}
#[unsafe(no_mangle)] pub extern "C" fn cast_f64_i32(x:f64)->i32{x as i32}
#[unsafe(no_mangle)] pub extern "C" fn cast_f64_u32(x:f64)->u32{x as u32}
#[unsafe(no_mangle)] pub extern "C" fn cast_f64_i64(x:f64)->i64{x as i64}
#[unsafe(no_mangle)] pub extern "C" fn cast_f64_u64(x:f64)->u64{x as u64}
#[unsafe(no_mangle)] pub extern "C" fn cast_f64_isize(x:f64)->isize{x as isize}
#[unsafe(no_mangle)] pub extern "C" fn cast_f64_usize(x:f64)->usize{x as usize}

