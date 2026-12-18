use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=input.txt");
    println!("cargo:rerun-if-env-changed=FX_TAG_BUILD");
    let n: u64 = fs::read_to_string("input.txt").unwrap().trim().parse().unwrap();
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("gen.rs");
    fs::write(out, format!("pub const GEN: u64 = {n};\n")).unwrap();
    let tag = env::var("FX_TAG_BUILD").unwrap_or_else(|_| "default".into());
    println!("cargo:rustc-env=FX_TAG={tag}");
}
