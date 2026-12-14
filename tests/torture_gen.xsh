##! Random Rust programs, LLVM vs Forge (a small csmith for rustc backends).
##!
##! Each seed makes one program free of undefined behaviour and panics:
##! wrapping/checked/saturating arithmetic on every integer width (i128 too),
##! shifts and rotates by run-time amounts, casts between widths and to and
##! from floats, nested loops with break/continue, `match`es over computed
##! values, arrays indexed modulo their length, structs by value, closures, and
##! calls between the generated functions. Every function folds what it
##! computes into a hash that `main` prints for several inputs. The program is
##! built by LLVM (-Copt-level=2, the reference) and by Forge at each level;
##! the outputs must be identical.
##!
##!   scripts/xsh/run tests/torture_gen.xsh --seeds 0:200                  # Forge O0..O3 on aarch64
##!   scripts/xsh/run tests/torture_gen.xsh --seeds 0:50 --target x86_64-apple-darwin
##!   scripts/xsh/run tests/torture_gen.xsh --seed 17 --print              # the program of one seed
##!   scripts/xsh/run tests/torture_gen.xsh --seeds 0:250 --target wasm32-wasip1 --opts "0 2 3 s z 3+simd128"
##! An opt is a level with optional `+simd128` (-Ctarget-feature=+simd128) and
##! `+lto` (FORGE_LTO=1) suffixes. wasm32-wasip1 modules must pass
##! `WebAssembly.validate` and run under Node's WASI (tests/wasm/run_wasi.mjs).
##! A build that runs past the timeout fails at every level but 0 (an infinite
##! loop LLVM's build does not have).
##! Failing programs are kept in target-tests/torture-gen/fail-<seed>.rs.

use measure
use options

const INTS = ["u8", "i8", "u16", "i16", "u32", "i32", "u64", "i64", "u128", "i128", "usize", "isize"]
const FLOATS = ["f32", "f64"]
const TWO32 = 4294967296
const WORDS = 624

type Options = {seeds: Str, seed: Str, show: Bool, opts: Str, target: Str, jobs: Int, plugin: Str}

type Var = {name: Str, ty: Str}

type Function = {name: Str, params: List[Str], ret: Str}

type Settings = {rustc: List[Str], root: Path, out: Path, target: Str, opts: List[Str], plugin: Str, timeout: Int}

type Program = {seed: Int, source: Str}

type Checked = {seed: Int, skipped: Bool, report: Str}

type Exe = {code: Int, stdout: Bytes, stderr: Bytes}

var mt: List[Int] = []
var mt_index = WORDS
var pointer_bits = 64
var functions: List[Function] = []
var helpers: List[Str] = []
var names = 0

pure xor(left: Int, right: Int) -> Int {
  left.bit_or(right) - left.bit_and(right)
}

pure power_of_two(exponent: Int) -> Int {
  var value = 1
  for _ in range(exponent) {
    value *= 2
  }
  value
}

proc seed_stream(seed: Int) {
  var key: List[Int] = []
  var rest = seed
  while rest > 0 {
    key += [rest % TWO32]
    rest /= TWO32
  }
  if key.is_empty() {
    key = [0]
  }
  var state = [19650218]
  for i in range(WORDS - 1) {
    let previous = state[i]
    state += [(1812433253 * xor(previous, previous / 1073741824) + i + 1) % TWO32]
  }
  var i = 1
  var j = 0
  let rounds = if key.len() > WORDS { key.len() } else { WORDS }
  for _ in range(rounds) {
    let previous = state[i - 1]
    let mixed = xor(state[i], xor(previous, previous / 1073741824) * 1664525 % TWO32)
    state[i] = (mixed + key[j] + j) % TWO32
    i += 1
    j += 1
    if i >= WORDS {
      state[0] = state[WORDS - 1]
      i = 1
    }
    if j >= key.len() {
      j = 0
    }
  }
  for _ in range(WORDS - 1) {
    let previous = state[i - 1]
    let mixed = xor(state[i], xor(previous, previous / 1073741824) * 1566083941 % TWO32)
    state[i] = (mixed - i + TWO32) % TWO32
    i += 1
    if i >= WORDS {
      state[0] = state[WORDS - 1]
      i = 1
    }
  }
  state[0] = 2147483648
  mt = state
  mt_index = WORDS
}

