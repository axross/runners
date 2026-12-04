#!/usr/bin/env bash
# checks the entries of the Mac update archive, the one rule set that merge-checks.yaml's
# update-feed-pack job and release.yaml's verify-macos job, through test-signed-dmg.sh,
# both hold an archive to:
#   - the archive lists at least one entry;
#   - every entry starts with Marshal.app/;
#   - no path component of an entry starts with `._` (an AppleDouble entry);
#   - no path component of an entry is `..`;
#   - no entry is a link, symbolic or hard.
# the updater drops the first path component of each entry unchecked, joins the rest of
# the path and unpacks it, so an entry that does not start with Marshal.app/ or that
# climbs out with `..` would write outside the app, and so would an entry under a
# symbolic link that an earlier entry created. the signed app holds no link, so none is
# allowed, rather than judged by where it points. the tests are in
# tests/test-check-update-archive.sh. tar is called through SYSTEM_BIN, whose default is
# the macOS path, and macOS ships bash 3.2, so this uses nothing newer. see
# docs/marshal-cli/release-artifacts.md.
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "Usage: check-update-archive.sh <update archive>" >&2
  exit 2
fi
archive="$1"

: "${SYSTEM_BIN:=/usr/bin}"

fail() {
  echo "FAILED: $*" >&2
  exit 1
}

ok() {
  echo "ok   $*"
}

[[ -f "$archive" ]] || fail "${archive} is not a file"
entries="$("$SYSTEM_BIN/tar" -tzf "$archive")" || fail "tar cannot list the update archive"
[[ -n "$entries" ]] || fail "the update archive holds no entries"
outside="$(grep -v -E '^Marshal\.app/' <<<"$entries" | head -n 3 | tr '\n' ' ' || true)"
[[ -z "$outside" ]] || fail "the update archive has entries that do not start with Marshal.app/: ${outside}"
ok "every entry of the update archive starts with Marshal.app/"
metadata="$(grep -E '(^|/)\._' <<<"$entries" | head -n 3 | tr '\n' ' ' || true)"
[[ -z "$metadata" ]] || fail "the update archive has AppleDouble entries: ${metadata}"
ok "the update archive has no AppleDouble entry"
climbing="$(grep -E '(^|/)\.\.(/|$)' <<<"$entries" | head -n 3 | tr '\n' ' ' || true)"
[[ -z "$climbing" ]] || fail "the update archive has entries that climb out of the folder: ${climbing}"
ok "no entry of the update archive climbs out of the folder"
# the long listing opens each line with the entry's type: l for a symbolic link, h for a
# hard link (GNU tar and bsdtar both).
types="$("$SYSTEM_BIN/tar" -tvzf "$archive")" || fail "tar cannot list the update archive's entry types"
links="$(grep -E '^[lh]' <<<"$types" | head -n 3 | tr '\n' ' ' || true)"
[[ -z "$links" ]] || fail "the update archive has link entries: ${links}"
ok "the update archive has no link entry"
