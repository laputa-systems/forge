use std::{env, fs, path::PathBuf};

fn main() {
    let text = fs::read_to_string("input.txt").unwrap();
    let n: u32 = text.trim().parse().unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("generated.rs");
    fs::write(out, format!("const GENERATED: u32 = {};\n", n + leaf::N)).unwrap();
    println!("cargo:rerun-if-changed=input.txt");
}
