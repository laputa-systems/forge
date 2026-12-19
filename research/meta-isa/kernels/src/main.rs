use std::arch::asm;
use std::arch::x86_64::*;
use std::hint::black_box;

use chacha20::cipher::{KeyIvInit, StreamCipher};
use id_alloc::IdAlloc;

#[allow(dead_code, unused_attributes)]
#[path = "../../../../.work/src/asterinas/ostd/libs/id-alloc/src/lib.rs"]
mod id_alloc;

use sha2::Digest;

fn bytes(count: usize, seed: u64) -> Vec<u8> {
    let mut state = seed;
    (0..count)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

fn words(count: usize, seed: u64) -> Vec<u64> {
    bytes(count * 8, seed).chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect()
}

fn text(count: usize) -> Vec<u8> {
    bytes(count, 7).iter().map(|b| b'a' + b % 26).collect()
}

type Limbs = [u64; 4];

fn limbs(seed: u64) -> Vec<Limbs> {
    words(1024, seed).chunks_exact(4).map(|c| c.try_into().unwrap()).collect()
}

#[inline(never)]
fn add256(a: &Limbs, b: &Limbs, out: &mut Limbs) -> bool {
    let mut carry = false;
    for i in 0..4 {
        let (sum, first) = a[i].overflowing_add(b[i]);
        let (sum, second) = sum.overflowing_add(carry as u64);
        out[i] = sum;
        carry = first | second;
    }
    carry
}

#[inline(never)]
fn add256_wide(a: &Limbs, b: &Limbs, out: &mut Limbs) -> bool {
    let mut carry = 0u128;
    for i in 0..4 {
        let sum = a[i] as u128 + b[i] as u128 + carry;
        out[i] = sum as u64;
        carry = sum >> 64;
    }
    carry != 0
}

#[inline(never)]
fn add256_hand(a: &Limbs, b: &Limbs, out: &mut Limbs) -> bool {
    let [mut w, mut x, mut y, mut z] = *a;
    let carry: u8;
    // SAFETY: the assembly only reads the 32 bytes of `b`.
    unsafe {
        asm!(
            "add {w}, [{b}]", "adc {x}, [{b} + 8]", "adc {y}, [{b} + 16]", "adc {z}, [{b} + 24]", "setc {c}",
            w = inout(reg) w, x = inout(reg) x, y = inout(reg) y, z = inout(reg) z,
            b = in(reg) b.as_ptr(), c = lateout(reg_byte) carry, options(nostack, readonly)
        );
    }
    *out = [w, x, y, z];
    carry != 0
}

fn run_add(rounds: u64, add: fn(&Limbs, &Limbs, &mut Limbs) -> bool) -> u64 {
    let (a, b) = (limbs(1), limbs(2));
    let mut acc = [0u64; 4];
    let mut carries = 0;
    for _ in 0..rounds {
        for (x, y) in a.iter().zip(&b) {
            let previous = acc;
            carries += add(x, y, &mut acc) as u64;
            carries ^= previous[3] ^ acc[0];
        }
    }
    carries
}

#[inline(never)]
fn mul256(a: &Limbs, b: &Limbs) -> [u64; 8] {
    let mut out = [0u64; 8];
    for i in 0..4 {
        let mut carry = 0u64;
        for j in 0..4 {
            let t = a[i] as u128 * b[j] as u128 + out[i + j] as u128 + carry as u128;
            out[i + j] = t as u64;
            carry = (t >> 64) as u64;
        }
        out[i + 4] = carry;
    }
    out
}

#[inline(never)]
fn mul256_hand(a: &Limbs, b: &Limbs) -> [u64; 8] {
    let mut out = [0u64; 8];
    // SAFETY: each step reads `b` and reads or writes `out[i..i + 5]`, and `i + 4 < 8`.
    unsafe {
        for i in 0..4 {
            asm!(
                "mov rax, {m}", "mul qword ptr [{b}]", "add rax, [{o}]", "adc rdx, 0", "mov [{o}], rax", "mov {c}, rdx",
                "mov rax, {m}", "mul qword ptr [{b} + 8]", "add rax, {c}", "adc rdx, 0", "add rax, [{o} + 8]", "adc rdx, 0", "mov [{o} + 8], rax", "mov {c}, rdx",
                "mov rax, {m}", "mul qword ptr [{b} + 16]", "add rax, {c}", "adc rdx, 0", "add rax, [{o} + 16]", "adc rdx, 0", "mov [{o} + 16], rax", "mov {c}, rdx",
                "mov rax, {m}", "mul qword ptr [{b} + 24]", "add rax, {c}", "adc rdx, 0", "add rax, [{o} + 24]", "adc rdx, 0", "mov [{o} + 24], rax", "mov [{o} + 32], rdx",
                m = in(reg) a[i], b = in(reg) b.as_ptr(), o = in(reg) out.as_mut_ptr().add(i), c = out(reg) _,
                out("rax") _, out("rdx") _, options(nostack)
            );
        }
    }
    out
}

fn run_mul(rounds: u64, mul: fn(&Limbs, &Limbs) -> [u64; 8]) -> u64 {
    let (a, b) = (limbs(3), limbs(4));
    let mut acc = 0;
    for _ in 0..rounds {
        for (x, y) in a.iter().zip(&b) {
            acc ^= mul(x, y).iter().fold(0, |h: u64, w| h.rotate_left(5) ^ w);
        }
    }
    acc
}

#[inline(never)]
fn field51_mul(a: &[u64; 5], b: &[u64; 5]) -> [u64; 5] {
    let m = |x: u64, y: u64| x as u128 * y as u128;
    let b1 = b[1] * 19;
    let b2 = b[2] * 19;
    let b3 = b[3] * 19;
    let b4 = b[4] * 19;
    let c0 = m(a[0], b[0]) + m(a[4], b1) + m(a[3], b2) + m(a[2], b3) + m(a[1], b4);
    let mut c1 = m(a[1], b[0]) + m(a[0], b[1]) + m(a[4], b2) + m(a[3], b3) + m(a[2], b4);
    let mut c2 = m(a[2], b[0]) + m(a[1], b[1]) + m(a[0], b[2]) + m(a[4], b3) + m(a[3], b4);
    let mut c3 = m(a[3], b[0]) + m(a[2], b[1]) + m(a[1], b[2]) + m(a[0], b[3]) + m(a[4], b4);
    let mut c4 = m(a[4], b[0]) + m(a[3], b[1]) + m(a[2], b[2]) + m(a[1], b[3]) + m(a[0], b[4]);
    const LOW: u64 = (1 << 51) - 1;
    let mut out = [0u64; 5];
    c1 += (c0 >> 51) as u64 as u128;
    out[0] = c0 as u64 & LOW;
    c2 += (c1 >> 51) as u64 as u128;
    out[1] = c1 as u64 & LOW;
    c3 += (c2 >> 51) as u64 as u128;
    out[2] = c2 as u64 & LOW;
    c4 += (c3 >> 51) as u64 as u128;
    out[3] = c3 as u64 & LOW;
    let carry = (c4 >> 51) as u64;
    out[4] = c4 as u64 & LOW;
    out[0] += carry * 19;
    out[1] += out[0] >> 51;
    out[0] &= LOW;
    out
}

fn run_field51(rounds: u64) -> u64 {
    let mut x = [0x1234567890123, 0x2345678901234, 0x3456789012345, 0x4567890123456, 0x5678901234567];
    let y = black_box([0x7654321098765, 0x6543210987654, 0x5432109876543, 0x4321098765432, 0x3210987654321]);
    for _ in 0..rounds * 256 {
        x = field51_mul(&x, &y);
    }
    x.iter().fold(0, |h, w| h ^ w)
}

#[inline(never)]
fn checksum(data: &[u8]) -> u16 {
    let mut sum = 0u64;
    let mut chunks = data.chunks_exact(8);
    for chunk in &mut chunks {
        let (next, carry) = sum.overflowing_add(u64::from_ne_bytes(chunk.try_into().unwrap()));
        sum = next + carry as u64;
    }
    fold(sum)
}

fn fold(sum: u64) -> u16 {
    let sum = (sum >> 32) + (sum & 0xffff_ffff);
    let sum = (sum >> 16) + (sum & 0xffff);
    let sum = (sum >> 16) + (sum & 0xffff);
    ((sum >> 16) + (sum & 0xffff)) as u16
}

#[inline(never)]
fn checksum_hand(data: &[u8]) -> u16 {
    let mut sum = 0u64;
    let blocks = data.len() / 32;
    if blocks > 0 {
        // SAFETY: the loop reads `blocks * 32` bytes, which `data` holds.
        unsafe {
            asm!(
                "xor {t:e}, {t:e}",
                "2:", "adc {s}, [{p}]", "adc {s}, [{p} + 8]", "adc {s}, [{p} + 16]", "adc {s}, [{p} + 24]",
                "lea {p}, [{p} + 32]", "dec {n}", "jnz 2b", "adc {s}, 0",
                s = inout(reg) sum, p = inout(reg) data.as_ptr() => _, n = inout(reg) blocks => _, t = out(reg) _,
                options(nostack, readonly)
            );
        }
    }
    for chunk in data[blocks * 32..].chunks_exact(8) {
        let (next, carry) = sum.overflowing_add(u64::from_ne_bytes(chunk.try_into().unwrap()));
        sum = next + carry as u64;
    }
    fold(sum)
}

#[inline(never)]
fn checksum_unrolled(data: &[u8]) -> u16 {
    let mut sum = 0u64;
    let mut chunks = data.chunks_exact(32);
    for chunk in &mut chunks {
        let w: [u8; 32] = chunk.try_into().unwrap();
        let (next, carry) = sum.overflowing_add(u64::from_ne_bytes(w[0..8].try_into().unwrap()));
        sum = next + carry as u64;
        let (next, carry) = sum.overflowing_add(u64::from_ne_bytes(w[8..16].try_into().unwrap()));
        sum = next + carry as u64;
        let (next, carry) = sum.overflowing_add(u64::from_ne_bytes(w[16..24].try_into().unwrap()));
        sum = next + carry as u64;
        let (next, carry) = sum.overflowing_add(u64::from_ne_bytes(w[24..32].try_into().unwrap()));
        sum = next + carry as u64;
    }
    for chunk in chunks.remainder().chunks_exact(8) {
        let (next, carry) = sum.overflowing_add(u64::from_ne_bytes(chunk.try_into().unwrap()));
        sum = next + carry as u64;
    }
    fold(sum)
}

fn run_checksum(rounds: u64, sum: fn(&[u8]) -> u16) -> u64 {
    let data = bytes(1504, 5);
    (0..rounds * 8).map(|i| sum(black_box(&data[(i as usize % 4) * 8..])) as u64).sum()
}

#[inline(never)]
fn escape_scan(data: &[u8]) -> usize {
    data.iter().position(|&b| b < 0x20 || b == b'"' || b == b'\\').unwrap_or(data.len())
}

#[inline(never)]
fn escape_scan_hand(data: &[u8]) -> usize {
    let mut at = 0;
    // SAFETY: `at + 16 <= data.len()` bounds every load, and SSE2 is part of x86-64.
    unsafe {
        while at + 16 <= data.len() {
            let block = _mm_loadu_si128(data.as_ptr().add(at).cast());
            let control = _mm_cmpeq_epi8(_mm_min_epu8(block, _mm_set1_epi8(0x1f)), block);
            let quote = _mm_cmpeq_epi8(block, _mm_set1_epi8(b'"' as i8));
            let slash = _mm_cmpeq_epi8(block, _mm_set1_epi8(b'\\' as i8));
            let mask = _mm_movemask_epi8(_mm_or_si128(control, _mm_or_si128(quote, slash)));
            if mask != 0 {
                return at + mask.trailing_zeros() as usize;
            }
            at += 16;
        }
    }
    data[at..].iter().position(|&b| b < 0x20 || b == b'"' || b == b'\\').map_or(data.len(), |i| at + i)
}

#[inline(never)]
fn delimiter_scan(data: &[u8]) -> usize {
    data.iter().position(|&b| b == b',').unwrap_or(data.len())
}

#[inline(never)]
fn delimiter_scan_hand(data: &[u8]) -> usize {
    let mut at = 0;
    // SAFETY: `at + 16 <= data.len()` bounds every load, and SSE2 is part of x86-64.
    unsafe {
        while at + 16 <= data.len() {
            let block = _mm_loadu_si128(data.as_ptr().add(at).cast());
            let mask = _mm_movemask_epi8(_mm_cmpeq_epi8(block, _mm_set1_epi8(b',' as i8)));
            if mask != 0 {
                return at + mask.trailing_zeros() as usize;
            }
            at += 16;
        }
    }
    data[at..].iter().position(|&b| b == b',').map_or(data.len(), |i| at + i)
}

fn run_scan(rounds: u64, size: usize, scan: fn(&[u8]) -> usize) -> u64 {
    let mut data = text(size);
    data[size - 3] = b'"';
    data[size - 2] = b',';
    (0..rounds * 1024 / size as u64).map(|_| scan(black_box(&data)) as u64).sum()
}

#[inline(never)]
fn newline_count(data: &[u8]) -> usize {
    data.iter().filter(|&&b| b == b'\n').count()
}

fn run_newline(rounds: u64) -> u64 {
    let data = bytes(4096, 11);
    (0..rounds).map(|_| newline_count(black_box(&data)) as u64).sum()
}

#[inline(never)]
fn decimal_parse(data: &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for &b in data {
        let digit = b.wrapping_sub(b'0');
        if digit > 9 {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(digit as u64)?;
    }
    Some(value)
}

fn run_decimal(rounds: u64) -> u64 {
    let items: Vec<String> = words(256, 13).iter().enumerate().map(|(i, w)| (w >> (i % 60)).to_string()).collect();
    (0..rounds).map(|_| items.iter().filter_map(|s| decimal_parse(s.as_bytes())).fold(0, |a: u64, v| a ^ v) & 0xffff).sum()
}

#[inline(never)]
fn varint_decode(data: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    let mut shift = 0;
    loop {
        let byte = *data.get(*at)?;
        *at += 1;
        value |= ((byte & 0x7f) as u64) << shift;
        if byte < 0x80 {
            return Some(value);
        }
        shift += 7;
        if shift > 63 {
            return None;
        }
    }
}

fn run_varint(rounds: u64) -> u64 {
    let mut data = Vec::new();
    for (i, w) in words(512, 17).iter().enumerate() {
        let mut v = w >> (i * 11 % 60);
        while v >= 0x80 {
            data.push(v as u8 | 0x80);
            v >>= 7;
        }
        data.push(v as u8);
    }
    let mut acc = 0u64;
    for _ in 0..rounds {
        let mut at = 0;
        while let Some(v) = varint_decode(&data, &mut at) {
            acc = acc.rotate_left(1) ^ v;
        }
    }
    acc
}

#[inline(never)]
fn bitfield_repack(input: &[u64], output: &mut [u64]) {
    for (w, o) in input.iter().zip(output) {
        let low = w & 0xfff;
        let frame = (w >> 12) & 0xff_ffff_ffff;
        let flags = (w >> 52) & 0x7ff;
        let nx = w >> 63;
        *o = nx | (flags << 1) | (frame << 12) | (low << 52);
    }
}

fn run_bitfield(rounds: u64) -> u64 {
    let input = words(512, 19);
    let mut output = vec![0; 512];
    for _ in 0..rounds {
        bitfield_repack(black_box(&input), &mut output);
    }
    output.iter().fold(0, |h, w| h ^ w)
}

#[inline(never)]
fn first_zero(map: &[u64], from: usize) -> Option<usize> {
    let mut word = from / 64;
    let mut bits = !map.get(word)? & (!0 << (from % 64));
    loop {
        if bits != 0 {
            return Some(word * 64 + bits.trailing_zeros() as usize);
        }
        word += 1;
        bits = !*map.get(word)?;
    }
}

fn run_first_zero(rounds: u64) -> u64 {
    let mut map = vec![!0u64; 64];
    map[63] = !(1 << 40);
    (0..rounds * 8).map(|i| first_zero(black_box(&map), (i % 512) as usize).unwrap_or(0) as u64).sum()
}

#[inline(never)]
fn id_fill(ids: &mut IdAlloc, count: usize) -> usize {
    let mut sum = 0;
    for _ in 0..count {
        sum += ids.alloc().unwrap_or(0);
    }
    for id in (0..count).step_by(3) {
        ids.free(id);
    }
    for _ in (0..count).step_by(3) {
        sum += ids.alloc().unwrap_or(0);
    }
    for id in 0..count {
        ids.free(id);
    }
    sum
}

fn run_id_alloc(rounds: u64) -> u64 {
    let mut ids = IdAlloc::with_capacity(4096);
    (0..rounds / 8).map(|_| id_fill(&mut ids, 4096) as u64).sum()
}

#[inline(never)]
fn id_range(ids: &mut IdAlloc) -> usize {
    let mut sum = 0;
    let mut held = Vec::new();
    while let Some(range) = ids.alloc_consecutive(24) {
        sum += range.start;
        held.push(range);
    }
    for range in held {
        ids.free_consecutive(range);
    }
    sum
}

fn run_id_range(rounds: u64) -> u64 {
    let mut ids = IdAlloc::with_capacity(4096);
    (0..rounds / 8).map(|_| id_range(&mut ids) as u64).sum()
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Record {
    head: [u64; 5],
    tag: u8,
    tail: [u32; 9],
}

#[inline(never)]
fn record_copy(from: &[Record], to: &mut [Record]) {
    for (f, t) in from.iter().zip(to) {
        *t = *f;
        t.tag = t.tag.wrapping_add(1);
    }
}

fn run_record_copy(rounds: u64) -> u64 {
    let seed = words(64, 23);
    let from: Vec<Record> = seed.iter().map(|w| Record { head: [*w; 5], tag: *w as u8, tail: [*w as u32; 9] }).collect();
    let mut to = from.clone();
    for _ in 0..rounds {
        record_copy(black_box(&from), &mut to);
    }
    to.iter().map(|r| r.head[2] ^ r.tag as u64 ^ r.tail[4] as u64).fold(0, |a, b| a ^ b)
}

#[inline(never)]
fn short_copy(source: &[u8], lengths: &[u8], out: &mut [u8]) -> usize {
    let mut at = 0;
    for &n in lengths {
        let n = n as usize;
        assert!(n <= 32);
        out[at..at + n].copy_from_slice(&source[..n]);
        at += n;
    }
    at
}

#[inline(never)]
fn short_copy_hand(source: &[u8], lengths: &[u8], out: &mut [u8]) -> usize {
    let mut at = 0;
    for &n in lengths {
        let n = n as usize;
        assert!(n <= 32 && n <= source.len() && at + n <= out.len());
        // SAFETY: the assertion bounds `n` in both slices, and each branch stays within `n` bytes.
        unsafe {
            let (s, d) = (source.as_ptr(), out.as_mut_ptr().add(at));
            if n >= 16 {
                let (a, b) = (_mm_loadu_si128(s.cast()), _mm_loadu_si128(s.add(n - 16).cast()));
                _mm_storeu_si128(d.cast(), a);
                _mm_storeu_si128(d.add(n - 16).cast(), b);
            } else if n >= 8 {
                let (a, b) = (s.cast::<u64>().read_unaligned(), s.add(n - 8).cast::<u64>().read_unaligned());
                d.cast::<u64>().write_unaligned(a);
                d.add(n - 8).cast::<u64>().write_unaligned(b);
            } else if n >= 4 {
                let (a, b) = (s.cast::<u32>().read_unaligned(), s.add(n - 4).cast::<u32>().read_unaligned());
                d.cast::<u32>().write_unaligned(a);
                d.add(n - 4).cast::<u32>().write_unaligned(b);
            } else if n > 0 {
                let (a, b, c) = (*s, *s.add(n / 2), *s.add(n - 1));
                *d = a;
                *d.add(n / 2) = b;
                *d.add(n - 1) = c;
            }
        }
        at += n;
    }
    at
}

fn run_short_copy(rounds: u64, copy: fn(&[u8], &[u8], &mut [u8]) -> usize) -> u64 {
    let source = bytes(64, 29);
    let lengths: Vec<u8> = bytes(512, 31).iter().map(|b| b % 33).collect();
    let mut out = vec![0; 512 * 33];
    let total: usize = (0..rounds).map(|_| copy(black_box(&source), &lengths, &mut out)).sum();
    total as u64 ^ out.iter().fold(0, |h: u64, b| h.rotate_left(3) ^ *b as u64)
}

#[inline(never)]
fn checked_gather(values: &[u32], index: &[u32]) -> Option<u32> {
    let mut sum = 0u32;
    for &i in index {
        sum = sum.checked_add(values[i as usize] & 0xffff)?;
    }
    Some(sum)
}

fn run_checked_gather(rounds: u64) -> u64 {
    let values: Vec<u32> = words(1024, 37).iter().map(|w| *w as u32).collect();
    let index: Vec<u32> = words(1024, 41).iter().map(|w| *w as u32 % 1024).collect();
    (0..rounds).map(|_| checked_gather(black_box(&values), &index).unwrap_or(0) as u64).sum()
}

#[inline(never)]
fn boxed_churn(count: u64) -> u64 {
    let mut held: Vec<Box<[u64; 6]>> = Vec::new();
    let mut acc = 0;
    for i in 0..count {
        held.push(Box::new([i; 6]));
        if i % 3 == 2 {
            acc += held.swap_remove((i as usize * 7) % held.len())[1];
        }
    }
    acc
}

fn run_chacha(rounds: u64) -> u64 {
    let mut cipher = chacha20::ChaCha20::new(&[7u8; 32].into(), &[9u8; 12].into());
    let mut data = bytes(4096, 43);
    for _ in 0..rounds {
        cipher.apply_keystream(&mut data);
    }
    data.iter().fold(0, |h: u64, b| h.rotate_left(3) ^ *b as u64)
}

fn run_sha512(rounds: u64) -> u64 {
    let mut data = bytes(4096, 47);
    for _ in 0..rounds {
        let digest = sha2::Sha512::digest(&data);
        data[..64].copy_from_slice(&digest);
    }
    u64::from_le_bytes(data[..8].try_into().unwrap())
}

#[inline(never)]
fn sip_round(mut v: [u64; 4], message: &[u64]) -> u64 {
    for m in message {
        v[3] ^= m;
        for _ in 0..2 {
            v[0] = v[0].wrapping_add(v[1]);
            v[1] = v[1].rotate_left(13) ^ v[0];
            v[0] = v[0].rotate_left(32);
            v[2] = v[2].wrapping_add(v[3]);
            v[3] = v[3].rotate_left(16) ^ v[2];
            v[0] = v[0].wrapping_add(v[3]);
            v[3] = v[3].rotate_left(21) ^ v[0];
            v[2] = v[2].wrapping_add(v[1]);
            v[1] = v[1].rotate_left(17) ^ v[2];
            v[2] = v[2].rotate_left(32);
        }
        v[0] ^= m;
    }
    v[0] ^ v[1] ^ v[2] ^ v[3]
}

fn run_sip(rounds: u64) -> u64 {
    let message = words(512, 53);
    (0..rounds).map(|i| sip_round([i, 1, 2, 3], black_box(&message))).fold(0, |a, b| a ^ b)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let name = args.next().expect("usage: meta-isa-kernels NAME ROUNDS");
    let rounds: u64 = args.next().and_then(|n| n.parse().ok()).expect("ROUNDS is a number");
    let result = match name.as_str() {
        "add256" => run_add(rounds, add256),
        "add256_wide" => run_add(rounds, add256_wide),
        "add256_hand" => run_add(rounds, add256_hand),
        "mul256" => run_mul(rounds, mul256),
        "mul256_hand" => run_mul(rounds, mul256_hand),
        "field51" => run_field51(rounds),
        "checksum" => run_checksum(rounds, checksum),
        "checksum_unrolled" => run_checksum(rounds, checksum_unrolled),
        "checksum_hand" => run_checksum(rounds, checksum_hand),
        "escape_scan_32" => run_scan(rounds, 32, escape_scan),
        "escape_scan_32_hand" => run_scan(rounds, 32, escape_scan_hand),
        "escape_scan_1k" => run_scan(rounds, 1024, escape_scan),
        "escape_scan_1k_hand" => run_scan(rounds, 1024, escape_scan_hand),
        "delimiter_scan_1k" => run_scan(rounds, 1024, delimiter_scan),
        "delimiter_scan_1k_hand" => run_scan(rounds, 1024, delimiter_scan_hand),
        "newline_count" => run_newline(rounds),
        "decimal_parse" => run_decimal(rounds),
        "varint_decode" => run_varint(rounds),
        "bitfield_repack" => run_bitfield(rounds),
        "first_zero" => run_first_zero(rounds),
        "id_alloc" => run_id_alloc(rounds),
        "id_range" => run_id_range(rounds),
        "record_copy" => run_record_copy(rounds),
        "short_copy" => run_short_copy(rounds, short_copy),
        "short_copy_hand" => run_short_copy(rounds, short_copy_hand),
        "checked_gather" => run_checked_gather(rounds),
        "boxed_churn" => boxed_churn(rounds * 256),
        "chacha20" => run_chacha(rounds),
        "sha512" => run_sha512(rounds),
        "siphash" => run_sip(rounds),
        _ => panic!("unknown kernel {name}"),
    };
    println!("{result:016x}");
}
