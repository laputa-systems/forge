##! Reading, merging and writing Forge `.fprof` profiles.
error FprofError = Invalid

## Unsigned 64-bit counters, split into 32-bit halves.
export type Counters = {lo: List[Int], hi: List[Int]}

## A validated profile.
export type Profile = {num_funcs: Int, meta_crc: Int, meta: Bytes, counters: Counters}

## One function record of the metadata table.
export type Function = {name: Bytes, cfg_hash: Bytes, num_blocks: Int, num_counters: Int, counter_offset: Int}

## What a merge wrote.
export type Stats = {files_merged: Int, funcs: Int, hot_funcs: Int, counters: Int, bytes: Int}

## An unsigned 64-bit FNV-1a value.
export type Checksum = {lo: Int, hi: Int}

type Merged = {name: Bytes, cfg_hash: Bytes, num_blocks: Int, counters: Counters}

## The first four bytes of a profile.
export const MAGIC = "FGPR"
## The profile format version.
export const VERSION = 1
const HEADER_SIZE = 24
const TRAILER_SIZE = 16
const TRAILER_MAGIC_LO = 1162757169
const TRAILER_MAGIC_HI = 1179078738
const TWO32 = 4294967296
## The largest value of a counter half.
export const U32_MAX = 4294967295

pure hex_digits(value: Int, width: Int) -> Str {
  const DIGITS = "0123456789abcdef"
  var rest = value
  var out = ""
  for _ in range(width) {
    let digit = rest % 16
    out = DIGITS[digit..digit + 1] + out
    rest /= 16
  }
  out
}

pure fnv1a(words: Counters) -> Checksum {
  var lo = 2216829733
  var hi = 3421674724
  let low = words.lo
  let high = words.hi
  for i in range(low.len()) {
    let word_lo = low[i]
    let word_hi = high[i]
    let mixed_lo = lo.bit_or(word_lo) - lo.bit_and(word_lo)
    let mixed_hi = hi.bit_or(word_hi) - hi.bit_and(word_hi)
    let product = mixed_lo * 435
    lo = product % TWO32
    hi = (mixed_hi * 435 + mixed_lo * 256 + product / TWO32) % TWO32
  }
  {lo, hi}
}

proc u32(value: Int) -> Result[Bytes] {
  bytes.pack_le(value, 4)
}

proc encode_counters(words: Counters) -> Result[Bytes] {
  let low = words.lo
  let high = words.hi
  var chunks: List[Bytes] = []
  for i in range(low.len()) {
    chunks += [bytes.pack_le(low[i], 4)?, bytes.pack_le(high[i], 4)?]
  }
  bytes.concat(chunks)
}

## Serializes a profile from its records, counters and metadata table.
export proc encode(records: List[Function], words: Counters, meta: Bytes) -> Result[Bytes, Error] {
  let checksum = fnv1a(words)
  bytes.concat([
    bytes.from_text(MAGIC),
    u32(VERSION)?,
    u32(records.len())?,
    u32(words.lo.len())?,
    u32(meta.len())?,
    u32(hash.crc32(meta))?,
    meta,
    encode_counters(words)?,
    u32(checksum.lo)?,
    u32(checksum.hi)?,
    u32(TRAILER_MAGIC_LO)?,
    u32(TRAILER_MAGIC_HI)?,
  ])
}

## Serializes the metadata table.
export proc encode_meta(records: List[Function]) -> Result[Bytes, Error] {
  var parts: List[Bytes] = []
  for record in records {
    parts += [
      record.cfg_hash,
      u32(record.num_blocks)?,
      u32(record.num_counters)?,
      u32(record.counter_offset)?,
      u32(record.name.len())?,
      record.name,
    ]
  }
  bytes.concat(parts)
}

proc word(data: Bytes, offset: Int) -> Result[Int] {
  bytes.unpack_le(data[offset..offset + 4], 4)
}