proc next_word() -> Int {
  if mt_index >= WORDS {
    for k in range(WORDS) {
      let joined = mt[k].bit_and(2147483648) + mt[(k + 1) % WORDS].bit_and(2147483647)
      let shifted = xor(mt[(k + 397) % WORDS], joined / 2)
      mt[k] = if joined % 2 == 1 { xor(shifted, 2567483615) } else { shifted }
    }
    mt_index = 0
  }
  var y = mt[mt_index]
  mt_index += 1
  y = xor(y, y / 2048)
  y = xor(y, (y * 128).bit_and(2636928640))
  y = xor(y, (y * 32768).bit_and(4022730752))
  xor(y, y / 262144)
}

proc random_float() -> Float {
  let high = next_word() / 32
  let low = next_word() / 64
  (high * 67108864 + low).float() / 9007199254740992.0
}

proc random_bits(count: Int) -> List[Int] {
  var limbs: List[Int] = []
  var left = count
  while left > 0 {
    let word = next_word()
    limbs += [if left < 32 { word / power_of_two(32 - left) } else { word }]
    left -= 32
  }
  limbs
}

proc below(bound: Int) -> Int {
  var width = 0
  var rest = bound
  while rest > 0 {
    width += 1
    rest /= 2
  }
  var value = bound
  while value >= bound {
    value = random_bits(width)[0]
  }
  value
}

proc between(low: Int, high: Int) -> Int {
  low + below(high - low)
}

proc pick(items: List[Str]) -> Str {
  items[below(items.len())]
}

pure bits_of(ty: Str, pointer: Int) -> Int {
  match ty {
    "u8" => 8
    "i8" => 8
    "u16" => 16
    "i16" => 16
    "u32" => 32
    "i32" => 32
    "u64" => 64
    "i64" => 64
    "u128" => 128
    "i128" => 128
    else => pointer
  }
}

pure decimal(limbs: List[Int]) -> Str {
  var rest = limbs
  var groups: List[Int] = []
  while rest |> any { . != 0 } {
    var remainder = 0
    var quotient = rest
    var i = rest.len() - 1
    while i >= 0 {
      let value = remainder * TWO32 + rest[i]
      quotient[i] = value / 1000000000
      remainder = value % 1000000000
      i -= 1
    }
    groups += [remainder]
    rest = quotient
  }
  if groups.is_empty() {
    return "0"
  }
  var text = f"{groups[groups.len() - 1]}"
  var i = groups.len() - 2
  while i >= 0 {
    text += f"{groups[i]:09}"
    i -= 1
  }
  text
}

pure maximum(width: Int, signed: Bool) -> List[Int] {
  var limbs: List[Int] = []
  var left = if signed { width - 1 } else { width }
  while left > 0 {
    limbs += [if left < 32 { power_of_two(left) - 1 } else { TWO32 - 1 }]
    left -= 32
  }
  limbs
}

pure negated(limbs: List[Int], width: Int) -> List[Int] {
  let top = if width % 32 == 0 { TWO32 } else { power_of_two(width % 32) }
  var out: List[Int] = []
  var carry = 1
  for i in range(limbs.len()) {
    let base = if i == limbs.len() - 1 { top } else { TWO32 }
    let value = base - 1 - limbs[i] + carry
    out += [value % base]
    carry = value / base
  }
  out
}

proc fresh(prefix: Str) -> Str {
  names += 1
  f"{prefix}{names}"
}

proc literal(ty: Str) -> Str {
  if ty in FLOATS {
    let wide = -1000000.0 + 2000000.0 * random_float()
    let value = pick(["0.0", "-0.0", "1.5", "-2.25", "1e10", "-3e-5", "255.75", "65536.5", "-129.5", "4294967296.0", wide.format(3)])
    return f"{value}_{ty}"
  }
  let width = bits_of(ty, pointer_bits)
  let signed = ty.starts_with("i")
  let chance = random_float()
  if chance < 0.3 {
    let value = pick(["0", "1", "2", "3", "7", "8", "15", "16", "31", "32", "63", "64", "127"])
    return f"{value}{ty}"
  }
  if chance < 0.5 {
    return f"{decimal(maximum(width, signed))}{ty}"
  }
  if chance < 0.6 and signed {
    return f"{ty}::MIN"
  }
  let limbs = random_bits(width)
  if signed and limbs[limbs.len() - 1] / power_of_two((width - 1) % 32) % 2 == 1 {
    return f"(-{decimal(negated(limbs, width))}{ty})"
  }
  f"{decimal(limbs)}{ty}"
}

