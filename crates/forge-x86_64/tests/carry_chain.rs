//! Multiword addition and subtraction: the limbs of a chain pass the carry
//! in the flags where they can and in a register where they cannot.
//!
//! The shape of the code is checked everywhere. Random chains also run on
//! x86-64 Linux, against a model of the IR they were generated from.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use forge_codegen::{CompiledFunction, Triple};

/// The x86-64-v3 features rustc sets for `-C target-cpu=x86-64-v3`.
const V3: &str = "avx,avx2,bmi1,bmi2,f16c,fma,lzcnt,movbe,xsave";
const TARGETS: [&str; 2] = ["", V3];

fn compile_with(ir: &str, features: &str) -> CompiledFunction {
    let with = if features.is_empty() { ir.to_string() } else { ir.replacen(" export {", &format!(" export target_features \"{features}\" {{"), 1) };
    if !features.is_empty() {
        assert!(with != ir, "no export marker in IR:\n{ir}");
    }
    let module = forge_ir::parse::parse_module(&with).unwrap_or_else(|e| panic!("{e}\n{with}"));
    forge_ir::verify::verify_module(&module).unwrap_or_else(|e| panic!("{e}\n{with}"));
    let (_, body) = module.defined_funcs().next().unwrap();
    let isa = forge_x86_64::isa(Triple::parse("x86_64-unknown-linux-gnu").unwrap());
    let f = isa.compile_function(&module.decls, body, &mut Default::default()).unwrap_or_else(|e| panic!("{e:?}\n{with}"));
    assert!(f.relocs.is_empty());
    f
}

/// Instructions `[rex.w] op reg, reg` for an opcode.
fn alu(f: &CompiledFunction, opcode: u8) -> usize {
    f.code.windows(3).filter(|w| w[0] & 0xf8 == 0x48 && w[1] == opcode && w[2] >= 0xc0).count()
}
/// `adc r64, 0`.
fn adc_zero(f: &CompiledFunction) -> usize {
    f.code.windows(4).filter(|w| w[0] & 0xf8 == 0x48 && w[1] == 0x83 && w[2] & 0xf8 == 0xd0 && w[3] == 0).count()
}
fn setb(f: &CompiledFunction) -> usize {
    f.code.windows(2).filter(|w| *w == [0x0f, 0x92]).count()
}
/// `add r8, -1`: CF reloaded from a register.
fn reloads(f: &CompiledFunction) -> usize {
    f.code.windows(3).filter(|w| w[0] == 0x80 && w[1] & 0xf8 == 0xc0 && w[2] == 0xff).count()
        + f.code.windows(2).filter(|w| *w == [0x04, 0xff]).count()
}

/// Four limbs of `op`, the carry added after (`sum_first`) or before the
/// other limb, with `between` after each limb.
fn four_limbs_with(op: &str, sum_first: bool, stored: bool, between: &str, features: &str) -> CompiledFunction {
    let mut ir = String::from("func @f(i64, i64, i64) -> i8 export {\nblock0(p: i64, q: i64, r: i64):\n");
    for i in 0..4 {
        writeln!(ir, " a{i} = load.i64 notrap p+{0}\n b{i} = load.i64 notrap q+{0}", 8 * i).unwrap();
        if i == 0 {
            writeln!(ir, " s0, c0 = {op} a0, b0").unwrap();
        } else {
            let k = i - 1;
            writeln!(ir, " k{i} = uext.i64 c{k}").unwrap();
            let (x, y) = if sum_first { ("b", "k") } else { ("k", "b") };
            writeln!(ir, " t{i}, u{i} = {op} a{i}, {x}{i}\n s{i}, v{i} = {op} t{i}, {y}{i}\n").unwrap();
        }
        if stored {
            writeln!(ir, " store notrap s{i}, r+{}", 8 * i).unwrap();
        }
        if i > 0 {
            writeln!(ir, " c{i} = bor u{i}, v{i}").unwrap();
        }
        ir += &between.replace('#', &i.to_string());
    }
    compile_with(&(ir + " return c3\n}\n"), features)
}

#[test]
fn limbs_pass_the_carry_in_the_flags() {
    for features in TARGETS {
        for (op, opcode) in [("uadd_overflow", 0x11), ("usub_overflow", 0x19)] {
            for sum_first in [true, false] {
                for stored in [true, false] {
                    let f = four_limbs_with(op, sum_first, stored, "", features);
                    assert_eq!((alu(&f, opcode), setb(&f), reloads(&f)), (3, 1, 0), "{features} {op} {sum_first} {stored}: {:02x?}", f.code);
                }
            }
        }
    }
}

