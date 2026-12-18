include!(concat!(env!("OUT_DIR"), "/gen.rs"));

pub const TAG: &str = env!("FX_TAG");

#[inline(never)]
pub fn compute(n: u64) -> u64 {
    let mut acc = GEN;
    for i in 0..n {
        acc = acc.wrapping_mul(31).wrapping_add(i ^ 5);
    }
    #[cfg(feature = "extra")]
    {
        acc ^= 0xFF;
    }
    acc
}

pub fn features() -> &'static str {
    if cfg!(feature = "extra") { "extra" } else { "base" }
}

#[cfg(test)]
mod tests {
    #[test]
    fn compute_is_stable() {
        assert_eq!(super::compute(0), super::GEN ^ if cfg!(feature = "extra") { 0xFF } else { 0 });
    }
}
