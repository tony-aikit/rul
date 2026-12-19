#!/usr/bin/env bash
# Check the abstract Rul safety models with the real AnTT proof checker from
# anthropics/rattle at the pinned commit. Requires network only on first setup;
# building AnTT takes roughly 15 minutes and several GiB of RAM/disk.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
project_dir="$repo_root/formal/rul-assurance"
rattle_dir="${RATTLE_DIR:-$project_dir/.deps/rattle}"
rattle_repo="https://github.com/anthropics/rattle.git"
rattle_pin="3237c1496bb7566637d2bacf51c67d8c984d4e56"
toolchain="nightly-2026-08-15"

if [[ ! -d "$rattle_dir/.git" && ! -f "$rattle_dir/.git" ]]; then
  mkdir -p "$(dirname "$rattle_dir")"
  git init -q "$rattle_dir"
  git -C "$rattle_dir" remote add origin "$rattle_repo"
  git -C "$rattle_dir" fetch --depth 1 origin "$rattle_pin"
  git -C "$rattle_dir" -c advice.detachedHead=false checkout --detach FETCH_HEAD
fi

actual_commit="$(git -C "$rattle_dir" rev-parse HEAD)"
if [[ "$actual_commit" != "$rattle_pin" ]]; then
  echo "error: $rattle_dir is at $actual_commit; expected pinned Rattle commit $rattle_pin" >&2
  echo "Set RATTLE_DIR to a checkout of anthropics/rattle at $rattle_pin." >&2
  exit 1
fi

antt_bin="${RATTLE_ANTT_BIN:-$rattle_dir/antt/target/release/antt}"
if [[ ! -x "$antt_bin" ]]; then
  echo "[rattle-assurance] building AnTT ($toolchain) from $rattle_dir/antt (about 15 min)..." >&2
  (
    cd "$rattle_dir/antt"
    cargo "+$toolchain" build --release --locked -p antt
  )
  antt_bin="$rattle_dir/antt/target/release/antt"
fi

cache_dir="$(mktemp -d "${TMPDIR:-/tmp}/rul-antt-cache.XXXXXX")"
cleanup() {
  rm -rf -- "$cache_dir"
}
trap cleanup EXIT

echo "[rattle-assurance] checking $project_dir/src with $antt_bin" >&2
echo "[rattle-assurance] verification toolchain: anthropics/rattle@$rattle_pin / AnTT $toolchain" >&2
ANTT_CACHE_DIR="$cache_dir" "$antt_bin" check --no-cache "$project_dir/src"
