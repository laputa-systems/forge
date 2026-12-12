#![no_std]
#![feature(f128)]
#![allow(unnecessary_transmutes)]
#[unsafe(no_mangle)] pub fn to_named(q:f128)->u128 { q.to_bits() }
#[unsafe(no_mangle)] pub fn from_named(q:u128)->f128 { f128::from_bits(q) }
#[unsafe(no_mangle)] pub fn to_transmute(q:f128)->u128 { unsafe { core::mem::transmute(q) } }
#[unsafe(no_mangle)] pub fn from_transmute(q:u128)->f128 { unsafe { core::mem::transmute(q) } }
#[unsafe(no_mangle)] pub fn numeric(q:f128)->u128 { q as u128 }