## An expression of type `ty` over the variables of `scope`.
proc expression(ty: Str, scope: List[Var], depth: Int) -> Str {
  let same = [v.name for v in scope if v.ty == ty]
  if depth > 3 or random_float() < 0.25 {
    if !same.is_empty() and random_float() < 0.75 {
      return pick(same)
    }
    if !scope.is_empty() and random_float() < 0.5 {
      let v = scope[below(scope.len())]
      return f"({v.name} as {ty})"
    }
    return literal(ty)
  }
  if ty in FLOATS {
    let a: Str = expression(ty, scope, depth + 1)
    let b: Str = expression(ty, scope, depth + 1)
    let kind = below(9)
    if kind == 0 {
      return f"({a} + {b})"
    }
    if kind == 1 {
      return f"({a} * {b})"
    }
    if kind == 2 {
      return f"({a} - {b})"
    }
    if kind == 3 {
      return f"({a} / {b})"
    }
    if kind == 4 {
      return f"{a}.max({b}).abs()"
    }
    if kind == 5 {
      return f"({a}).floor()"
    }
    if kind == 6 {
      let source = pick(INTS)
      let inner: Str = expression(source, scope, depth + 1)
      return f"({inner} as {ty})"
    }
    if kind == 7 {
      let predicate: Str = condition(scope, depth + 1)
      return f"(if {predicate} {{ {a} }} else {{ {b} }})"
    }
    return f"({a}).mul_add({b}, 0.5)"
  }
  let a: Str = expression(ty, scope, depth + 1)
  let kind = below(24)
  if kind < 3 {
    let op = ["wrapping_add", "wrapping_sub", "wrapping_mul"][kind]
    let b: Str = expression(ty, scope, depth + 1)
    return f"{a}.{op}({b})"
  }
  if kind < 6 {
    let op = ["&", "|", "^"][kind - 3]
    let b: Str = expression(ty, scope, depth + 1)
    return f"({a} {op} {b})"
  }
  if kind == 6 {
    let amount: Str = expression("u32", scope, depth + 1)
    return f"{a}.wrapping_shl({amount})"
  }
  if kind == 7 {
    let amount: Str = expression("u32", scope, depth + 1)
    return f"{a}.wrapping_shr({amount})"
  }
  if kind == 8 {
    let amount: Str = expression("u32", scope, depth + 1)
    return f"{a}.rotate_left({amount})"
  }
  if kind == 9 {
    let op = pick(["checked_div", "checked_rem", "checked_div_euclid", "checked_rem_euclid"])
    let b: Str = expression(ty, scope, depth + 1)
    let fallback = literal(ty)
    return f"{a}.{op}({b}).unwrap_or({fallback})"
  }
  if kind == 10 {
    let op = pick(["saturating_add", "saturating_sub", "saturating_mul", "min", "max"])
    let b: Str = expression(ty, scope, depth + 1)
    return f"{a}.{op}({b})"
  }
  if kind == 11 {
    let op = pick(["leading_zeros", "trailing_zeros", "count_ones"])
    return f"({a}.{op}() as {ty})"
  }
  if kind == 12 {
    let op = pick(["swap_bytes", "reverse_bits", "wrapping_neg"])
    return f"{a}.{op}()"
  }
  if kind == 13 {
    let predicate: Str = condition(scope, depth + 1)
    let b: Str = expression(ty, scope, depth + 1)
    return f"(if {predicate} {{ {a} }} else {{ {b} }})"
  }
  if kind == 14 {
    let source = pick(INTS)
    let inner: Str = expression(source, scope, depth + 1)
    return f"({inner} as {ty})"
  }
  if kind == 15 {
    let source = pick(FLOATS)
    let inner: Str = expression(source, scope, depth + 1)
    return f"({inner} as {ty})"
  }
  if kind == 16 {
    let count = between(2, 9)
    var pool = [value - 4 for value in range(16)]
    var chosen: List[Int] = []
    for i in range(count) {
      let at = below(16 - i)
      chosen += [pool[at]]
      pool[at] = pool[15 - i]
    }
    var arms: List[Str] = []
    let width = bits_of(ty, pointer_bits)
    for value in chosen |> sort() {
      if ty.starts_with("u") and value < 0 {
        continue
      }
      if width == 8 and value >= 127 {
        continue
      }
      let arm: Str = expression(ty, scope, depth + 2)
      arms += [f"{value} => {arm},"]
    }
    let other: Str = expression(ty, scope, depth + 2)
    return f"(match {a} {{ {arms.join(" ")} _ => {other} }})"
  }
  if kind == 17 {
    let b: Str = expression(ty, scope, depth + 1)
    return f"(({a}).abs_diff({b}) as {ty})"
  }
  if kind == 18 {
    let op = pick(["overflowing_add", "overflowing_mul", "overflowing_sub"])
    let v = fresh("o")
    let b: Str = expression(ty, scope, depth + 1)
    return f"({{ let ({v}, f) = {a}.{op}({b}); if f {{ {v} ^ 1 }} else {{ {v} }} }})"
  }
  if kind == 19 and !functions.is_empty() {
    let callee = functions[below(functions.len())]
    var words: List[Str] = []
    for param in callee.params {
      let word: Str = expression(param, scope, depth + 2)
      words += [word]
    }
    return f"({callee.name}({words.join(", ")}) as {ty})"
  }
  if kind == 20 {
    let predicate: Str = condition(scope, depth + 1)
    return f"({predicate} as {ty})"
  }
  if kind == 21 and ty.starts_with("i") {
    return f"{a}.wrapping_abs()"
  }
  if kind == 22 {
    let amount: Str = expression("u32", scope, depth + 1)
    return f"{a}.unbounded_shr({amount})"
  }
  a
}

