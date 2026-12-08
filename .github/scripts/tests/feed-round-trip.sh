#!/usr/bin/env bash
# the feed round trip that merge-checks.yaml's update-feed job runs on the
# release dry run: release.yaml's sign-update scripts sign the dry run's MSI and its
# Mac update archive with a throwaway key made for this run, write-update-feed.sh
# writes the feed with both entries, and the feed check passes it against the
# throwaway public key. the archive is not in the build's SHA256SUMS, as in a release,
# so the feed check takes its hash through --recorded. the feed check must refuse,
# and say why, a changed MSI, a changed archive, an archive whose recorded hash is
# not its own, another key's signature, a signature naming the wrong version or no
# version, and the throwaway signature against the release-verification key. no line of this run's
# output may hold the throwaway key or its password.
#
#   feed-round-trip.sh <update tools> <dry run release files> <Mac update archive> \
#     <its SHA-256> <version> <output>
#
# <output> receives what the update-feed-app jobs hand to the app's updater test:
# the MSI, the archive, update.pub, other.pub, latest.json, latest-another-key.json,
# latest-another-version.json and latest-no-version.json. Each native test reads
# its platform's entry.
set -euo pipefail

if [[ $# -ne 6 ]]; then
  echo "Usage: feed-round-trip.sh <update tools> <dry run release files> <Mac update archive> <its SHA-256> <version> <output>" >&2
  exit 2
fi
tools="$1"
release="$2"
archive_path="$3"
archive_sha256="$4"
version="$5"
output="$6"

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
scripts="$(cd "${here}/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
log="${work}/output.log"

refuse() {
  echo "error: $*" >&2
  exit 1
}

signer="${tools}/cargo-tauri"
check="${tools}/marshal-feed-check"
chmod 0755 "$signer" "$check"
msi="marshal-${version}-windows-x64.msi"
archive="marshal-${version}-macos-arm64.app.tar.gz"
[[ -f "${release}/${msi}" && -f "${release}/SHA256SUMS" ]] \
  || refuse "${release} holds no ${msi} and SHA256SUMS"
[[ "${archive_path##*/}" == "$archive" && -f "$archive_path" ]] || refuse "${archive_path} is not the ${archive} file"

# two throwaway keys, under a password made for this run.
password="$(head -c 24 /dev/urandom | base64 | tr -d '/+=')"
"$signer" signer generate --ci --password "$password" --write-keys "${work}/update.key" >/dev/null
"$signer" signer generate --ci --password "$password" --write-keys "${work}/other.key" >/dev/null
key="$(<"${work}/update.key")"

line="$(sha256sum "$signer")"
status=0
SIGN_VERSION="$version" SIGN_TAURI_CLI_SHA256="${line%% *}" \
  SIGN_KEY="$key" SIGN_PASSWORD="$password" \
  SIGN_MACOS_UPDATE_SHA256="$archive_sha256" \
  bash "${here}/run-sign-update.sh" "${work}/sign" "${release}/SHA256SUMS" "$signer" "$archive_path" "${release}/${msi}" \
  >"${work}/sign.out" 2>&1 || status=$?
tee -a "$log" <"${work}/sign.out"
[[ $status -eq 0 ]] || refuse "sign-update's scripts refused with status ${status}"
# the scripts print one signature path per input file, the build's files first and the
# archive's last.
msi_signature="$(tail -n 2 "${work}/sign.out" | head -n 1)"
archive_signature="$(tail -n 1 "${work}/sign.out")"
[[ -f "$msi_signature" && -f "$archive_signature" ]] || refuse "sign-update's scripts left no signature"

mkdir -p "$output"
cp -- "${release}/${msi}" "${output}/${msi}"
cp -- "$archive_path" "${output}/${archive}"
cp -- "${work}/update.key.pub" "${output}/update.pub"
cp -- "${work}/other.key.pub" "${output}/other.pub"
bash "${scripts}/write-update-feed.sh" "$version" "${output}/latest.json" \
  "windows-x86_64=${output}/${msi}=${msi_signature}" \
  "darwin-aarch64=${output}/${archive}=${archive_signature}" 2>&1 | tee -a "$log"
"$check" --public-key "${output}/update.pub" "${output}/latest.json" "$version" \
  "${release}/SHA256SUMS" "windows-x86_64=${output}/${msi}" "darwin-aarch64=${output}/${archive}" \
  --recorded "${archive}=${archive_sha256}" 2>&1 | tee -a "$log"
echo "ok   the feed check passes the feed the sign-update scripts signed, with both entries" | tee -a "$log"

failures=0
# refused <case> <text the diagnostic must hold> <feed check arguments...>: the feed
# check must fail, and say why.
refused() {
  local name="$1" want="$2" status=0 result
  shift 2
  result="$("$check" "$@" 2>&1)" || status=$?
  echo "$result" >>"$log"
  if [[ $status -eq 0 ]]; then
    echo "FAIL the feed check passed ${name}" | tee -a "$log" >&2
    failures=$((failures + 1))
  elif [[ "$result" != *"$want"* ]]; then
    echo "FAIL the feed check refused ${name} without saying '${want}': ${result}" | tee -a "$log" >&2
    failures=$((failures + 1))
  else
    echo "ok   the feed check refuses ${name}" | tee -a "$log"
  fi
}

# the feed check's arguments for the two files as they are in <output>, and the same
# arguments with one file taken from another directory.
entries=("windows-x86_64=${output}/${msi}" "darwin-aarch64=${output}/${archive}")
recorded=(--recorded "${archive}=${archive_sha256}")

mkdir "${work}/changed"
cp -- "${release}/${msi}" "${work}/changed/${msi}"
printf 'changed' >>"${work}/changed/${msi}"
refused "a changed MSI" "and the recorded hash is" --public-key "${output}/update.pub" "${output}/latest.json" "$version" \
  "${release}/SHA256SUMS" "windows-x86_64=${work}/changed/${msi}" "${entries[1]}" "${recorded[@]}"
cp -- "$archive_path" "${work}/changed/${archive}"
printf 'changed' >>"${work}/changed/${archive}"
refused "a changed archive" "and the recorded hash is ${archive_sha256}" --public-key "${output}/update.pub" "${output}/latest.json" "$version" \
  "${release}/SHA256SUMS" "${entries[0]}" "darwin-aarch64=${work}/changed/${archive}" "${recorded[@]}"
zeros="$(printf '%064d' 0)"
refused "a recorded hash that is not the archive's" "and the recorded hash is ${zeros}" --public-key "${output}/update.pub" "${output}/latest.json" "$version" \
  "${release}/SHA256SUMS" "${entries[@]}" --recorded "${archive}=${zeros}"
refused "an archive with no recorded hash" "has no line for ${archive}" --public-key "${output}/update.pub" "${output}/latest.json" "$version" \
  "${release}/SHA256SUMS" "${entries[@]}"

# feed_with <MSI signature file> <archive signature file> <output name>: the feed with
# other signatures on both entries.
feed_with() {
  bash "${scripts}/write-update-feed.sh" "$version" "${output}/$3" \
    "windows-x86_64=${output}/${msi}=$1" "darwin-aarch64=${output}/${archive}=$2" >>"$log" 2>&1
}
mkdir "${work}/other" "${work}/version" "${work}/no-version"
for file in "$msi" "$archive"; do
  cp -- "${output}/${file}" "${work}/other/${file}"
  cp -- "${output}/${file}" "${work}/version/${file}"
  cp -- "${output}/${file}" "${work}/no-version/${file}"
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$password" "$signer" signer sign \
    --private-key-path "${work}/other.key" --app-version "$version" "${work}/other/${file}"
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$password" "$signer" signer sign \
    --private-key-path "${work}/update.key" --app-version 9.9.9 "${work}/version/${file}"
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$password" "$signer" signer sign \
    --private-key-path "${work}/update.key" "${work}/no-version/${file}"
done >>"$log" 2>&1
feed_with "${work}/no-version/${msi}.sig" "${work}/no-version/${archive}.sig" latest-no-version.json
feed_with "${work}/other/${msi}.sig" "${work}/other/${archive}.sig" latest-another-key.json
feed_with "${work}/version/${msi}.sig" "${work}/version/${archive}.sig" latest-another-version.json
refused "another key's signatures" "the signature does not verify: The signature was created with a different key" --public-key "${output}/update.pub" "${output}/latest-another-key.json" \
  "$version" "${release}/SHA256SUMS" "${entries[@]}" "${recorded[@]}"
refused "signatures without a version" "the signature names no version, and the feed names ${version}" --public-key "${output}/update.pub" \
  "${output}/latest-no-version.json" "$version" "${release}/SHA256SUMS" "${entries[@]}" "${recorded[@]}"
refused "signatures for another version" "the signature names version 9.9.9, and the feed names ${version}" --public-key "${output}/update.pub" \
  "${output}/latest-another-version.json" "$version" "${release}/SHA256SUMS" "${entries[@]}" "${recorded[@]}"
refused "the throwaway signatures against the release-verification key" "the signature does not verify: The signature was created with a different key" "${output}/latest.json" "$version" \
  "${release}/SHA256SUMS" "${entries[@]}" "${recorded[@]}"

if grep -qF -e "$key" -e "$password" "$log"; then
  echo "FAIL the throwaway key or its password appears in the output" >&2
  failures=$((failures + 1))
else
  echo "ok   the output holds neither the throwaway key nor its password"
fi

if [[ $failures -ne 0 ]]; then
  echo "${failures} feed round trip case(s) failed." >&2
  exit 1
fi
echo "The feed round trip passed."
