#!/usr/bin/env bash
# runs assemble-release.sh against temporary directories, in both modes: the
# SHA256SUMS lines in their fixed order that sha256sum accepts (two for
# unsigned, five for signed, the feed last), and a refusal for each way the
# directory or a hash can be wrong, which both modes share. the signed mode
# also refuses a changed or misplaced disk image, update archive or latest.json, and each mode
# refuses the other's file set and the other's number of hashes. each case checks the exit
# status and the cause the script names, and a refusal also checks that no
# SHA256SUMS was left.
set -euo pipefail

script="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/assemble-release.sh"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT

version=1.2.3
windows="marshal-${version}-windows-x64.exe"
windows_msi="marshal-${version}-windows-x64.msi"
macos_dmg="marshal-${version}-macos-arm64.dmg"
macos_update="marshal-${version}-macos-arm64.app.tar.gz"

hash_of() {
  local line
  line="$(sha256sum "$1")"
  echo "${line%% *}"
}

# make_set <mode> <directory>: the mode's files, each with its own content.
make_set() {
  mkdir -p "$2"
  printf 'windows binary\n' >"$2/$windows"
  printf 'windows installer\n' >"$2/$windows_msi"
  if [[ "$1" == signed ]]; then
    printf 'mac disk image\n' >"$2/$macos_dmg"
    printf 'mac update archive\n' >"$2/$macos_update"
    printf '{"version":"%s"}\n' "$version" >"$2/latest.json"
  fi
}

failures=0

# expect <case> <exit status> <text the output must contain> <mode> <directory> <hash arguments...>
# runs the script on the version above, and for a refusal checks that the directory
# holds no SHA256SUMS afterwards.
expect() {
  local name="$1" want_status="$2" want_text="$3" mode="$4" directory="$5" output status=0
  shift 5
  output="$(bash "$script" "$mode" "$version" "$directory" "$@" 2>&1)" || status=$?
  if [[ $status -ne $want_status ]]; then
    echo "FAIL ${name}: exit ${status}, expected ${want_status}: ${output}" >&2
    failures=$((failures + 1))
  elif [[ "$output" != *"$want_text"* ]]; then
    echo "FAIL ${name}: the output does not contain '${want_text}': ${output}" >&2
    failures=$((failures + 1))
  elif [[ $want_status -ne 0 && -e "${directory}/SHA256SUMS" ]]; then
    echo "FAIL ${name}: the refusal left a SHA256SUMS behind" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${name}"
  fi
}

# hashes <mode> <directory>: the hashes in the order the script takes them.
hashes() {
  echo "$(hash_of "$2/$windows")" "$(hash_of "$2/$windows_msi")"
  if [[ "$1" == signed ]]; then
    hash_of "$2/$macos_dmg"
    hash_of "$2/$macos_update"
    hash_of "$2/latest.json"
  fi
}

# the mode's SHA256SUMS: one line per file, the executable, the MSI, the disk
# image, the update archive and then the feed.
sums_of() {
  printf '%s  %s\n' \
    "$(hash_of "$2/$windows")" "$windows" \
    "$(hash_of "$2/$windows_msi")" "$windows_msi"
  if [[ "$1" == signed ]]; then
    printf '%s  %s\n' \
      "$(hash_of "$2/$macos_dmg")" "$macos_dmg" \
      "$(hash_of "$2/$macos_update")" "$macos_update" \
      "$(hash_of "$2/latest.json")" latest.json
  fi
}

# a sha256sum that rejects the file the script just wrote.
mkdir -p "${work}/rejecting"
real_sha256sum="$(command -v sha256sum)"
cat >"${work}/rejecting/sha256sum" <<REJECTING
#!/usr/bin/env bash
if [[ "\${1:-}" == --check ]]; then
  echo "sha256sum: SHA256SUMS: no properly formatted checksum lines found" >&2
  exit 1
fi
exec "${real_sha256sum}" "\$@"
REJECTING
chmod +x "${work}/rejecting/sha256sum"

