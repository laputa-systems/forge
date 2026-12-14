#![no_std]
macro_rules! ops {($t:ty,$min:ident,$max:ident,$sign:ident)=>{
#[unsafe(no_mangle)] pub extern "C" fn $min(a:$t,b:$t)->$t{a.min(b)}
#[unsafe(no_mangle)] pub extern "C" fn $max(a:$t,b:$t)->$t{a.max(b)}
#[unsafe(no_mangle)] pub extern "C" fn $sign(a:$t,b:$t)->$t{a.copysign(b)}
}}
ops!(f32,min32,max32,sign32);
ops!(f64,min64,max64,sign64);