proc condition(scope: List[Var], depth: Int) -> Str {
  let ty = pick([@INTS, @FLOATS])
  let a: Str = expression(ty, scope, depth + 1)
  let b: Str = expression(ty, scope, depth + 1)
  let op = pick(["<", "<=", "==", "!=", ">", ">="])
  var text = f"({a} {op} {b})"
  if random_float() < 0.2 {
    let joiner = pick(["&&", "||"])
    let other: Str = condition(scope, depth + 2)
    text = f"({text} {joiner} {other})"
  }
  text
}

pure mixed(indent: Str, name: Str, ty: Str) -> Str {
  if ty in FLOATS {
    f"{indent}h = mix(h, fbits({name} as f64));"
  } else {
    f"{indent}h = mix(h, {name} as u64 ^ ({name} as u128 >> 64) as u64);"
  }
}

proc block(outer: List[Var], nesting: Int, indent: Int, repeat: Str) -> List[Str] {
  var out: List[Str] = []
  var scope = outer
  let pad = ["    " for _ in range(indent)].join("")
  for _ in range(between(2, 7)) {
    let kind = below(12)
    if kind < 3 or scope.is_empty() {
      let ty = pick([@INTS, @FLOATS])
      let v = fresh("v")
      let value: Str = expression(ty, scope, 0)
      out += [f"{pad}let mut {v}: {ty} = {value};"]
      scope += [Var(name: v, ty: ty)]
    } else if kind < 5 {
      let v = scope[below(scope.len())]
      let value: Str = expression(v.ty, scope, 0)
      out += [f"{pad}{v.name} = {value};"]
    } else if kind == 5 {
      let v = scope[below(scope.len())]
      out += [mixed(pad, v.name, v.ty)]
    } else if kind == 6 and nesting < 3 {
      let predicate: Str = condition(scope, 1)
      out += [f"{pad}if {predicate} {{"]
      let first: List[Str] = block(scope, nesting + 1, indent + 1, repeat)
      out += first
      out += [f"{pad}}} else {{"]
      let second: List[Str] = block(scope, nesting + 1, indent + 1, repeat)
      out += second
      out += [f"{pad}}}"]
    } else if kind == 7 and nesting < 3 {
      let i = fresh("i")
      let count = between(0, 16)
      let label = fresh("'l")
      out += [f"{pad}{label}: for {i} in 0..{count}u32 {{"]
      out += [f"{pad}    let mut {i} = {i};"]
      let inner = [@scope, Var(name: i, ty: "u32")]
      let body: List[Str] = block(inner, nesting + 1, indent + 1, label)
      out += body
      if random_float() < 0.5 {
        let predicate: Str = condition(inner, 2)
        out += [f"{pad}    if {predicate} {{ break {label}; }}"]
      }
      if random_float() < 0.3 {
        let predicate: Str = condition(inner, 2)
        out += [f"{pad}    if {predicate} {{ continue {label}; }}"]
      }
      out += [f"{pad}}}"]
    } else if kind == 8 and nesting < 3 {
      let ty = pick(INTS)
      let array = fresh("arr")
      let count = between(1, 12)
      let values = [literal(ty) for _ in range(count)]
      out += [f"{pad}let mut {array} = [{values.join(", ")}];"]
      let index: Str = expression("usize", scope, 0)
      let value: Str = expression(ty, scope, 0)
      out += [f"{pad}{array}[({index}) % {count}] = {value};"]
      out += [f"{pad}for x in {array}.iter() {{ h = mix(h, *x as u64); }}"]
      let v = fresh("v")
      let at: Str = expression("usize", scope, 0)
      out += [f"{pad}let mut {v}: {ty} = {array}[({at}) % {count}];"]
      scope += [Var(name: v, ty: ty)]
    } else if kind == 9 and repeat != "" and random_float() < 0.5 {
      let predicate: Str = condition(scope, 2)
      let leave = pick(["break", "continue"])
      out += [f"{pad}if {predicate} {{ {leave} {repeat}; }}"]
    } else if kind == 10 and nesting < 3 {
      let ty = pick([@INTS, @FLOATS])
      let count = between(1, 40)
      let a = fresh("va")
      let b = fresh("vb")
      let scale = literal(ty)
      let offset = literal(ty)
      if ty in FLOATS {
        out += [f"{pad}let mut {a}: [{ty}; {count}] = core::array::from_fn(|j| (j as {ty}) * {scale} + {offset});"]
      } else {
        out += [f"{pad}let mut {a}: [{ty}; {count}] = core::array::from_fn(|j| (j as {ty}).wrapping_mul({scale}) ^ {offset});"]
      }
      out += [f"{pad}let {b}: [{ty}; {count}] = core::array::from_fn(|j| bb({a}[({count} - 1 - j)]));"]
      let x: Str = expression(ty, scope, 0)
      let j = fresh("j")
      var v = ""
      if ty in FLOATS {
        let op = pick(["+", "-", "*"])
        out += [f"{pad}for {j} in 0..{count} {{ {a}[{j}] = {a}[{j}] {op} {b}[{j}] * ({x}); }}"]
        v = fresh("v")
        out += [f"{pad}let mut {v}: {ty} = {a}.iter().fold(0.0, |s, &e| s + e);"]
      } else {
        let op = pick(["wrapping_add", "wrapping_sub", "wrapping_mul", "min", "max", "saturating_add", "saturating_sub"])
        let bit = pick(["&", "|", "^"])
        out += [f"{pad}for {j} in 0..{count} {{ {a}[{j}] = {a}[{j}].{op}({b}[{j}]) {bit} ({x}); }}"]
        if random_float() < 0.5 {
          let shift = between(0, 70)
          out += [f"{pad}for e in {a}.iter_mut() {{ *e = e.wrapping_shl({shift}); }}"]
        }
        v = fresh("v")
        let reduce = pick(["s.wrapping_add(e)", "s ^ e", "s.max(e)", "s.min(e)"])
        let initial = literal(ty)
        out += [f"{pad}let mut {v}: {ty} = {a}.iter().fold({initial}, |s, &e| {reduce});"]
      }
      out += [mixed(pad, v, ty)]
      scope += [Var(name: v, ty: ty)]
    } else if kind == 11 {
      let ta = pick(INTS)
      let tb = pick(INTS)
      let count = between(0, 6)
      let name = f"pair{helpers.len()}"
      let array = if count > 0 { f", [{ta}; {count}]" } else { "" }
      let filled = if count > 0 { f", [a.wrapping_add(b as {ta}); {count}]" } else { "" }
      helpers += [
        f"#[inline(never)]\nfn {name}(a: {ta}, b: {tb}) -> ({tb}, {ta}, u64{array}) {{ (b.rotate_left(a as u32) ^ (a as {tb}), a.wrapping_mul(b as {ta}).swap_bytes(), (a as u64).wrapping_add(b as u64){filled}) }}",
      ]
      let x = fresh("v")
      let y = fresh("v")
      let z = fresh("v")
      let rest = if count > 0 { ", w" } else { "" }
      let left: Str = expression(ta, scope, 0)
      let right: Str = expression(tb, scope, 0)
      out += [f"{pad}let ({x}, {y}, {z}{rest}) = {name}({left}, {right});"]
      if count > 0 {
        out += [f"{pad}for e in w.iter() {{ h = mix(h, *e as u64); }}"]
      }
      out += [f"{pad}let mut {x} = {x}; let mut {y} = {y}; let mut {z} = {z};"]
      scope += [Var(name: x, ty: tb), Var(name: y, ty: ta), Var(name: z, ty: "u64")]
    }
  }
  out
}