#[test]
fn a_carry_lost_from_the_flags_is_reloaded() {
    for features in TARGETS {
        let f = four_limbs_with("uadd_overflow", true, true, " m# = imul s#, a#\n store notrap m#, r+32\n", features);
        assert_eq!((alu(&f, 0x11), setb(&f), reloads(&f)), (3, 4, 3), "{features}: {:02x?}", f.code);
    }
}

#[test]
fn a_carry_with_another_use_is_also_stored() {
    for features in TARGETS {
        let f = four_limbs_with("uadd_overflow", true, true, " store notrap c#, r+32\n", features);
        assert_eq!((alu(&f, 0x11), setb(&f), reloads(&f)), (3, 4, 0), "{features}: {:02x?}", f.code);
    }
}

#[test]
fn a_value_that_may_exceed_one_is_not_a_carry() {
    for features in TARGETS {
        let f = compile_with(
            "func @f(i64, i64, i8) -> i64 export {\nblock0(a: i64, b: i64, c: i8):\n t, u = uadd_overflow a, b\n k = uext.i64 c\n \
             s, v = uadd_overflow t, k\n w = bor u, v\n x = uext.i64 w\n r = iadd s, x\n return r\n}\n",
            features,
        );
        assert_eq!((alu(&f, 0x11), adc_zero(&f)), (0, 1), "{features}: {:02x?}", f.code);
    }
}

#[test]
fn an_end_around_sum_adds_each_carry_with_the_next_word() {
    for features in TARGETS {
        let mut ir = String::from("func @f(i64, i64) -> i64 export {\nblock0(p: i64, t0: i64):\n");
        for i in 0..4 {
            writeln!(ir, " x{i} = load.i64 notrap p+{}\n s{i}, c{i} = uadd_overflow t{i}, x{i}\n k{i} = uext.i64 c{i}\n t{} = iadd s{i}, k{i}", 8 * i, i + 1).unwrap();
        }
        let f = compile_with(&(ir + " return t4\n}\n"), features);
        assert_eq!((alu(&f, 0x01), alu(&f, 0x11), adc_zero(&f), setb(&f), reloads(&f)), (1, 3, 1, 0, 0), "{features}: {:02x?}", f.code);

        let body = compile_with(
            "func @f(i64, i64) -> i64 export {\nblock0(p: i64, n: i64):\n z = iconst.i64 0\n jump block1(z, p, n)\n\
             block1(s: i64, q: i64, i: i64):\n x = load.i64 notrap q\n t, c = uadd_overflow s, x\n eight = iconst.i64 8\n q2 = iadd q, eight\n \
             k = uext.i64 c\n s2 = iadd t, k\n one = iconst.i64 1\n i2 = isub i, one\n done = icmp eq i2, z\n brif done, block2, block3\n\
             block3:\n jump block1(s2, q2, i2)\nblock2:\n return s2\n}\n",
            features,
        );
        assert_eq!((adc_zero(&body), setb(&body), reloads(&body)), (1, 0, 0), "{features}: {:02x?}", body.code);
    }
}

#[test]
fn spills_between_limbs_keep_the_carry_in_the_flags() {
    for features in TARGETS {
        let f = four_limbs_with("uadd_overflow", true, true, " m# = load.i64 notrap p+64\n store notrap m#, r+64\n", features);
        assert_eq!((alu(&f, 0x11), setb(&f), reloads(&f)), (3, 1, 0), "{features}: {:02x?}", f.code);

        let mut ir = String::from("func @f(i64, i64, i64) -> i64 export {\nblock0(p: i64, q: i64, r: i64):\n");
        for i in 0..4 {
            writeln!(ir, " a{i} = load.i64 notrap p+{0}\n b{i} = load.i64 notrap q+{0}", 8 * i).unwrap();
        }
        for k in 0..12 {
            writeln!(ir, " e{k} = imul a0, a{}", k % 4).unwrap();
        }
        writeln!(ir, " s0, c0 = uadd_overflow a0, b0").unwrap();
        for i in 1..4 {
            let k = i - 1;
            writeln!(ir, " k{i} = uext.i64 c{k}\n t{i}, u{i} = uadd_overflow a{i}, k{i}\n s{i}, v{i} = uadd_overflow t{i}, b{i}\n c{i} = bor u{i}, v{i}").unwrap();
        }
        ir += " r0 = iadd s0, s1\n r1 = iadd s2, s3\n r2 = iadd r0, r1\n";
        for k in 0..12 {
            writeln!(ir, " acc{k} = iadd r2, e{k}").unwrap();
        }
        ir += " z0 = iadd acc0, acc1\n";
        for k in 2..12 {
            writeln!(ir, " z{} = iadd z{}, acc{k}", k - 1, k - 2).unwrap();
        }
        ir += " return z10\n}\n";
        let f = compile_with(&ir, features);
        assert_eq!((alu(&f, 0x11), reloads(&f)), (3, 0), "{features}: {:02x?}", f.code);
    }
}

