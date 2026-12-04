#!/usr/bin/env bash
# runs verify-release.sh, the release gate, against temporary release
# directories, and checks that the asset globs in release/.releaserc.json match
# exactly the files the gate passes, so the upload and the gate agree on the
# names. the release set is the app executable, the MSI, the Mac disk image, the Mac
# update archive, latest.json and a SHA256SUMS that lists the other five. each case
# checks the exit status and the cause the script names.
set -euo pipefail

gate="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/verify-release.sh"
config="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)/release/.releaserc.json"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT

version=1.2.3
windows="marshal-${version}-windows-x64.exe"
windows_msi="marshal-${version}-windows-x64.msi"
macos_dmg="marshal-${version}-macos-arm64.dmg"
macos_update="marshal-${version}-macos-arm64.app.tar.gz"
all_files="${windows}, ${windows_msi}, ${macos_dmg}, ${macos_update}, latest.json and SHA256SUMS"
listed_files="${windows}, ${windows_msi}, ${macos_dmg}, ${macos_update} and latest.json"

# release_files <directory> [<executable name> [<msi name> [<disk image name> [<update archive name>]]]]
release_files() {
  local directory="$1" windows_name="${2:-$windows}" msi_name="${3:-$windows_msi}" dmg_name="${4:-$macos_dmg}" update_name="${5:-$macos_update}"
  mkdir -p "$directory"
  printf 'windows app\n' >"${directory}/${windows_name}"
  printf 'windows installer\n' >"${directory}/${msi_name}"
  printf 'mac disk image\n' >"${directory}/${dmg_name}"
  printf 'mac update archive\n' >"${directory}/${update_name}"
  printf '{"version":"1.2.3"}\n' >"${directory}/latest.json"
  (cd "$directory" && sha256sum "$windows_name" "$msi_name" "$dmg_name" "$update_name" latest.json >SHA256SUMS)
}

failures=0