proc function(index: Int) -> Str {
  let count = between(1, 5)
  let params = [pick([@INTS, @FLOATS]) for _ in range(count)]
  let ret = pick(INTS)
  let scope = [Var(name: f"p{k}", ty: params[k]) for k in range(params.len())]
  let body = block(scope, 0, 1, "")
  let name = f"f{index}"
  let signature = [f"mut p{k}: {params[k]}" for k in range(params.len())].join(", ")
  let inline = pick(["#[inline(never)]", "#[inline(never)]", "#[inline]", ""])
  var text = [
    f"{inline}\n#[allow(unused_mut, unused_variables, unused_assignments, unused_parens, unreachable_code, unused_labels, unused_braces)]\nfn {name}({signature}) -> {ret} {{",
    "    let mut h: u64 = 0xcbf29ce484222325;",
  ]
  text += body
  text += [if params[0] in FLOATS { "    h = mix(h, fbits(p0 as f64));" } else { "    h = mix(h, p0 as u64);" }]
  let last = expression(ret, scope, 0)
  text += [f"    h as {ret} ^ ({last})"]
  text += ["}"]
  functions += [Function(name: name, params: params, ret: ret)]
  text.join("\n")
}

proc program(seed: Int, pointer: Int) -> Str {
  seed_stream(seed)
  pointer_bits = pointer
  functions = []
  helpers = []
  names = 0
  let count = between(3, 7)
  var bodies: List[Str] = []
  for index in range(count) {
    bodies += [function(index)]
  }
  var out = [
    "#![allow(unused_parens, overflowing_literals, unused_braces)]",
    "use std::hint::black_box as bb;",
    "#[inline(always)] fn mix(h: u64, v: u64) -> u64 { (h ^ v).wrapping_mul(0x100000001b3).rotate_left(5) }",
    "#[inline(always)] fn fbits(x: f64) -> u64 { if x.is_nan() { 7 } else { (x + 0.0).to_bits() } }",
  ]
  out += helpers
  out += bodies
  out += ["fn main() {"]
  for callee in functions {
    for _ in range(4) {
      let words = [f"bb({literal(param)})" for param in callee.params]
      out += [f"    println!(\"{callee.name} {{:x}}\", {callee.name}({words.join(", ")}) as u128);"]
    }
  }
  out += ["}"]
  out.join("\n") + "\n"
}