#[test]
fn spills_between_limbs_do_not_change_the_result() {
    let ir = "func @f(i64, i64) -> i64 export {\nblock0(p: i64, q: i64):\n \
        a0 = load.i64 notrap p+0\n b0 = load.i64 notrap p+32\n a1 = load.i64 notrap p+8\n b1 = load.i64 notrap p+40\n \
        a2 = load.i64 notrap p+16\n b2 = load.i64 notrap p+48\n a3 = load.i64 notrap p+24\n b3 = load.i64 notrap p+56\n \
        s0, c0 = uadd_overflow a0, b0\n store notrap s0, q+0\n \
        k1 = uext.i64 c0\n t1, u1 = uadd_overflow a1, k1\n s1, v1 = uadd_overflow t1, b1\n c1 = bor u1, v1\n store notrap s1, q+8\n \
        k2 = uext.i64 c1\n t2, u2 = uadd_overflow a2, k2\n s2, v2 = uadd_overflow t2, b2\n c2 = bor u2, v2\n store notrap s2, q+16\n \
        k3 = uext.i64 c2\n t3, u3 = uadd_overflow a3, k3\n s3, v3 = uadd_overflow t3, b3\n c3 = bor u3, v3\n store notrap s3, q+24\n store notrap c3, q+32\n ret = uext.i64 c3\n return ret\n}\n";
    // Values that wrap alternately across all four limbs.
    let input: [u64; INPUTS] = [
        u64::MAX, 1, u64::MAX - 1, 0x8000_0000_8000_0000,
        2, u64::MAX, 7, 0x8000_0000_0000_0000,
    ];
    let mut want = [0u64; OUTPUTS];
    let mut carry = 0u128;
    for i in 0..4 {
        let exact = input[i] as u128 + input[4 + i] as u128 + carry;
        want[i] = exact as u64;
        carry = exact >> 64;
    }
    want[4] = carry as u64;
    for features in TARGETS {
        let f = compile_with(ir, features);
        run(&format!("spills-{}", if features.is_empty() { "base" } else { "v3" }), &[(f, vec![(input, want)])]);
    }
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
}

