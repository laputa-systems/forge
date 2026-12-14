##! Time binaries inside the Linux container, for compare.xsh.
##!
##! Runs each binary RUNS times, interleaved, and prints one JSON record per
##! binary in the order given: the least user+system CPU seconds, the base64 of
##! stdout followed by the end of stderr, and the first nonzero exit status
##! (negative for a signal).
##!
##! Usage: scripts/linux/timer.xsh RUNS COUNT BINARY... [PROGRAM-ARGS...]

use measure

type Timing = {time: Float?, out: Str, code: Int}

const STDERR_KEPT = 500

let runs = args[0] as Int
let count = args[1] as Int
let binaries = args[2..2 + count]
let program_args = args[2 + count..]
var timings: List[Timing] = [Timing(time: null, out: "", code: 0) for _ in binaries]
for _ in range(runs) {
  for index in range(count) {
    let done = measure.measured([binaries[index], @program_args])?
    let earlier = timings[index]
    let kept = if done.stderr.len() > STDERR_KEPT { done.stderr[done.stderr.len() - STDERR_KEPT..] } else { done.stderr }
    let best = if earlier.time == null { done.cpu_s } else if done.cpu_s < earlier.time { done.cpu_s } else { earlier.time }
    timings[index] = Timing(
      time: best,
      out: bytes.concat([done.stdout, kept]).base64(),
      code: if earlier.code != 0 { earlier.code } else { done.code },
    )
  }
}
print (json.encode(timings)?)