# the cases both modes share. every case's directory is named for the mode.
for mode in unsigned signed; do
  d="${work}/${mode}"
  if [[ "$mode" == signed ]]; then
    lines=5
  else
    lines=2
  fi

  make_set "$mode" "${d}/exact"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  expect "${mode}: the exact files" 0 "$windows_msi" "$mode" "${d}/exact" $(hashes "$mode" "${d}/exact")
  if [[ "$(cat "${d}/exact/SHA256SUMS")" != "$(sums_of "$mode" "${d}/exact")" ]]; then
    echo "FAIL ${mode}: the SHA256SUMS lines or their order are wrong: $(cat "${d}/exact/SHA256SUMS")" >&2
    failures=$((failures + 1))
  elif ! (cd "${d}/exact" && sha256sum --check --strict SHA256SUMS >/dev/null); then
    echo "FAIL ${mode}: sha256sum --check --strict rejects the SHA256SUMS" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${mode}: the ${lines} lines are in the fixed order and sha256sum accepts them"
  fi

  # a dry run's version carries a prerelease.
  make_set "$mode" "${d}/dry"
  for suffix in exe msi; do
    mv "${d}/dry/marshal-${version}-windows-x64.${suffix}" "${d}/dry/marshal-0.0.0-dryrun.7-windows-x64.${suffix}"
  done
  dry_files=(marshal-0.0.0-dryrun.7-windows-x64.exe marshal-0.0.0-dryrun.7-windows-x64.msi)
  if [[ "$mode" == signed ]]; then
    mv "${d}/dry/$macos_dmg" "${d}/dry/marshal-0.0.0-dryrun.7-macos-arm64.dmg"
    mv "${d}/dry/$macos_update" "${d}/dry/marshal-0.0.0-dryrun.7-macos-arm64.app.tar.gz"
    dry_files+=(marshal-0.0.0-dryrun.7-macos-arm64.dmg marshal-0.0.0-dryrun.7-macos-arm64.app.tar.gz latest.json)
  fi
  dry_hashes="$(cd "${d}/dry" && sha256sum "${dry_files[@]}" | awk '{ printf "%s ", $1 }')"
  dry_status=0
  # shellcheck disable=SC2086 # the hashes are separate arguments.
  dry_output="$(bash "$script" "$mode" 0.0.0-dryrun.7 "${d}/dry" $dry_hashes 2>&1)" || dry_status=$?
  if [[ $dry_status -ne 0 || "$(wc -l <"${d}/dry/SHA256SUMS")" -ne $lines ]]; then
    echo "FAIL ${mode}: a dry run's prerelease version: exit ${dry_status}: ${dry_output}" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${mode}: a dry run's prerelease version"
  fi

  make_set "$mode" "${d}/changed-windows"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/changed-windows")
  printf 'changed\n' >>"${d}/changed-windows/$windows"
  expect "${mode}: a changed app executable" 1 "${windows} has SHA-256" "$mode" "${d}/changed-windows" "$@"

  make_set "$mode" "${d}/changed-msi"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/changed-msi")
  printf 'changed\n' >>"${d}/changed-msi/$windows_msi"
  expect "${mode}: a changed Windows installer" 1 "${windows_msi} has SHA-256" "$mode" "${d}/changed-msi" "$@"

  make_set "$mode" "${d}/swapped"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/swapped")
  expect "${mode}: the first two hashes handed over in the wrong order" 1 "has SHA-256" "$mode" "${d}/swapped" "$2" "$1" "${@:3}"

  make_set "$mode" "${d}/bad-hash"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/bad-hash")
  expect "${mode}: a hash that is not a SHA-256" 1 "is not a SHA-256" "$mode" "${d}/bad-hash" "$1" "not-a-hash" "${@:3}"
  expect "${mode}: an empty hash" 1 "is not a SHA-256" "$mode" "${d}/bad-hash" "" "${@:2}"

  make_set "$mode" "${d}/unchecked"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/unchecked")
  PATH="${work}/rejecting:${PATH}" expect "${mode}: a SHA256SUMS that sha256sum --check rejects" 1 "does not match the files it was just written from" "$mode" "${d}/unchecked" "$@"

  make_set "$mode" "${d}/missing"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/missing")
  rm "${d}/missing/$windows"
  expect "${mode}: a missing executable" 1 "the ${mode} files are not exactly ${windows} ${windows_msi}" "$mode" "${d}/missing" "$@"

  make_set "$mode" "${d}/extra"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/extra")
  printf 'helper\n' >"${d}/extra/fake-docker"
  expect "${mode}: an extra file" 1 "the ${mode} files are not exactly" "$mode" "${d}/extra" "$@"

  make_set "$mode" "${d}/other-version"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/other-version")
  mv "${d}/other-version/$windows_msi" "${d}/other-version/marshal-1.2.4-windows-x64.msi"
  expect "${mode}: an installer named for another version" 1 "the ${mode} files are not exactly" "$mode" "${d}/other-version" "$@"

  make_set "$mode" "${d}/old-sums"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/old-sums")
  (cd "${d}/old-sums" && sha256sum "$windows" >SHA256SUMS)
  status=0
  output="$(bash "$script" "$mode" "$version" "${d}/old-sums" "$@" 2>&1)" || status=$?
  if [[ $status -ne 1 || "$output" != *"the ${mode} files are not exactly"* ]]; then
    echo "FAIL ${mode}: an earlier SHA256SUMS in the directory: exit ${status}: ${output}" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${mode}: an earlier SHA256SUMS in the directory"
  fi

  make_set "$mode" "${d}/directory"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/directory")
  rm "${d}/directory/$windows_msi"
  mkdir "${d}/directory/$windows_msi"
  expect "${mode}: an installer that is a directory" 1 "${windows_msi} is not a regular file" "$mode" "${d}/directory" "$@"

  make_set "$mode" "${d}/symlink"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/symlink")
  mv "${d}/symlink/$windows" "${d}/elsewhere"
  ln -s "${d}/elsewhere" "${d}/symlink/$windows"
  expect "${mode}: an executable that is a symlink" 1 "${windows} is not a regular file" "$mode" "${d}/symlink" "$@"

  # shellcheck disable=SC2046 # the hashes are separate arguments.
  expect "${mode}: a directory that does not exist" 1 "is not a directory" "$mode" "${d}/absent" $(hashes "$mode" "${d}/exact")

  make_set "$mode" "${d}/bad-version"
  # shellcheck disable=SC2046 # the hashes are separate arguments.
  set -- $(hashes "$mode" "${d}/bad-version")
  status=0
  output="$(bash "$script" "$mode" "1.2" "${d}/bad-version" "$@" 2>&1)" || status=$?
  if [[ $status -ne 1 || "$output" != *"is not X.Y.Z"* ]]; then
    echo "FAIL ${mode}: a version that is not X.Y.Z: exit ${status}: ${output}" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${mode}: a version that is not X.Y.Z"
  fi