/// Operands index the values and the carries defined so far.
#[derive(Clone, Copy)]
enum Step {
    Pair { sub: bool, a: usize, b: usize },
    Limb { sub: bool, swap: bool, sum_first: bool, join: &'static str, a: usize, b: usize, carry: usize },
    High { sub: bool, a: usize, b: Option<usize>, carry: usize },
    EndAround { sub: bool, a: usize, b: usize },
    Mul { a: usize, b: usize },
    Shift { a: usize },
    Constant { value: u64 },
    Widen { carry: usize },
    Less { a: usize, b: usize },
    Join { c: usize, d: usize },
    StoreValue { a: usize },
    StoreCarry { c: usize },
}

const INPUTS: usize = 8;
const OUTPUTS: usize = 64;

struct Program {
    bits: u32,
    /// Steps before the loop and in it; the loop carries the last value and
    /// the last carry of the part before it.
    parts: [Vec<Step>; 2],
    trips: u64,
}

impl Program {
    fn random(r: &mut Rng) -> Program {
        let mut stores = 0;
        let (mut values, mut carries) = (INPUTS, 0);
        let mut part = |r: &mut Rng, count: usize| {
            let mut steps = Vec::new();
            for _ in 0..count {
                // Mostly recent operands, so that chains form.
                let recent = |r: &mut Rng, n: usize| if r.below(3) == 0 { r.below(n) } else { n - 1 - r.below(n.min(3)) };
                let (a, b) = (recent(r, values), r.below(values));
                let sub = r.below(3) == 0;
                let step = match r.below(16) {
                    _ if carries == 0 => Step::Pair { sub, a, b },
                    0 | 1 => Step::Pair { sub, a, b },
                    2..=6 => Step::Limb { sub, swap: r.below(2) == 0, sum_first: r.below(3) != 0, join: ["bor", "bxor"][r.below(2)], a: r.below(values), b, carry: carries - 1 - r.below(carries.min(2)) },
                    7 => Step::High { sub, a, b: (r.below(2) == 0).then_some(b), carry: recent(r, carries) },
                    8 | 9 => Step::EndAround { sub, a, b },
                    10 => Step::Mul { a, b },
                    11 => [Step::Shift { a }, Step::Constant { value: [0, 1, u64::MAX, 0x7fff_ffff, 0x1234_5678_9abc_def0][r.below(5)] }][r.below(2)],
                    12 => Step::Widen { carry: recent(r, carries) },
                    13 => [Step::Less { a, b }, Step::Join { c: r.below(carries), d: recent(r, carries) }][r.below(2)],
                    14 if stores < OUTPUTS - 2 => Step::StoreCarry { c: recent(r, carries) },
                    _ if stores < OUTPUTS - 2 => Step::StoreValue { a },
                    _ => Step::Mul { a, b },
                };
                match step {
                    Step::StoreValue { .. } | Step::StoreCarry { .. } => stores += 1,
                    Step::Pair { .. } | Step::Limb { .. } => {
                        values += 1;
                        carries += 1;
                    }
                    Step::Less { .. } | Step::Join { .. } => carries += 1,
                    _ => values += 1,
                }
                steps.push(step);
            }
            values += 1;
            carries += 1;
            steps
        };
        let before = 1 + r.below(12);
        let inside = 1 + r.below(24);
        let parts = [part(r, before), part(r, inside)];
        Program { bits: [64, 64, 32][r.below(3)], parts, trips: 1 + r.below(4) as u64 }
    }

    fn ir(&self) -> String {
        let ty = format!("i{}", self.bits);
        let mut ir = String::from("func @f(i64, i64) -> i64 export {\nblock0(p: i64, q: i64):\n");
        for i in 0..INPUTS {
            writeln!(ir, " v{i} = load.{ty} notrap p+{}", 8 * i).unwrap();
        }
        let (mut v, mut c, mut out, mut t) = (INPUTS, 0, 0, 0);
        for (k, steps) in self.parts.iter().enumerate() {
            for &step in steps {
                t += 1;
                let name = |sub| if sub { "usub_overflow" } else { "uadd_overflow" };
                let plain = |sub| if sub { "isub" } else { "iadd" };
                let (mut value, mut carry) = (true, false);
                match step {
                    Step::Pair { sub, a, b } => {
                        carry = true;
                        writeln!(ir, " v{v}, c{c} = {} v{a}, v{b}", name(sub))
                    }
                    Step::Limb { sub, swap, sum_first, join, a, b, carry: k } => {
                        carry = true;
                        let op = name(sub);
                        let pair = |x: String, y: String| if swap && !sub { format!("{y}, {x}") } else { format!("{x}, {y}") };
                        let (first, second) = if sum_first { (format!("v{b}"), format!("k{t}")) } else { (format!("k{t}"), format!("v{b}")) };
                        let carries = if swap { format!("e{t}, d{t}") } else { format!("d{t}, e{t}") };
                        writeln!(
                            ir,
                            " k{t} = uext.{ty} c{k}\n s{t}, d{t} = {op} {}\n v{v}, e{t} = {op} {}\n c{c} = {join} {carries}",
                            pair(format!("v{a}"), first),
                            pair(format!("s{t}"), second)
                        )
                    }
                    Step::High { sub, a, b, carry: k } => {
                        let op = plain(sub);
                        let base = match b {
                            Some(b) => {
                                writeln!(ir, " h{t} = {op} v{a}, v{b}").unwrap();
                                format!("h{t}")
                            }
                            None => format!("v{a}"),
                        };
                        writeln!(ir, " k{t} = uext.{ty} c{k}\n v{v} = {op} {base}, k{t}")
                    }
                    Step::EndAround { sub, a, b } => {
                        writeln!(ir, " s{t}, d{t} = {} v{a}, v{b}\n k{t} = uext.{ty} d{t}\n v{v} = {} s{t}, k{t}", name(sub), plain(sub))
                    }
                    Step::Mul { a, b } => writeln!(ir, " v{v} = imul v{a}, v{b}"),
                    Step::Shift { a } => writeln!(ir, " n{t} = iconst.{ty} 7\n v{v} = ushr v{a}, n{t}"),
                    Step::Constant { value } => writeln!(ir, " v{v} = iconst.{ty} {}", if self.bits == 32 { i64::from(value as i32) } else { value as i64 }),
                    Step::Widen { carry: k } => writeln!(ir, " v{v} = uext.{ty} c{k}"),
                    Step::Less { a, b } => {
                        (value, carry) = (false, true);
                        writeln!(ir, " c{c} = icmp ult v{a}, v{b}")
                    }
                    Step::Join { c: x, d: y } => {
                        (value, carry) = (false, true);
                        writeln!(ir, " c{c} = band c{x}, c{y}")
                    }
                    Step::StoreValue { a } => {
                        value = false;
                        out += 1;
                        writeln!(ir, " store notrap v{a}, q+{}", 8 * (out - 1))
                    }
                    Step::StoreCarry { c: x } => {
                        value = false;
                        out += 1;
                        writeln!(ir, " store notrap c{x}, q+{}", 8 * (out - 1))
                    }
                }
                .unwrap();
                v += usize::from(value);
                c += usize::from(carry);
            }
            if k == 0 {
                writeln!(ir, " i0 = iconst.i64 {}\n jump block1(i0, v{}, c{})\nblock1(i: i64, v{v}: {ty}, c{c}: i8):", self.trips, v - 1, c - 1).unwrap();
            } else {
                writeln!(
                    ir,
                    " one = iconst.i64 1\n i2 = isub i, one\n zero = iconst.i64 0\n more = icmp ne i2, zero\n brif more, block2, block3\n\
                     block2:\n jump block1(i2, v{0}, c{1})\nblock3:\n store notrap v{0}, q+{2}\n store notrap c{1}, q+{3}\n return zero\n}}",
                    v - 1,
                    c - 1,
                    8 * (OUTPUTS - 2),
                    8 * (OUTPUTS - 1)
                )
                .unwrap();
            }
            v += 1;
            c += 1;
        }
        ir
    }

