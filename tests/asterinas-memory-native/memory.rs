#![no_std]
#![feature(compiler_builtins)]
#![compiler_builtins]
#![no_builtins]
#![feature(core_intrinsics, linkage)]
#![allow(internal_features)]
#[macro_use]
#[path = "pinned/macros.rs"]
mod macros;
#[path = "pinned/mem/mod.rs"]
pub mod mem;