## Validates a profile and returns its contents.
export proc parse_raw(data: Bytes, label: Str) -> Result[Profile, Error] {
  if data.len() < HEADER_SIZE + TRAILER_SIZE {
    return Err(FprofError.Invalid(f"{label}: truncated profile ({data.len()} bytes)"))
  }
  if data[..4] != bytes.from_text(MAGIC) {
    return Err(FprofError.Invalid(f"{label}: invalid magic {data[..4].dump(format: "hex-u8")} (expected {MAGIC})"))
  }

  let version = word(data, 4)?
  let num_funcs = word(data, 8)?
  let total_counters = word(data, 12)?
  let meta_len = word(data, 16)?
  let meta_crc = word(data, 20)?
  if version != VERSION {
    return Err(FprofError.Invalid(f"{label}: unsupported version {version} (expected {VERSION})"))
  }

  let meta_end = HEADER_SIZE + meta_len
  let counters_end = meta_end + total_counters * 8
  let expected_len = counters_end + TRAILER_SIZE
  if data.len() != expected_len {
    return Err(FprofError.Invalid(f"{label}: size mismatch (got {data.len()}, expected {expected_len})"))
  }

  let meta = data[HEADER_SIZE..meta_end]
  let actual_crc = hash.crc32(meta)
  if actual_crc != meta_crc {
    return Err(FprofError.Invalid(f"{label}: metadata CRC32 mismatch (0x{hex_digits(actual_crc, 8)} != 0x{hex_digits(meta_crc, 8)})"))
  }

  let checksum_lo = word(data, counters_end)?
  let checksum_hi = word(data, counters_end + 4)?
  let magic_lo = word(data, counters_end + 8)?
  let magic_hi = word(data, counters_end + 12)?
  if magic_lo != TRAILER_MAGIC_LO or magic_hi != TRAILER_MAGIC_HI {
    return Err(FprofError.Invalid(f"{label}: invalid trailer magic 0x{hex_digits(magic_hi, 8)}{hex_digits(magic_lo, 8)}"))
  }

  let counters = Counters(
    lo: [bytes.unpack_le(data, 4, offset: meta_end + i * 8)? for i in range(total_counters)],
    hi: [bytes.unpack_le(data, 4, offset: meta_end + i * 8 + 4)? for i in range(total_counters)],
  )
  let actual = fnv1a(counters)
  if actual.lo != checksum_lo or actual.hi != checksum_hi {
    return Err(FprofError.Invalid(
      f"{label}: counter FNV-1a mismatch (0x{hex_digits(actual.hi, 8)}{hex_digits(actual.lo, 8)} != 0x{hex_digits(checksum_hi, 8)}{hex_digits(checksum_lo, 8)})",
    ))
  }

  Profile(num_funcs: num_funcs, meta_crc: meta_crc, meta: meta, counters: counters)
}

## Decodes the metadata table.
export proc parse_metadata(num_funcs: Int, meta: Bytes, total_counters: Int, label: Str) -> Result[List[Function], Error] {
  var records: List[Function] = []
  var offset = 0
  let end = meta.len()
  for index in range(num_funcs) {
    if offset + 24 > end {
      return Err(FprofError.Invalid(f"{label}: truncated metadata record {index}"))
    }
    let cfg_hash = meta[offset..offset + 8]
    let num_blocks = word(meta, offset + 8)?
    let num_counters = word(meta, offset + 12)?
    let counter_offset = word(meta, offset + 16)?
    let name_len = word(meta, offset + 20)?
    offset += 24
    if offset + name_len > end {
      return Err(FprofError.Invalid(f"{label}: truncated function name at record {index}"))
    }
    if counter_offset + num_counters > total_counters {
      return Err(FprofError.Invalid(f"{label}: counter range out of bounds at record {index}"))
    }
    let name = meta[offset..offset + name_len]
    offset += name_len
    records += [Function(name: name, cfg_hash: cfg_hash, num_blocks: num_blocks, num_counters: num_counters, counter_offset: counter_offset)]
  }
  if offset != end {
    return Err(FprofError.Invalid(f"{label}: trailing {end - offset} bytes in metadata table"))
  }
  records
}

pure add_saturating(left: Counters, right: Counters) -> Counters {
  let left_lo = left.lo
  let left_hi = left.hi
  let right_lo = right.lo
  let right_hi = right.hi
  let count = left_lo.len()
  let sums = [left_lo[i] + right_lo[i] for i in range(count)]
  let highs = [left_hi[i] + right_hi[i] + sums[i] / TWO32 for i in range(count)]
  Counters(
    lo: [if highs[i] > U32_MAX { U32_MAX } else { sums[i] % TWO32 } for i in range(count)],
    hi: [if highs[i] > U32_MAX { U32_MAX } else { highs[i] } for i in range(count)],
  )
}

pure slice_counters(words: Counters, offset: Int, count: Int) -> Counters {
  Counters(lo: words.lo[offset..offset + count], hi: words.hi[offset..offset + count])
}

proc read_profile(input: Path) -> Result[Profile, Error] {
  parse_raw(input.read_bytes()?, input.display())
}