    /// What the program leaves in the output buffer, which starts zeroed.
    fn eval(&self, input: &[u64; INPUTS]) -> [u64; OUTPUTS] {
        let mask = u64::MAX >> (64 - self.bits);
        let mut memory = [0u64; OUTPUTS];
        let mut v: Vec<u64> = input.iter().map(|x| x & mask).collect();
        let mut c: Vec<u64> = Vec::new();
        let apply = |sub: bool, a: u64, b: u64, k: u64| -> (u64, u64) {
            let (a, b, k) = (a as i128, b as i128, k as i128);
            let exact = if sub { a - b - k } else { a + b + k };
            (exact as u64 & mask, u64::from(exact < 0 || exact > mask as i128))
        };
        let mut run = |steps: &[Step], v: &mut Vec<u64>, c: &mut Vec<u64>, mut out: usize| {
            for &step in steps {
                match step {
                    Step::Pair { sub, a, b } => {
                        let (s, k) = apply(sub, v[a], v[b], 0);
                        v.push(s);
                        c.push(k);
                    }
                    Step::Limb { sub, a, b, carry, .. } => {
                        let (s, k) = apply(sub, v[a], v[b], c[carry]);
                        v.push(s);
                        c.push(k);
                    }
                    Step::High { sub, a, b, carry } => v.push(apply(sub, v[a], b.map_or(0, |b| v[b]), c[carry]).0),
                    Step::EndAround { sub, a, b } => {
                        let (s, k) = apply(sub, v[a], v[b], 0);
                        v.push(apply(sub, s, 0, k).0);
                    }
                    Step::Mul { a, b } => v.push(v[a].wrapping_mul(v[b]) & mask),
                    Step::Shift { a } => v.push(v[a] >> 7),
                    Step::Constant { value } => v.push(value & mask),
                    Step::Widen { carry } => v.push(c[carry]),
                    Step::Less { a, b } => c.push(u64::from(v[a] < v[b])),
                    Step::Join { c: x, d: y } => c.push(c[x] & c[y]),
                    Step::StoreValue { a } => {
                        memory[out] = v[a];
                        out += 1;
                    }
                    Step::StoreCarry { c: x } => {
                        memory[out] = c[x];
                        out += 1;
                    }
                }
            }
            out
        };
        let out = run(&self.parts[0], &mut v, &mut c, 0);
        let mut carried = (*v.last().unwrap(), *c.last().unwrap());
        let (nv, nc) = (v.len(), c.len());
        for _ in 0..self.trips {
            v.truncate(nv);
            c.truncate(nc);
            v.push(carried.0);
            c.push(carried.1);
            run(&self.parts[1], &mut v, &mut c, out);
            carried = (*v.last().unwrap(), *c.last().unwrap());
        }
        memory[OUTPUTS - 2] = carried.0;
        memory[OUTPUTS - 1] = carried.1;
        memory
    }
}

type Case = ([u64; INPUTS], [u64; OUTPUTS]);

/// Runs `(code, input, output)` cases in one program. Skipped without a C
/// compiler for the target or a way to run its programs.
fn run(name: &str, cases: &[(CompiledFunction, Vec<Case>)]) {
    let list = |words: &[u64]| words.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    let mut asm = String::from(".text\n");
    let mut table = String::from(".data\n.globl table\n.p2align 4\ntable:\n");
    for (i, (f, runs)) in cases.iter().enumerate() {
        let bytes: Vec<_> = f.code.iter().map(u8::to_string).collect();
        writeln!(asm, ".p2align 4\nf{i}: .byte {}", bytes.join(",")).unwrap();
        for (input, want) in runs {
            writeln!(table, ".quad f{i}, {i}, {}, {}", list(input), list(want)).unwrap();
        }
    }
    writeln!(table, ".quad 0").unwrap();
    let main = format!(
        "#include <stdio.h>\n#include <string.h>\n#include <stdint.h>\n\
         struct run {{ uint64_t (*f)(uint64_t, uint64_t); uint64_t id, in[{INPUTS}], want[{OUTPUTS}]; }};\nextern struct run table[];\n\
         int main(void) {{ for (struct run *r = table; r->f; r++) {{ uint64_t out[{OUTPUTS}]; memset(out, 0, sizeof out);\n\
         r->f((uint64_t)r->in, (uint64_t)out);\n\
         for (int k = 0; k < {OUTPUTS}; k++) if (out[k] != r->want[k]) {{ \
         printf(\"program %llu word %d: %llx, not %llx\\n\", (long long)r->id, k, (long long)out[k], (long long)r->want[k]); return 1; }} }}\n\
         puts(\"ok\"); return 0; }}\n"
    );
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let [s, c, exe] = ["s", "c", "exe"].map(|e| dir.join(format!("x64-carry-{name}.{e}")));
    std::fs::write(&s, asm + &table).unwrap();
    std::fs::write(&c, main).unwrap();
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return;
    }
    let built = Command::new("cc").arg("-w").arg(&s).arg(&c).arg("-o").arg(&exe).output();
    if built.is_ok_and(|b| b.status.success())
        && let Ok(out) = Command::new(&exe).output()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && text == "ok\n", "{}\n{text}", out.status);
    } else {
        eprintln!("x86-64 programs do not run here: {name} only compiled");
    }
    for f in [s, c, exe] {
        let _ = std::fs::remove_file(f);
    }
}

fn random_chains(seed: u64, count: usize, features: &str, name: &str) {
    let mut r = Rng(seed);
    let mut cases = Vec::new();
    for _ in 0..count {
        let program = Program::random(&mut r);
        let f = compile_with(&program.ir(), features);
        let runs = (0..6)
            .map(|_| {
                let input: [u64; INPUTS] = std::array::from_fn(|_| match r.below(6) {
                    0 => 0,
                    1 => u64::MAX,
                    2 => 1,
                    3 => 0x8000_0000_8000_0000,
                    4 => u64::MAX - 1,
                    _ => {
                        r.below(2);
                        r.0
                    }
                });
                (input, program.eval(&input))
            })
            .collect();
        cases.push((f, runs));
    }
    run(name, &cases);
}

#[test]
fn random_chains_match_their_model() {
    random_chains(0x9e37_79b9_7f4a_7c15, 2000, "", "random");
}

#[test]
fn random_chains_match_their_model_on_x86_64_v3() {
    random_chains(0xd1b5_4a32_d192_ed03, 1000, V3, "random-v3");
}
