proc main() [io, error] {
  let target = "aarch64-apple-darwin"
  let revision = e"RELEASE_SHA"?
  run scripts/release/buildlib.sh $target dist
  run scripts/release/verify-archives.sh dist $revision $target
}