# expect <case> <exit status> <text the output must contain> <RELEASE_PHASE or -unset> <gate arguments...>
expect() {
  local name="$1" want_status="$2" want_text="$3" phase="$4" output status=0
  shift 4
  if [[ "$phase" == "-unset" ]]; then
    output="$(env -u RELEASE_PHASE bash "$gate" "$@" 2>&1)" || status=$?
  else
    output="$(RELEASE_PHASE="$phase" bash "$gate" "$@" 2>&1)" || status=$?
  fi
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

# the plan phase appends to GITHUB_OUTPUT, so a line already there must stay.
output_file="${work}/github-output"
printf 'earlier=1\n' >"$output_file"
GITHUB_OUTPUT="$output_file" expect "the plan phase hands out the version" 0 "The next release is ${version}" \
  plan "$version" "${work}/no-files"
if [[ "$(cat "$output_file")" != "earlier=1
version=${version}" ]]; then
  echo "FAIL the plan phase wrote to GITHUB_OUTPUT: $(cat "$output_file")" >&2
  failures=$((failures + 1))
else
  echo "ok   the plan phase appends version=${version} to GITHUB_OUTPUT"
fi
# empty rather than unset, since a CI job running this test has its own.
GITHUB_OUTPUT="" expect "the plan phase without GITHUB_OUTPUT" 1 "GITHUB_OUTPUT is not set" \
  plan "$version" "${work}/no-files"

release_files "${work}/exact"
expect "the release phase with the exact files" 0 "are complete and match SHA256SUMS" \
  release "$version" "${work}/exact"

# the asset globs @semantic-release/github uploads, relative to release/, must
# each match one file and together the app executable, the MSI, the disk image, the
# update archive, latest.json and SHA256SUMS.
expect_assets() {
  local directory="$1" pattern hits names=() problem=""
  local -a assets
  mapfile -t assets < <(node -e '
    const config = JSON.parse(require("node:fs").readFileSync(process.argv[1], "utf8"));
    const github = config.plugins.find((plugin) => [].concat(plugin)[0] === "@semantic-release/github");
    for (const asset of github[1].assets) console.log(typeof asset === "string" ? asset : asset.path);
  ' "$config")
  if [[ ${#assets[@]} -ne 6 ]]; then
    problem="${config} lists ${#assets[@]} asset globs, not 6"
  fi
  for pattern in "${assets[@]}"; do
    [[ -z "$problem" ]] || break
    if [[ "$pattern" != ../release-files/* ]]; then
      problem="the asset glob ${pattern} is not under ../release-files/"
      break
    fi
    hits="$(cd "$directory" && shopt -s nullglob && for file in ${pattern#../release-files/}; do if [[ -e "$file" ]]; then echo "$file"; fi; done)"
    if [[ -z "$hits" || "$hits" == *$'\n'* ]]; then
      problem="the asset glob ${pattern} matches '${hits//$'\n'/ }', not one file"
      break
    fi
    names+=("$hits")
  done
  if [[ -z "$problem" && "$(printf '%s\n' "${names[@]}" | sort)" != "$(printf '%s\n' SHA256SUMS latest.json "$windows" "$windows_msi" "$macos_dmg" "$macos_update" | sort)" ]]; then
    problem="the asset globs match ${names[*]}, not ${all_files}"
  fi
  if [[ -n "$problem" ]]; then
    echo "FAIL the asset globs match the release files: ${problem}" >&2
    failures=$((failures + 1))
  else
    echo "ok   the asset globs match the release files"
  fi
}
expect_assets "${work}/exact"

release_files "${work}/missing"
rm "${work}/missing/${windows}"
expect "a missing executable" 1 "are not exactly ${all_files}" \
  release "$version" "${work}/missing"

release_files "${work}/missing-msi"
rm "${work}/missing-msi/${windows_msi}"
expect "a missing MSI" 1 "are not exactly ${all_files}" \
  release "$version" "${work}/missing-msi"

release_files "${work}/missing-dmg"
rm "${work}/missing-dmg/${macos_dmg}"
expect "a missing disk image" 1 "are not exactly ${all_files}" \
  release "$version" "${work}/missing-dmg"

release_files "${work}/missing-update"
rm "${work}/missing-update/${macos_update}"
expect "a missing update archive" 1 "are not exactly ${all_files}" \
  release "$version" "${work}/missing-update"

release_files "${work}/missing-feed"
rm "${work}/missing-feed/latest.json"
expect "a missing latest.json" 1 "are not exactly ${all_files}" \
  release "$version" "${work}/missing-feed"

release_files "${work}/extra"
printf 'helper\n' >"${work}/extra/fake-docker"
expect "an extra file" 1 "are not exactly ${all_files}" \
  release "$version" "${work}/extra"

release_files "${work}/extra-installer"
printf 'installer\n' >"${work}/extra-installer/marshal-${version}-windows-arm64.msi"
expect "an extra installer" 1 "are not exactly ${all_files}" \
  release "$version" "${work}/extra-installer"

release_files "${work}/other-version" "marshal-1.2.4-windows-x64.exe"
expect "an executable named for another version" 1 "are not exactly ${all_files}" \
  release "$version" "${work}/other-version"

release_files "${work}/other-version-msi" "$windows" "marshal-1.2.4-windows-x64.msi"
expect "an MSI named for another version" 1 "are not exactly ${all_files}" \
  release "$version" "${work}/other-version-msi"

release_files "${work}/other-version-dmg" "$windows" "$windows_msi" "marshal-1.2.4-macos-arm64.dmg"
expect "a disk image named for another version" 1 "are not exactly ${all_files}" \
  release "$version" "${work}/other-version-dmg"

release_files "${work}/directory-dmg"
rm "${work}/directory-dmg/${macos_dmg}"
mkdir "${work}/directory-dmg/${macos_dmg}"
expect "a disk image that is a directory" 1 "${macos_dmg} is not a regular file" \
  release "$version" "${work}/directory-dmg"

release_files "${work}/other-version-update" "$windows" "$windows_msi" "$macos_dmg" "marshal-1.2.4-macos-arm64.app.tar.gz"
expect "an update archive named for another version" 1 "are not exactly ${all_files}" \
  release "$version" "${work}/other-version-update"

release_files "${work}/directory-update"
rm "${work}/directory-update/${macos_update}"
mkdir "${work}/directory-update/${macos_update}"
expect "an update archive that is a directory" 1 "${macos_update} is not a regular file" \
  release "$version" "${work}/directory-update"

release_files "${work}/directory-msi"
rm "${work}/directory-msi/${windows_msi}"
mkdir "${work}/directory-msi/${windows_msi}"
expect "an MSI that is a directory" 1 "${windows_msi} is not a regular file" \
  release "$version" "${work}/directory-msi"

release_files "${work}/directory"
rm "${work}/directory/${windows}"
mkdir "${work}/directory/${windows}"
expect "an executable that is a directory" 1 "${windows} is not a regular file" \
  release "$version" "${work}/directory"

release_files "${work}/directory-feed"
rm "${work}/directory-feed/latest.json"
mkdir "${work}/directory-feed/latest.json"
expect "a latest.json that is a directory" 1 "latest.json is not a regular file" \
  release "$version" "${work}/directory-feed"

release_files "${work}/one-listed"
(cd "${work}/one-listed" && sha256sum "$windows" >SHA256SUMS)
expect "a SHA256SUMS that lists only the executable" 1 "SHA256SUMS does not list exactly ${listed_files}" \
  release "$version" "${work}/one-listed"

release_files "${work}/no-installers-listed"
(cd "${work}/no-installers-listed" && sha256sum "$windows_msi" >SHA256SUMS)
expect "a SHA256SUMS that lists only the MSI" 1 "SHA256SUMS does not list exactly ${listed_files}" \
  release "$version" "${work}/no-installers-listed"

release_files "${work}/dmg-unlisted"
(cd "${work}/dmg-unlisted" && sha256sum "$windows" "$windows_msi" "$macos_update" latest.json >SHA256SUMS)
expect "a SHA256SUMS that does not list the disk image" 1 "SHA256SUMS does not list exactly ${listed_files}" \
  release "$version" "${work}/dmg-unlisted"

release_files "${work}/update-unlisted"
(cd "${work}/update-unlisted" && sha256sum "$windows" "$windows_msi" "$macos_dmg" latest.json >SHA256SUMS)
expect "a SHA256SUMS that does not list the update archive" 1 "SHA256SUMS does not list exactly ${listed_files}" \
  release "$version" "${work}/update-unlisted"

release_files "${work}/feed-unlisted"
(cd "${work}/feed-unlisted" && sha256sum "$windows" "$windows_msi" "$macos_dmg" "$macos_update" >SHA256SUMS)
expect "a SHA256SUMS that does not list latest.json" 1 "SHA256SUMS does not list exactly ${listed_files}" \
  release "$version" "${work}/feed-unlisted"

release_files "${work}/feed-listed-twice"
(cd "${work}/feed-listed-twice" && sha256sum "$windows" "$windows_msi" "$macos_dmg" "$macos_update" latest.json latest.json >SHA256SUMS)
expect "a SHA256SUMS that lists latest.json twice" 1 "SHA256SUMS does not list exactly ${listed_files}" \
  release "$version" "${work}/feed-listed-twice"

release_files "${work}/mismatch"
printf 'tampered\n' >>"${work}/mismatch/${windows}"
expect "a checksum mismatch" 1 "a release file does not match SHA256SUMS" \
  release "$version" "${work}/mismatch"

release_files "${work}/mismatch-feed"
printf 'tampered\n' >>"${work}/mismatch-feed/latest.json"
expect "a latest.json checksum mismatch" 1 "a release file does not match SHA256SUMS" \
  release "$version" "${work}/mismatch-feed"

release_files "${work}/mismatch-dmg"
printf 'tampered\n' >>"${work}/mismatch-dmg/${macos_dmg}"
expect "a disk image checksum mismatch" 1 "a release file does not match SHA256SUMS" \
  release "$version" "${work}/mismatch-dmg"

release_files "${work}/mismatch-update"
printf 'tampered\n' >>"${work}/mismatch-update/${macos_update}"
expect "an update archive checksum mismatch" 1 "a release file does not match SHA256SUMS" \
  release "$version" "${work}/mismatch-update"

release_files "${work}/mismatch-installer"
printf 'tampered\n' >>"${work}/mismatch-installer/${windows_msi}"
expect "an installer checksum mismatch" 1 "a release file does not match SHA256SUMS" \
  release "$version" "${work}/mismatch-installer"

expect "an unset RELEASE_PHASE" 1 "RELEASE_PHASE must be plan or release, not ''" \
  -unset "$version" "${work}/exact"
expect "an unknown RELEASE_PHASE" 1 "RELEASE_PHASE must be plan or release, not 'publish'" \
  publish "$version" "${work}/exact"

if [[ $failures -ne 0 ]]; then
  echo "${failures} release gate case(s) failed." >&2
  exit 1
fi
echo "All release gate cases passed."