pure is_wasm(target: Str) -> Bool {
  target.starts_with("wasm32")
}

proc compile(argv: List[Str], environment: Map[Str], unset: List[Str]) -> Result[Exe] {
  let done = measure.measured(argv, environment: environment, unset: unset, timeout: 600s)?
  Exe(code: done.code, stdout: done.stdout, stderr: done.stderr)
}

## Runs a generated program; null when it takes too long. Calls inside nested
## loops can make a program that LLVM's -O2 reduces to nothing run for minutes
## unoptimized (LLVM's own -O0 build too). A wasm32-wasip1 module runs under
## Node's WASI (tests/wasm/run_wasi.mjs).
proc run_exe(settings: Settings, exe: Path) -> Result[Exe?] {
  var argv = [exe.display()]
  if is_wasm(settings.target) {
    argv = ["node", "--no-warnings", f"{settings.root}/tests/wasm/run_wasi.mjs", exe.display()]
  }
  var ran: Exe? = null
  match measure.measured(argv, timeout: time.seconds(settings.timeout)) {
    Ok(done) => {
      ran = Exe(code: done.code, stdout: done.stdout, stderr: done.stderr)
    }
    Err(error) => {
      if error.message != "process timed out" {
        return Err(error)
      }
    }
  }
  Ok(ran)
}

