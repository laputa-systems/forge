use fprof

type Fixture = {name: Str, cfg_hash: Int, num_blocks: Int, lo: List[Int], hi: List[Int]}

pure fixture(name: Str, cfg_hash: Int, num_blocks: Int, values: List[Int]) -> Fixture {
  Fixture(name: name, cfg_hash: cfg_hash, num_blocks: num_blocks, lo: values, hi: [0 for _ in values])
}

proc make_fprof(fixtures: List[Fixture]) -> Result[Bytes] {
  var records: List[fprof.Function] = []
  var lo: List[Int] = []
  var hi: List[Int] = []
  for item in fixtures {
    records += [
      fprof.Function(
        name: bytes.from_text(item.name),
        cfg_hash: bytes.concat([bytes.pack_le(item.cfg_hash, 4)?, bytes.pack_le(0, 4)?]),
        num_blocks: item.num_blocks,
        num_counters: item.lo.len(),
        counter_offset: lo.len(),
      ),
    ]
    lo += item.lo
    hi += item.hi
  }
  fprof.encode(records, fprof.Counters(lo: lo, hi: hi), fprof.encode_meta(records)?)
}

proc merges_same_and_distinct_modules_with_saturation(root: Path) {
  let p1 = fp"{root}/a.fprof"
  let p2 = fp"{root}/b.fprof"
  let p3 = fp"{root}/c.fprof"
  let out = fp"{root}/out/merged.fprof"

  let near_max = Fixture(name: "fn_hot", cfg_hash: 17, num_blocks: 3, lo: [10, fprof.U32_MAX - 2], hi: [0, fprof.U32_MAX])
  p1.write(make_fprof([near_max, fixture("fn_cold", 34, 2, [0])])?)?
  p2.write(make_fprof([fixture("fn_hot", 17, 3, [5, 10]), fixture("fn_cold", 34, 2, [0])])?)?
  p3.write(make_fprof([fixture("fn_other", 51, 4, [7, 8])])?)?

  let stats = fprof.merge_profiles([p1, p2, p3], out)?
  assert stats.files_merged == 3, "files merged"
  assert stats.funcs == 3, "functions"
  assert stats.hot_funcs == 2, "hot functions"
  assert stats.counters == 5, "counters"
  let written = out.read_bytes()?
  assert written[written.len() - 8..] == bytes.from_text("1DNERPGF"), "trailer magic on disk"

  let merged = fprof.parse_raw(out.read_bytes()?, out.display())?
  let records = fprof.parse_metadata(merged.num_funcs, merged.meta, merged.counters.lo.len(), out.display())?
  var lo: Map[List[Int]] = {}
  var hi: Map[List[Int]] = {}
  for record in records {
    let start = record.counter_offset
    let end = start + record.num_counters
    let name = record.name.utf8()?
    lo[name] = merged.counters.lo[start..end]
    hi[name] = merged.counters.hi[start..end]
  }
  assert lo.get("fn_hot")? == [15, fprof.U32_MAX], "fn_hot low halves"
  assert hi.get("fn_hot")? == [0, fprof.U32_MAX], "fn_hot high halves"
  assert lo.get("fn_cold")? == [0] and hi.get("fn_cold")? == [0], "fn_cold"
  assert lo.get("fn_other")? == [7, 8] and hi.get("fn_other")? == [0, 0], "fn_other"
}

proc rejects_corrupt_crc_and_tmp_leftovers(root: Path) {
  let raw = make_fprof([fixture("f", 1, 1, [1])])?
  let flipped = bytes.from_ints([255 - (raw.byte_at(24) ?? 0)])?
  let bad = fp"{root}/bad.fprof"
  bad.write(bytes.concat([raw[..24], flipped, raw[25..]]))?
  match fprof.merge_profiles([bad], fp"{root}/out.fprof") {
    Ok(_) => assert false, "a corrupt CRC32 was accepted"
    Err(error) => assert "CRC32 mismatch" in error.message, error.message
  }

  bad.remove()?
  fp"{root}/.tmp-partial".write("x")?
  match fprof.collect_inputs(root) {
    Ok(_) => assert false, "a temporary file was accepted"
    Err(error) => assert "incomplete temporary" in error.message, error.message
  }
}

proc main_rejects_all_zero_profile(root: Path) {
  fp"{root}/zero.fprof".write(make_fprof([fixture("cold_only", 1, 2, [0, 0])])?)?
  let xsh = applet.current_exe()?
  let script = fp"{process.script_path()?.parent()}/merge-fprof.xsh"
  let out = run.capture --text $xsh $script -- $root fp"{root}/merged.fprof"
  assert out.status.exit_code()? == 1, out.stderr
}

proc collects_profiles_from_subdirectories_like_the_loader(root: Path) {
  let top = fp"{root}/top.fprof"
  let nested = fp"{root}/nested/deep/nested.fprof"
  nested.parent().mkdir(parents: true)?
  top.write(make_fprof([fixture("top_fn", 1, 1, [1])])?)?
  nested.write(make_fprof([fixture("nested_fn", 2, 1, [2])])?)?
  fp"{root}/nested/notes.txt".write("not a profile")?
  let found = [item.display() for item in fprof.collect_inputs(root)?] |> sort()
  let expected = [top.display(), nested.display()] |> sort()
  assert found == expected, found.join(", ")
}

proc rejects_temporary_profiles_in_subdirectories(root: Path) {
  fp"{root}/nested".mkdir()?
  fp"{root}/nested/.tmp-partial".write("x")?
  match fprof.collect_inputs(root) {
    Ok(_) => assert false, "a temporary file was accepted"
    Err(error) => assert "incomplete temporary" in error.message, error.message
  }
}

tempdir root {
  merges_same_and_distinct_modules_with_saturation(root)?
}
tempdir root {
  rejects_corrupt_crc_and_tmp_leftovers(root)?
}
tempdir root {
  main_rejects_all_zero_profile(root)?
}
tempdir root {
  collects_profiles_from_subdirectories_like_the_loader(root)?
}
tempdir root {
  rejects_temporary_profiles_in_subdirectories(root)?
}
print "merge-fprof: 5 tests passed"