## Merges profiles into `output` atomically.
export proc merge_profiles(inputs: List[Path], output: Path) -> Result[Stats, Error] {
  if inputs.is_empty() {
    return Err(FprofError.Invalid("no .fprof input files found"))
  }

  var groups: Map[List[Int]] = {}
  var modules: List[Profile] = []
  var labels: List[Str] = []
  var files_merged = 0
  let ordered = inputs |> sort-by { .display().replace("/", with: "\t") }
  let profiles = ordered |> par-map(jobs: 4) { |input| read_profile(input) }
  for index in range(ordered.len()) {
    let profile = profiles[index]?
    let identity = f"{profile.num_funcs} {profile.counters.lo.len()} {profile.meta.len()} {profile.meta_crc}"
    var members = groups.get(identity) ?? []
    var found = -1
    for id in members {
      if modules[id].meta == profile.meta {
        found = id
        break
      }
    }
    if found >= 0 {
      let previous = modules[found]
      modules[found] = Profile(
        num_funcs: previous.num_funcs,
        meta_crc: previous.meta_crc,
        meta: previous.meta,
        counters: add_saturating(previous.counters, profile.counters),
      )
    } else {
      members += [modules.len()]
      groups[identity] = members
      modules += [profile]
      labels += [ordered[index].display()]
    }
    files_merged += 1
  }

  var merged: Map[Merged] = {}
  var order: List[Str] = []
  for {key: _, value: members} in groups {
    order += [f"{id:010}" for id in members]
  }
  for text in order |> sort() {
    let id = text as Int
    let source_module = modules[id]
    for record in parse_metadata(source_module.num_funcs, source_module.meta, source_module.counters.lo.len(), labels[id])? {
      let cfg_lo = bytes.unpack_le(record.cfg_hash, 4)?
      let cfg_hi = bytes.unpack_le(record.cfg_hash, 4, offset: 4)?
      let key = f"{record.name.utf8()?}\0{cfg_hi:010}{cfg_lo:010}"
      let counters = slice_counters(source_module.counters, record.counter_offset, record.num_counters)
      if key not in merged {
        merged[key] = Merged(name: record.name, cfg_hash: record.cfg_hash, num_blocks: record.num_blocks, counters: counters)
      } else {
        let previous = merged.get(key)?
        if previous.num_blocks == record.num_blocks and previous.counters.lo.len() == record.num_counters {
          merged[key] = Merged(
            name: previous.name,
            cfg_hash: previous.cfg_hash,
            num_blocks: previous.num_blocks,
            counters: add_saturating(previous.counters, counters),
          )
        }
      }
    }
  }

  var records: List[Function] = []
  var out_lo: List[Int] = []
  var out_hi: List[Int] = []
  var hot_funcs = 0
  for {key: _, value: function} in merged {
    let words = function.counters
    if (words.lo |> any { . != 0 }) or (words.hi |> any { . != 0 }) {
      hot_funcs += 1
    }
    records += [
      Function(
        name: function.name,
        cfg_hash: function.cfg_hash,
        num_blocks: function.num_blocks,
        num_counters: words.lo.len(),
        counter_offset: out_lo.len(),
      ),
    ]
    out_lo += words.lo
    out_hi += words.hi
  }

  let blob = encode(records, Counters(lo: out_lo, hi: out_hi), encode_meta(records)?)?
  output.parent().mkdir(parents: true)?
  output.write_atomic(blob)?

  Stats(files_merged: files_merged, funcs: records.len(), hot_funcs: hot_funcs, counters: out_lo.len(), bytes: blob.len())
}

## The profiles under a file or directory, rejecting incomplete ones.
export proc collect_inputs(source: Path) -> Result[List[Path], Error] {
  if source.exists()? and source.is_file()? {
    return Ok([source])
  }
  if ! source.exists()? {
    return Err(FprofError.Invalid(f"input path does not exist: {source.display()}"))
  }

  var found: List[Path] = []
  var leftovers: List[Str] = []
  var pending = [entry.path for entry in fs.children(source, ordered: true)?]
  while !pending.is_empty() {
    let current = pending[0]
    pending = pending[1..]
    let name = current.name()
    let kind = fs.stat(current, follow_symlinks: false)?.kind
    if name.starts_with(".tmp-") {
      leftovers += [current.relative_to(source).display()]
    } else if kind == "dir" {
      pending = [entry.path for entry in fs.children(current, ordered: true)?] + pending
    } else if name.ends_with(".fprof") and name != ".fprof" and (current.is_file() ?? false) {
      found += [current]
    }
  }
  if !leftovers.is_empty() {
    return Err(FprofError.Invalid(f"found incomplete temporary profile files in {source.display()}: {leftovers.join(", ")}"))
  }
  found
}