## `WebAssembly.validate`'s complaint about a module, or "" when valid.
proc wasm_invalid(artifact: Path) -> Result[Str] {
  let js = "const m=require('fs').readFileSync(process.argv[1]);try{new WebAssembly.Module(m)}catch(e){console.log(e.message);process.exit(1)}"
  let done = measure.measured(["node", "--no-warnings", "-e", js, artifact.display()], timeout: 600s)?
  if done.code == 0 {
    return Ok("")
  }
  let said = done.stdout.utf8()?.trim()
  if said == "" { "invalid" } else { said }
}

proc reference_build(settings: Settings, level: Str, source: Path, exe: Path) -> Result[Exe] {
  compile([@settings.rustc, f"-Copt-level={level}", source.display(), "-o", exe.display()], {}, [])
}

pure differing(want: Str, got: Str) -> Str {
  let left = want.lines()
  let right = got.lines()
  let count = if left.len() < right.len() { left.len() } else { right.len() }
  let lines = [f"  llvm '{left[i]}'\n  forge '{right[i]}'" for i in range(count) if left[i] != right[i]]
  let shown = if lines.len() > 3 { lines[..3] } else { lines }
  shown.join("\n")
}

proc check(settings: Settings, item: Program) -> Result[Checked] {
  let seed = item.seed
  let out = settings.out
  let source = fp"{out}/g{seed}.rs"
  let wasm = is_wasm(settings.target)
  source.write(item.source)?
  let ext = if wasm { ".wasm" } else { "" }
  var tgt = settings.rustc
  if settings.target != "" {
    tgt += ["--target", settings.target]
  }
  let with_target = Settings(
    rustc: tgt,
    root: settings.root,
    out: out,
    target: settings.target,
    opts: settings.opts,
    plugin: settings.plugin,
    timeout: settings.timeout,
  )
  let reference = fp"{out}/g{seed}-llvm{ext}"
  let built = reference_build(with_target, "2", source, reference)?
  if built.code != 0 {
    let report = f"seed {seed}: generator made a program LLVM rejects\n{measure.tail(built.stderr.utf8()?, 2000)}"
    return Ok(Checked(seed: seed, skipped: false, report: report))
  }
  guard let want = run_exe(settings, reference)? else {
    source.remove()?
    reference.remove()?
    return Ok(Checked(seed: seed, skipped: true, report: ""))
  }
  var problems: List[Str] = []
  var unoptimized: Exe? = null
  var tried_unoptimized = false

  for opt in settings.opts {
    let parts = opt.split("+")
    let level = parts[0]
    var flags = [f"-Copt-level={level}"]
    var environment: Map[Str] = {}
    var unset = ["FORGE_LTO"]
    for extra in parts[1..] {
      if extra == "lto" {
        environment["FORGE_LTO"] = "1"
        unset = []
      } else {
        flags += [f"-Ctarget-feature=+{extra}"]
      }
    }
    let exe = fp"{out}/g{seed}-forge{opt}{ext}"
    let argv = [@tgt, f"-Zcodegen-backend={settings.plugin}", @flags, source.display(), "-o", exe.display()]
    let forged = compile(argv, environment, unset)?
    if forged.code != 0 {
      problems += [f"seed {seed} O{opt}: Forge build failed\n{measure.tail(forged.stderr.utf8()?, 1500)}"]
      continue
    }
    if wasm {
      let why = wasm_invalid(exe)?
      if why != "" {
        problems += [f"seed {seed} O{opt}: WebAssembly.validate rejects the module: {why}"]
        exe.remove()?
        continue
      }
    }
    let ran = run_exe(settings, exe)?
    guard let got = ran else {
      if level == "0" {
        print f"seed {seed} O{opt}: skipped, runs longer than {settings.timeout} s"
        io.flush_stdout()?
      } else {
        problems += [f"seed {seed} O{opt}: Forge binary timed out after {settings.timeout} s (possible infinite-loop miscompile)"]
      }
      exe.remove()?
      continue
    }
    if got.stdout != want.stdout or got.code != want.code {
      if !tried_unoptimized {
        tried_unoptimized = true
        let arbiter = fp"{out}/g{seed}-llvm0{ext}"
        if reference_build(with_target, "0", source, arbiter)?.code == 0 {
          unoptimized = run_exe(settings, arbiter)?
        }
        arbiter.remove()?
      }
      let zero = unoptimized
      if zero != null and zero.code == got.code and zero.stdout == got.stdout {
        print f"seed {seed} O{opt}: matches LLVM -O0, not LLVM -O2 (LLVM -O2 miscompiles)"
        io.flush_stdout()?
        exe.remove()?
        continue
      }
      let mismatches = differing(want.stdout.utf8()?, got.stdout.utf8()?)
      problems += [f"seed {seed} O{opt}: output differs (exit {want.code} vs {got.code})\n{mismatches}{measure.tail(got.stderr.utf8()?, 500)}"]
    }
    exe.remove()?
  }
  if !problems.is_empty() {
    fp"{out}/fail-{seed}.rs".write(source.read_text()?)?
  }
  source.remove()?
  reference.remove()?
  Checked(seed: seed, skipped: false, report: problems.join("\n"))
}

