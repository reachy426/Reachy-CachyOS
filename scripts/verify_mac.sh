#!/usr/bin/env bash
# Run the Mac gates against a committed archive, never against the live checkout.
set -euo pipefail
if [[ $# -lt 2 || $# -gt 3 || ( $# == 3 && $3 != --freeze ) ]]; then
  printf 'Usage: bash scripts/verify_mac.sh /legacy/repo /absolute/python [--freeze]\n' >&2
  exit 2
fi
source_repo=$1
python=$2
[[ $python == /* && -x $python ]]
root=$(cd -- "$(dirname -- "$0")/.." && pwd)
revision=$(cat "$root/assets/v1/MAC_COMMIT")
[[ $revision =~ ^[0-9a-f]{40}$ ]] || { echo 'Invalid Mac commit pin' >&2; exit 1; }
printf 'Mac archive: %s\n' "$revision"
scratch=$(mktemp -d "${TMPDIR:-/tmp}/reachy-phase1.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
mkdir "$scratch/source" "$scratch/home" "$scratch/swift-home" "$scratch/tmp"
git --no-optional-locks -C "$source_repo" archive "$revision" | tar -xf - -C "$scratch/source"
cd "$scratch/source"
run_fake() {
  env -i HOME="$scratch/home" PATH="$PATH" TMPDIR="$scratch/tmp" PYTHONDONTWRITEBYTECODE=1 \
    DIALOGUE_LOG="$scratch/home/fixture.jsonl" DIALOGUE_MD="$scratch/home/fixture.md" "$python" "$@"
}

if [[ ${3:-} == --freeze ]]; then
  # A failed worker must not leave a partially refreshed projection in the checkout.
  output="$scratch/projection"
  run_fake "$root/scripts/freeze_mac.py" catalog "$revision" "$output" >"$scratch/catalog.log" 2>&1 &
  catalog=$!
  run_fake "$root/scripts/freeze_mac.py" bridge "$revision" "$output" >"$scratch/bridge.log" 2>&1 &
  bridge=$!
  status=0
  wait "$catalog" || { tail -n 12 "$scratch/catalog.log"; status=1; }
  wait "$bridge" || { tail -n 12 "$scratch/bridge.log"; status=1; }
  (( status == 0 )) || exit "$status"
  [[ $(cat "$root/assets/v1/MAC_COMMIT") == "$revision" ]] || { echo 'Mac pin changed during freeze' >&2; exit 1; }
  files=(assets/v1/settings.json assets/v1/glyphs.json contracts/v1/legacy-fixtures.json)
  for file in "${files[@]}"; do
    [[ -s "$output/$file" ]] || { echo "Missing projection: $file" >&2; exit 1; }
  done
  for file in "${files[@]}"; do
    cmp -s "$output/$file" "$root/$file" || mv "$output/$file" "$root/$file"
  done
  printf 'Inspect changes under assets/v1 and contracts/v1; legacy checkout untouched.\n'
  exit 0
fi

(run_fake scripts/check_file_size.py && run_fake scripts/gui_smoke.py) >"$scratch/python.log" 2>&1 &
python_gate=$!
(cd app-macos && env -i HOME="$scratch/swift-home" CFFIXED_USER_HOME="$scratch/swift-home" \
    PATH="$PATH" TMPDIR="$scratch/tmp" swift test --build-system native) >"$scratch/swift.log" 2>&1 &
swift_gate=$!
status=0
wait "$python_gate" || status=1
tail -n 12 "$scratch/python.log"
wait "$swift_gate" || { status=1; grep -E 'error:|recorded an issue' "$scratch/swift.log" | tail -n 20 || true; }
tail -n 12 "$scratch/swift.log"
exit "$status"