done

# the signed mode's disk image, the third file.
make_set signed "${work}/dmg-changed"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/dmg-changed")
printf 'changed\n' >>"${work}/dmg-changed/$macos_dmg"
expect "signed: a disk image whose hash differs from the one handed over" 1 "${macos_dmg} has SHA-256" signed "${work}/dmg-changed" "$@"

make_set signed "${work}/dmg-bad-hash"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/dmg-bad-hash")
expect "signed: a disk image hash that is not a SHA-256" 1 "is not a SHA-256" signed "${work}/dmg-bad-hash" "$1" "$2" "not-a-hash" "$4" "$5"

make_set signed "${work}/dmg-swapped"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/dmg-swapped")
expect "signed: the disk image's and the update archive's hashes handed over in the wrong order" 1 "has SHA-256" signed "${work}/dmg-swapped" "$1" "$2" "$4" "$3" "$5"

make_set signed "${work}/dmg-missing"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/dmg-missing")
rm "${work}/dmg-missing/$macos_dmg"
expect "signed: a set without the disk image" 1 "the signed files are not exactly ${windows} ${windows_msi} ${macos_dmg} ${macos_update} latest.json" signed "${work}/dmg-missing" "$@"

make_set signed "${work}/dmg-other-version"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/dmg-other-version")
mv "${work}/dmg-other-version/$macos_dmg" "${work}/dmg-other-version/marshal-1.2.4-macos-arm64.dmg"
expect "signed: a disk image named for another version" 1 "the signed files are not exactly" signed "${work}/dmg-other-version" "$@"

