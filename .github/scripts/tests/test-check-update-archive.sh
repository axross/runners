#!/usr/bin/env bash
# runs check-update-archive.sh, the entry rules that merge-checks.yaml's update-feed-pack
# job and verify-macos's test-signed-dmg.sh share, against archives made with the
# system's tar, and produces each refusal: a file that is not an archive, an archive
# with no entry, an entry outside Marshal.app/ (a file, and a folder whose name only
# begins like it), an AppleDouble entry (a file, and a folder on the way), and an entry
# that climbs out of the folder (in the middle of the path and at its end), and a link
# entry (a symbolic link, and a hard link). names that only contain `._` or `..` inside a
# component pass, and so does a plain Marshal.app, so no refusal is shown for a rule that
# is wider than it says. a missing file and the wrong number of arguments are refused as
# well. every case checks the exit status and the cause the script names.
set -euo pipefail

script="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/check-update-archive.sh"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT

# tar is called through SYSTEM_BIN, as the script calls it.
mkdir "${work}/bin"
ln -s "$(command -v tar)" "${work}/bin/tar"

failures=0

# archive <name> <path>...: the archive ${work}/<name>.tar.gz of a Marshal.app with a
# few files and, for each path, one more file stored under that name, `..` kept.
archive() {
  local name="$1" folder path index=0 extra=() transforms=()
  shift
  folder="${work}/${name}-source"
  mkdir -p "${folder}/Marshal.app/Contents/MacOS"
  printf 'plist\n' >"${folder}/Marshal.app/Contents/Info.plist"
  printf 'binary\n' >"${folder}/Marshal.app/Contents/MacOS/marshal-app"
  for path in "$@"; do
    printf 'extra\n' >"${folder}/extra-${index}"
    extra+=("extra-${index}")
    transforms+=(--transform "s,^extra-${index}\$,${path},")
    index=$((index + 1))
  done
  tar -czf "${work}/${name}.tar.gz" -P ${transforms[@]+"${transforms[@]}"} -C "$folder" Marshal.app ${extra[@]+"${extra[@]}"} 2>/dev/null
}

# link_archive <name> <kind>: the archive ${work}/<name>.tar.gz of a Marshal.app that
# also holds `link`, a symbolic link to /tmp when <kind> is symbolic, and otherwise a
# second name of a file, which tar stores as a hard link.
link_archive() {
  local name="$1" kind="$2" folder="${work}/${1}-source"
  mkdir -p "${folder}/Marshal.app/Contents"
  printf 'plist\n' >"${folder}/Marshal.app/Contents/Info.plist"
  if [[ "$kind" == symbolic ]]; then
    ln -s /tmp "${folder}/Marshal.app/link"
  else
    ln "${folder}/Marshal.app/Contents/Info.plist" "${folder}/Marshal.app/link"
  fi
  tar -czf "${work}/${name}.tar.gz" -C "$folder" Marshal.app
}

# expect <case> <exit status> <text the output must contain> <script arguments...>
expect() {
  local name="$1" want_status="$2" want_text="$3" output status=0
  shift 3
  output="$(SYSTEM_BIN="${work}/bin" bash "$script" "$@" 2>&1)" || status=$?
  if [[ $status -ne $want_status ]]; then
    echo "FAIL ${name}: exit ${status}, expected ${want_status}: ${output}" >&2
    failures=$((failures + 1))
  elif [[ "$output" != *"$want_text"* ]]; then
    echo "FAIL ${name}: the output does not contain '${want_text}': ${output}" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${name}"
  fi
}

archive plain
expect "an archive of one Marshal.app passes" 0 "no entry of the update archive climbs out of the folder" "${work}/plain.tar.gz"

archive dotted Marshal.app/Contents/Resources/icon._small Marshal.app/Contents/Resources/v1..2.txt Marshal.app/Contents/Resources/_x
expect "names that only contain ._ or .. inside a component pass" 0 "no entry of the update archive climbs out of the folder" "${work}/dotted.tar.gz"

printf 'not an archive\n' >"${work}/garbage.tar.gz"
expect "a file that is not an archive" 1 "tar cannot list the update archive" "${work}/garbage.tar.gz"

tar -czf "${work}/empty.tar.gz" -T /dev/null
expect "an archive that holds no entries" 1 "the update archive holds no entries" "${work}/empty.tar.gz"

archive outside README
expect "an entry outside Marshal.app/" 1 "entries that do not start with Marshal.app/: README" "${work}/outside.tar.gz"

archive lookalike Marshal.application/Contents/x
expect "a folder whose name only begins like Marshal.app" 1 "entries that do not start with Marshal.app/: Marshal.application/Contents/x" "${work}/lookalike.tar.gz"

archive appledouble Marshal.app/Contents/._Info.plist
expect "an AppleDouble file" 1 "the update archive has AppleDouble entries: Marshal.app/Contents/._Info.plist" "${work}/appledouble.tar.gz"

archive appledouble-folder Marshal.app/Contents/._meta/data
expect "an AppleDouble folder on the way to a file" 1 "the update archive has AppleDouble entries: Marshal.app/Contents/._meta/data" "${work}/appledouble-folder.tar.gz"

archive climbing-middle Marshal.app/../escaped
expect "an entry that climbs out in the middle of its path" 1 "entries that climb out of the folder: Marshal.app/../escaped" "${work}/climbing-middle.tar.gz"

archive climbing-end Marshal.app/Contents/..
expect "an entry that ends in .." 1 "entries that climb out of the folder: Marshal.app/Contents/.." "${work}/climbing-end.tar.gz"

link_archive symlink-entry symbolic
expect "a symbolic link entry" 1 "the update archive has link entries: lrwx" "${work}/symlink-entry.tar.gz"

link_archive hardlink-entry hard
expect "a hard link entry" 1 "the update archive has link entries: h" "${work}/hardlink-entry.tar.gz"

expect "a file that does not exist" 1 "is not a file" "${work}/absent.tar.gz"
expect "no argument" 2 "Usage: check-update-archive.sh <update archive>" 
expect "two arguments" 2 "Usage: check-update-archive.sh <update archive>" "${work}/plain.tar.gz" "${work}/plain.tar.gz"

if [[ $failures -ne 0 ]]; then
  echo "${failures} update archive check case(s) failed." >&2
  exit 1
fi
echo "All update archive check cases passed."
