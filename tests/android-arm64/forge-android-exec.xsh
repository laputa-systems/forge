##! Run one target executable under adb shell and preserve its exit status.

pure quote(word: Str, plain: Regex) -> Str {
  if plain.matches(word) {
    word
  } else {
    "'" + word.replace("'", with: "'\"'\"'") + "'"
  }
}

let plain = regex.compile("^[A-Za-z0-9_@%+=:,./-]+$")?
let serial = env.get("ANDROID_SERIAL")?
let remote = (run.text adb -s $serial shell "mktemp -d /data/local/tmp/forge-run.XXXXXX").trim()
if !regex.compile("^/data/local/tmp/forge-run\\.[A-Za-z0-9]+$")?.matches(remote) {
  eprint f"unexpected Android temporary directory '{remote}'"
  exit 1
}
var code = 0
{
  let discard = f"rm -r {quote(remote, plain)}"
  defer {
    run adb -s $serial shell $discard
  }
  let binary = args[0]
  let destination = f"{remote}/test"
  run adb -s $serial push $binary $destination >& 2
  let words = ["./test", @args[1..]]
  let command = f"cd {quote(remote, plain)} && chmod 700 test && exec " + [quote(word, plain) for word in words].join(" ")
  let status = run.status adb -s $serial shell -T $command
  code = status.shell_code()?
}
exit code
