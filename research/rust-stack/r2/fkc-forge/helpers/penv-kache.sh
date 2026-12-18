# penv-kache.sh STATE_DIR: private kache env (no daemon is started by 'artifact')
_d=$1
mkdir -p "$_d/cache" "$HOME/.s/rsr-fkc-forge/r-$(basename "$_d")"
: >"$_d/kache.toml"
export KACHE_CACHE_DIR="$_d/cache" KACHE_RUNTIME_DIR="$HOME/.s/rsr-fkc-forge/r-$(basename "$_d")" KACHE_SOCKET_PATH="$HOME/.s/rsr-fkc-forge/r-$(basename "$_d")/d.sock" KACHE_CONFIG="$_d/kache.toml" KACHE_HOST_CONFIG=
export FORGE_ARTIFACT_PROVIDER=$PEXE KACHE_TRUSTED_BACKENDS=${TRUST:-forge:llvm,$BID}
