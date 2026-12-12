// Large locals in disjoint scopes whose addresses escape to a call.
// With storage-based slot sharing they need about one buffer of stack,
// as with LLVM's lifetime markers; without it, one per scope.
use std::hint::black_box;

#[inline(never)]
fn fill(buf: &mut [u8; 4096], seed: u8, base: usize) -> usize {
    for (i, b) in buf.iter_mut().enumerate() {
        *b = seed.wrapping_add(i as u8);
    }
    let here = 0u8;
    let depth = base - black_box(&here as *const u8 as usize);
    black_box(buf);
    depth
}

#[inline(never)]
fn scopes(base: usize) -> (usize, u32) {
    let mut deepest = 0;
    let mut sum = 0u32;
    macro_rules! scope {
        ($seed:expr) => {{
            let mut buf = [0u8; 4096];
            deepest = deepest.max(fill(&mut buf, $seed, base));
            sum = sum.wrapping_add(buf.iter().map(|&b| b as u32).sum::<u32>());
        }};
    }
    scope!(1);
    scope!(2);
    scope!(3);
    scope!(4);
    scope!(5);
    scope!(6);
    scope!(7);
    scope!(8);
    (deepest, sum)
}

fn main() {
    let here = 0u8;
    let base = black_box(&here as *const u8 as usize);
    let (depth, sum) = scopes(base);
    // Eight buffers would take 32 KiB. Allow one buffer, the frames and
    // some slack.
    println!("{sum}");
    eprintln!("stack depth: {depth} bytes");
    assert!(depth < 12 * 1024, "the eight buffers took {depth} bytes of stack");
}
