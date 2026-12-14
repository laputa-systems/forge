##! Running one command with captured output and the CPU time of its whole process tree.

## What a finished command did. `code` is negative for a death by signal.
export type Measured = {code: Int, stdout: Bytes, stderr: Bytes, cpu_s: Float, wall_s: Float}

## Runs `argv` in `cwd`, after removing `unset` from and adding `environment` to the environment.
export proc measured(
  argv: List[Str],
  cwd: Path = p".",
  environment: Map[Str] = {},
  unset: List[Str] = [],
  timeout: Duration = 1000000000ms,
) -> Result[Measured, Error] {
  var words: List[Str] = []
  if !environment.is_empty() or !unset.is_empty() {
    words = ["env"]
    for name in unset {
      words += ["-u", name]
    }
    for {key, value} in environment {
      words += [f"{key}={value}"]
    }
  }
  words += argv
  let program = words[0]
  tempdir scratch {
    let out = fp"{scratch}/stdout"
    let err = fp"{scratch}/stderr"
    let plan = process.command_argv(program, words, cwd: cwd, stdout: out, stderr: err, timeout: timeout)
    let timing = time.measure(plan)?
    var code = 0
    if timing.status.signaled() {
      code = -timing.status.signal_number()?
    } else if timing.status.exited() {
      code = timing.status.exit_code()?
    } else {
      fail f"could not run {program}"
    }
    Measured(
      code: code,
      stdout: out.read_bytes()?,
      stderr: err.read_bytes()?,
      cpu_s: (timing.user_ns + timing.system_ns).float() / 1000000000.0,
      wall_s: timing.wall_ns.float() / 1000000000.0,
    )
  }
}

## The last `count` characters of `text`.
export pure tail(text: Str, count: Int) -> Str {
  let length = text.count_chars()
  if length > count { text[length - count..] } else { text }
}

## The last line of `text` with anything in it, or `?`.
export pure last_line(text: Str) -> Str {
  let lines = text.trim().lines()
  if lines.is_empty() { "?" } else { lines[lines.len() - 1] }
}