make_set signed "${work}/dmg-directory"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/dmg-directory")
rm "${work}/dmg-directory/$macos_dmg"
mkdir "${work}/dmg-directory/$macos_dmg"
expect "signed: a disk image that is a directory" 1 "${macos_dmg} is not a regular file" signed "${work}/dmg-directory" "$@"

make_set signed "${work}/dmg-symlink"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/dmg-symlink")
mv "${work}/dmg-symlink/$macos_dmg" "${work}/dmg-elsewhere"
ln -s "${work}/dmg-elsewhere" "${work}/dmg-symlink/$macos_dmg"
expect "signed: a disk image that is a symlink" 1 "${macos_dmg} is not a regular file" signed "${work}/dmg-symlink" "$@"

# the signed mode's update archive, the fourth file, which comes after the disk image
# and before the feed.
make_set signed "${work}/update-changed"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/update-changed")
printf 'changed\n' >>"${work}/update-changed/$macos_update"
expect "signed: an update archive whose hash differs from the one handed over" 1 "${macos_update} has SHA-256" signed "${work}/update-changed" "$@"

make_set signed "${work}/update-bad-hash"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/update-bad-hash")
expect "signed: an update archive hash that is not a SHA-256" 1 "is not a SHA-256" signed "${work}/update-bad-hash" "$1" "$2" "$3" "not-a-hash" "$5"

make_set signed "${work}/update-swapped"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/update-swapped")
expect "signed: the update archive's and latest.json's hashes handed over in the wrong order" 1 "has SHA-256" signed "${work}/update-swapped" "$1" "$2" "$3" "$5" "$4"

make_set signed "${work}/update-missing"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/update-missing")
rm "${work}/update-missing/$macos_update"
expect "signed: a set without the update archive" 1 "the signed files are not exactly ${windows} ${windows_msi} ${macos_dmg} ${macos_update} latest.json" signed "${work}/update-missing" "$@"

make_set signed "${work}/update-other-version"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/update-other-version")
mv "${work}/update-other-version/$macos_update" "${work}/update-other-version/marshal-1.2.4-macos-arm64.app.tar.gz"
expect "signed: an update archive named for another version" 1 "the signed files are not exactly" signed "${work}/update-other-version" "$@"

make_set signed "${work}/update-directory"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/update-directory")
rm "${work}/update-directory/$macos_update"
mkdir "${work}/update-directory/$macos_update"
expect "signed: an update archive that is a directory" 1 "${macos_update} is not a regular file" signed "${work}/update-directory" "$@"

make_set signed "${work}/update-symlink"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/update-symlink")
mv "${work}/update-symlink/$macos_update" "${work}/update-elsewhere"
ln -s "${work}/update-elsewhere" "${work}/update-symlink/$macos_update"
expect "signed: an update archive that is a symlink" 1 "${macos_update} is not a regular file" signed "${work}/update-symlink" "$@"

# the signed mode's feed, the last file.
make_set signed "${work}/feed-changed"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/feed-changed")
printf '{"version":"9.9.9"}\n' >"${work}/feed-changed/latest.json"
expect "signed: a changed latest.json" 1 "latest.json has SHA-256" signed "${work}/feed-changed" "$@"

make_set signed "${work}/feed-bad-hash"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/feed-bad-hash")
expect "signed: a latest.json hash that is not a SHA-256" 1 "is not a SHA-256" signed "${work}/feed-bad-hash" "$1" "$2" "$3" "$4" "not-a-hash"

make_set signed "${work}/feed-swapped"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/feed-swapped")
expect "signed: the MSI's and latest.json's hashes handed over in the wrong order" 1 "has SHA-256" signed "${work}/feed-swapped" "$1" "$5" "$3" "$4" "$2"