let script = process.script_path()?.resolve()?
let root = script.parent().parent()
let halves = cpu.count() / 2
let parsed = options.parse(
  args,
  {
    seeds: {form: "--seeds SEEDS", default: "0:100", help: "first:end"},
    seed: {form: "--seed SEED", default: ""},
    show: {form: "--print", default: false},
    opts: {form: "--opts OPTS", default: "0 1 2 3"},
    target: {form: "--target TARGET", default: ""},
    jobs: {form: "--jobs JOBS", default: if halves > 1 { halves } else { 1 }},
    plugin: {form: "--plugin PLUGIN", default: f"{root}/target-plugin/release/librustc_codegen_forge.dylib"},
  },
  "tests/torture_gen.xsh",
)?.require(Options)?
let pointer = if is_wasm(parsed.target) { 32 } else { 64 }

if parsed.seed != "" and parsed.show {
  let text = program(parsed.seed as Int, pointer)
  io.write_stdout(text)?
  exit 0
}

var first = 0
var end = 0
if parsed.seed != "" {
  first = parsed.seed as Int
  end = first + 1
} else {
  let bounds = parsed.seeds.split(":")
  first = bounds[0] as Int
  end = bounds[1] as Int
}
let suffix = if parsed.target == "" { "" } else { f"-{parsed.target}" }
let out = fp"{root}/target-tests/torture-gen{suffix}"
out.mkdir(parents: true)?
let toolchain = [line.split("\"")[1] for line in fp"{root}/rust-toolchain.toml".read_text()?.lines() if line.starts_with("channel")][0]
let settings = Settings(
  rustc: [f"{env.get("HOME")?}/.cargo/bin/rustc", f"+{toolchain}", "--edition=2021", "-Cdebuginfo=0", "-Coverflow-checks=on"],
  root: root,
  out: out,
  target: parsed.target,
  opts: parsed.opts.words(),
  plugin: parsed.plugin,
  timeout: env.get_or("TORTURE_TIMEOUT", "30")? as Int,
)

var fails = 0
var skipped = 0
var next = first
while next < end {
  let stop = if next + parsed.jobs * 4 < end { next + parsed.jobs * 4 } else { end }
  var programs: List[Program] = []
  for seed in range(stop - next) {
    programs += [Program(seed: next + seed, source: program(next + seed, pointer))]
  }
  let checked = programs |> par-map(jobs: parsed.jobs) { |item| check(settings, item) }
  for attempt in checked {
    let result = attempt?
    if result.skipped {
      skipped += 1
    } else if result.report != "" {
      fails += 1
      print $result.report
    }
  }
  io.flush_stdout()?
  next = stop
}
print f"{end - first} programs, {fails} failing, {skipped} skipped (LLVM's build runs longer than {settings.timeout} s)"
exit 1 when fails > 0
