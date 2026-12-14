use fprof

proc merge(source: Path, output: Path) -> Result[Int] {
  let stats = fprof.merge_profiles(fprof.collect_inputs(source)?, output)?
  if stats.funcs == 0 or stats.hot_funcs == 0 {
    eprint f"merge-fprof: merged profile has no hot functions ({stats.hot_funcs}/{stats.funcs})"
    return 1
  }
  print f"merge-fprof: merged {stats.files_merged} file(s) -> {output.display()} ({stats.bytes} bytes, {stats.funcs} fns, {stats.hot_funcs} hot, {stats.counters} counters)"
  0
}

if args.len() != 2 {
  eprint f"usage: {process.script_path()?.display()} <input-dir-or-file> <output.fprof>"
  exit 2
}
match merge(fp"{args[0]}", fp"{args[1]}") {
  Ok(status) => exit status
  Err(error) => {
    eprint f"merge-fprof: {error.message}"
    exit 1
  }
}