make_set signed "${work}/feed-missing"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/feed-missing")
rm "${work}/feed-missing/latest.json"
expect "signed: a set without latest.json" 1 "the signed files are not exactly ${windows} ${windows_msi} ${macos_dmg} ${macos_update} latest.json" signed "${work}/feed-missing" "$@"

make_set signed "${work}/feed-directory"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/feed-directory")
rm "${work}/feed-directory/latest.json"
mkdir "${work}/feed-directory/latest.json"
expect "signed: a latest.json that is a directory" 1 "latest.json is not a regular file" signed "${work}/feed-directory" "$@"

make_set signed "${work}/feed-symlink"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/feed-symlink")
mv "${work}/feed-symlink/latest.json" "${work}/feed-elsewhere"
ln -s "${work}/feed-elsewhere" "${work}/feed-symlink/latest.json"
expect "signed: a latest.json that is a symlink" 1 "latest.json is not a regular file" signed "${work}/feed-symlink" "$@"

# the unsigned mode takes no disk image, no update archive and no feed.
make_set signed "${work}/unsigned-dmg-source"
make_set unsigned "${work}/unsigned-dmg"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes unsigned "${work}/unsigned-dmg")
cp "${work}/unsigned-dmg-source/$macos_dmg" "${work}/unsigned-dmg/$macos_dmg"
expect "unsigned: a disk image in the directory" 1 "the unsigned files are not exactly" unsigned "${work}/unsigned-dmg" "$@"

make_set signed "${work}/unsigned-update-source"
make_set unsigned "${work}/unsigned-update"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes unsigned "${work}/unsigned-update")
cp "${work}/unsigned-update-source/$macos_update" "${work}/unsigned-update/$macos_update"
expect "unsigned: an update archive in the directory" 1 "the unsigned files are not exactly" unsigned "${work}/unsigned-update" "$@"

make_set unsigned "${work}/unsigned-feed"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes unsigned "${work}/unsigned-feed")
printf '{"version":"%s"}\n' "$version" >"${work}/unsigned-feed/latest.json"
expect "unsigned: a latest.json in the directory" 1 "the unsigned files are not exactly" unsigned "${work}/unsigned-feed" "$@"

# usage: the number of arguments of each mode, and a mode that is not one.
# expect_usage <case> <argument>...
expect_usage() {
  local name="$1" status=0 output
  shift
  output="$(bash "$script" "$@" 2>&1)" || status=$?
  if [[ $status -ne 2 || "$output" != *"Usage:"* ]]; then
    echo "FAIL ${name}: exit ${status}: ${output}" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${name}"
  fi
}
make_set signed "${work}/usage"
# shellcheck disable=SC2046 # the hashes are separate arguments.
set -- $(hashes signed "${work}/usage")
expect_usage "no arguments"
expect_usage "a mode alone" signed
expect_usage "unsigned with too few arguments" unsigned "$version" "${work}/usage" "$1"
expect_usage "unsigned with a hash too many" unsigned "$version" "${work}/usage" "$1" "$2" "$3"
expect_usage "signed with two hashes" signed "$version" "${work}/usage" "$1" "$2"
expect_usage "signed with four hashes, as before the update archive" signed "$version" "${work}/usage" "$1" "$2" "$3" "$5"
expect_usage "signed with six hashes" signed "$version" "${work}/usage" "$1" "$2" "$3" "$4" "$5" "$5"
expect_usage "a mode that is neither unsigned nor signed" release "$version" "${work}/usage" "$1" "$2" "$3"
expect_usage "the old form, with no mode" "$version" "${work}/usage" "$1" "$2"
if [[ -e "${work}/usage/SHA256SUMS" ]]; then
  echo "FAIL a usage refusal left a SHA256SUMS behind" >&2
  failures=$((failures + 1))
fi

if [[ $failures -ne 0 ]]; then
  echo "${failures} assemble case(s) failed." >&2
  exit 1
fi
echo "All assemble cases passed."
