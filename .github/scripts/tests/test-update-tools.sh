#!/usr/bin/env bash
# runs the scripts of the update signing that need no Rust build:
# tauri-cli-crate.sh, which must print the committed version and SHA-256 and
# refuse a checksum file whose version is not the pin or whose line is not one
# `<sha256>  tauri-cli-<X.Y.Z>.crate`; build-update-tools.sh, which must refuse
# a crate archive whose SHA-256 is not the committed one before it builds
# anything, and put a relative directory under the caller's; and
# write-update-feed.sh, which must write the feed's version and one entry per
# signed file at its release address, and refuse what is not a file, a platform
# or a signature; and the scope step of merge-checks.yaml's update-feed-scope job,
# which must build on a push and on a pull request that changes a path the
# round trip covers, and not on one that changes none, and that every job of the
# round trip reads its output. each case checks the exit status and the cause the
# script names.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
scripts="$(cd "${here}/.." && pwd)"
repository="$(cd "${scripts}/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT

failures=0
# expect <case> <exit status> <text the output must contain> <command...>
expect() {
  local name="$1" want_status="$2" want_text="$3" output status=0
  shift 3
  output="$("$@" 2>&1)" || status=$?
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

pin="$(bash "${scripts}/tauri-cli-version.sh")"
hash="$(printf 'a%.0s' {1..64})"

echo "-- tauri-cli-crate.sh --"
read -r committed_version committed_sha256 < <(bash "${scripts}/tauri-cli-crate.sh")
if [[ "$committed_version" != "$pin" || ! "$committed_sha256" =~ ^[0-9a-f]{64}$ ]]; then
  echo "FAIL the committed checksum: '${committed_version} ${committed_sha256}' for the pin ${pin}" >&2
  failures=$((failures + 1))
else
  echo "ok   the committed checksum names the pin, ${pin}"
fi
printf '%s  tauri-cli-%s.crate\n' "$hash" "$pin" >"${work}/same.sha256"
expect "a checksum at the pin" 0 "${pin} ${hash}" bash "${scripts}/tauri-cli-crate.sh" "${work}/same.sha256"
printf '%s  tauri-cli-9.9.9.crate\n' "$hash" >"${work}/other.sha256"
expect "a checksum for another version than the pin" 1 "move the checksum with the pin" \
  bash "${scripts}/tauri-cli-crate.sh" "${work}/other.sha256"
printf '9.9.9\n' >"${work}/moved.version"
expect "a pin moved without the checksum" 1 "move the checksum with the pin" \
  bash "${scripts}/tauri-cli-crate.sh" "${work}/same.sha256" "${work}/moved.version"
printf '%s tauri-cli-%s.crate\n' "$hash" "$pin" >"${work}/one-space.sha256"
expect "a line with one space" 1 "must hold one" bash "${scripts}/tauri-cli-crate.sh" "${work}/one-space.sha256"
printf '%s  tauri-cli-%s.crate\n%s  tauri-cli-%s.crate\n' "$hash" "$pin" "$hash" "$pin" >"${work}/two.sha256"
expect "two lines" 1 "must hold one" bash "${scripts}/tauri-cli-crate.sh" "${work}/two.sha256"
printf '%s  tauri-cli-%s.crate\n' "${hash:1}" "$pin" >"${work}/short.sha256"
expect "a hash that is not a SHA-256" 1 "must hold one" bash "${scripts}/tauri-cli-crate.sh" "${work}/short.sha256"
expect "a checksum file that does not exist" 1 "does not exist" bash "${scripts}/tauri-cli-crate.sh" "${work}/absent"

echo "-- build-update-tools.sh --"
printf 'not the crate\n' >"${work}/forged.crate"
expect "a crate archive with another SHA-256" 1 "not the ${committed_sha256} app/tauri-cli.crate.sha256 commits" \
  bash "${scripts}/build-update-tools.sh" "${work}/tools" --archive "${work}/forged.crate"
if [[ -e "${work}/tools" ]]; then
  echo "FAIL the refused archive left tools behind" >&2
  failures=$((failures + 1))
fi
expect "build-update-tools.sh with an unknown option" 2 "Usage:" \
  bash "${scripts}/build-update-tools.sh" "${work}/tools" --other "${work}/forged.crate"

# a copy of the scripts over a stand-in checkout, with a `cargo` that writes empty
# programs, runs the whole script without a build: a relative directory must land
# under the caller's directory, not under the checkout's app/.
fake="${work}/checkout"
mkdir -p "${fake}/.github/scripts" "${fake}/app" "${work}/stubs" "${work}/caller" "${work}/crate/tauri-cli-9.9.9"
cp -- "${scripts}/build-update-tools.sh" "${scripts}/tauri-cli-crate.sh" "${scripts}/tauri-cli-version.sh" \
  "${fake}/.github/scripts/"
printf '9.9.9\n' >"${fake}/app/tauri-cli.version"
: >"${work}/crate/tauri-cli-9.9.9/Cargo.toml"
printf 'upstream lock\n' >"${work}/crate/tauri-cli-9.9.9/Cargo.lock"
line="$(sha256sum "${work}/crate/tauri-cli-9.9.9/Cargo.lock")"
cat >"${fake}/app/tauri-cli.signer-lock.patch" <<PATCH
Base-SHA256: ${line%% *}
--- Cargo.lock
+++ Cargo.lock
@@ -1 +1 @@
-upstream lock
+reviewed lock
PATCH
tar --create --gzip --file "${work}/stand-in.crate" --directory "${work}/crate" tauri-cli-9.9.9
line="$(sha256sum "${work}/stand-in.crate")"
printf '%s  tauri-cli-9.9.9.crate\n' "${line%% *}" >"${fake}/app/tauri-cli.crate.sha256"
cat >"${work}/stubs/cargo" <<'SH'
#!/usr/bin/env bash
set -eu
command="$1"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --manifest-path) manifest="$2" ;;
    --locked) locked=1 ;;
    --target-dir) target="$2" ;;
    --bin) bin="$2" ;;
  esac
  shift
done
[[ "${locked:-}" == 1 ]]
if [[ "$command" == deny || "${bin:-}" == cargo-tauri ]]; then
  source_dir="$(dirname "$manifest")"
  [[ "$(cat "${source_dir}/Cargo.lock")" == "reviewed lock" ]]
  if [[ "$command" == deny ]]; then
    touch "${source_dir}/audited"
    exit 0
  fi
  [[ -f "${source_dir}/audited" ]]
fi
mkdir -p "${target}/release"
: >"${target}/release/${bin}"
SH
chmod 0755 "${work}/stubs/cargo"
in_caller() { (cd "${work}/caller" && "$@"); }
expect "a relative directory" 0 "marshal-feed-check" in_caller \
  env PATH="${work}/stubs:${PATH}" bash "${fake}/.github/scripts/build-update-tools.sh" tools \
  --archive "${work}/stand-in.crate"
if [[ ! -f "${work}/caller/tools/cargo-tauri" || ! -f "${work}/caller/tools/marshal-feed-check" ]]; then
  echo "FAIL the relative directory is not under the caller's directory" >&2
  failures=$((failures + 1))
elif [[ -e "${fake}/app/tools" ]]; then
  echo "FAIL the relative directory landed under app/" >&2
  failures=$((failures + 1))
fi

sed 's/^-upstream lock$/-different lock/' "${fake}/app/tauri-cli.signer-lock.patch" >"${work}/inapplicable.patch"
mv -- "${work}/inapplicable.patch" "${fake}/app/tauri-cli.signer-lock.patch"
expect "a signer patch whose hunk does not apply" 1 "the signer lockfile patch did not apply" \
  env PATH="${work}/stubs:${PATH}" bash "${fake}/.github/scripts/build-update-tools.sh" \
  "${work}/refused-tools" --archive "${work}/stand-in.crate"
printf 'Base-SHA256: different-lockfile\n' >"${fake}/app/tauri-cli.signer-lock.patch"
expect "a signer patch for another upstream lockfile" 1 "does not match the signer patch base" \
  env PATH="${work}/stubs:${PATH}" bash "${fake}/.github/scripts/build-update-tools.sh" \
  "${work}/refused-tools" --archive "${work}/stand-in.crate"

echo "-- write-update-feed.sh --"
version=1.2.3
msi="${work}/marshal-${version}-windows-x64.msi"
printf 'msi\n' >"$msi"
printf 'c2lnbmF0dXJl\n' >"${work}/msi.sig"
expect "the feed for one signed file" 0 '"version": "1.2.3"' \
  bash "${scripts}/write-update-feed.sh" "$version" "${work}/latest.json" "windows-x86_64=${msi}=${work}/msi.sig"
want="https://github.com/axross/runners/releases/download/v1.2.3/marshal-1.2.3-windows-x64.msi c2lnbmF0dXJl"
got="$(jq -r '.platforms["windows-x86_64"] | "\(.url) \(.signature)"' "${work}/latest.json")"
if [[ "$got" != "$want" || "$(jq -r '.platforms | keys | join(" ")' "${work}/latest.json")" != windows-x86_64 ]]; then
  echo "FAIL the feed's entry: ${got}" >&2
  failures=$((failures + 1))
elif [[ ! "$(jq -r .pub_date "${work}/latest.json")" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$ ]]; then
  echo "FAIL the feed's pub_date: $(jq -r .pub_date "${work}/latest.json")" >&2
  failures=$((failures + 1))
else
  echo "ok   the entry is the file's release address and the signature's text"
fi
printf 'archive\n' >"${work}/marshal-${version}-macos-arm64.tar.gz"
expect "the feed for two signed files" 0 '"darwin-aarch64"' \
  bash "${scripts}/write-update-feed.sh" "$version" "${work}/two.json" \
  "windows-x86_64=${msi}=${work}/msi.sig" "darwin-aarch64=${work}/marshal-${version}-macos-arm64.tar.gz=${work}/msi.sig"
expect "a platform given twice" 1 "is given twice" \
  bash "${scripts}/write-update-feed.sh" "$version" "${work}/twice.json" \
  "windows-x86_64=${msi}=${work}/msi.sig" "windows-x86_64=${msi}=${work}/msi.sig"
expect "a file that does not exist" 1 "is not a file" \
  bash "${scripts}/write-update-feed.sh" "$version" "${work}/x.json" "windows-x86_64=${work}/absent=${work}/msi.sig"
printf 'two\nlines\n' >"${work}/bad.sig"
expect "a signature that is not one line of base64" 1 "is not one line of base64" \
  bash "${scripts}/write-update-feed.sh" "$version" "${work}/x.json" "windows-x86_64=${msi}=${work}/bad.sig"
expect "an entry without a signature" 1 "is not <platform>=<file>=<signature>" \
  bash "${scripts}/write-update-feed.sh" "$version" "${work}/x.json" "windows-x86_64=${msi}"
expect "a platform name with a slash" 1 "is not a platform name" \
  bash "${scripts}/write-update-feed.sh" "$version" "${work}/x.json" "windows/x86_64=${msi}=${work}/msi.sig"
expect "a version that is not X.Y.Z" 1 "is not X.Y.Z" \
  bash "${scripts}/write-update-feed.sh" 1.2 "${work}/x.json" "windows-x86_64=${msi}=${work}/msi.sig"

node --input-type=module - "$repository" >"${work}/scope.sh" <<'JS'
import { pathToFileURL } from "node:url";
const root = process.argv[2];
const { readWorkflow } = await import(pathToFileURL(`${root}/.github/scripts/workflow-reader.mjs`));
const workflow = readWorkflow(`${root}/.github/workflows/merge-checks.yaml`);
const scope = workflow.jobs["update-feed-scope"]?.steps.find(step => step.id === "scope");
if (typeof scope?.run !== "string") throw new Error("update-feed-scope has no scope script");
process.stdout.write(scope.run);
JS
mkdir "${work}/bin"
cat >"${work}/bin/git" <<'SH'
#!/usr/bin/env bash
printf '%s\n' "$CHANGED"
SH
chmod 0755 "${work}/bin/git"
cat >"${work}/scope-run.sh" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
bash "$1"
cat "$GITHUB_OUTPUT"
SH
# scope_case <event> <changed path> <whether the round trip runs>
scope_case() {
  : >"${work}/scope-output"
  expect "update-feed selection for ${2} on a ${1}" 0 "run=${3}" \
    env PATH="${work}/bin:${PATH}" EVENT="$1" BASE=base HEAD=head \
    CHANGED="$2" GITHUB_OUTPUT="${work}/scope-output" \
    bash "${work}/scope-run.sh" "${work}/scope.sh"
  # the step must write one value, because the last one written is the one used.
  if [[ "$(cat "${work}/scope-output")" != "run=${3}" ]]; then
    echo "FAIL update-feed selection for ${2} on a ${1}: the output file is not exactly run=${3}: $(cat "${work}/scope-output")" >&2
    failures=$((failures + 1))
  fi
}
scope_case pull_request app/crates/feed/application-feed.json true
scope_case pull_request app/crates/feed/release-public-key.txt true
scope_case pull_request .github/workflows/release.yaml true
scope_case pull_request .github/scripts/write-update-feed.sh true
scope_case pull_request app/tauri-cli.crate.sha256 true
scope_case pull_request app/tauri-cli.signer-lock.patch true
scope_case pull_request app/crates/app/src/updates/macos.rs true
scope_case pull_request app/crates/app/tests/update_feed.rs true
scope_case pull_request app/Cargo.toml true
scope_case pull_request app/crates/updater-parity/Cargo.toml true
scope_case pull_request app/crates/updater-parity/src/lib.rs true
scope_case pull_request .github/workflows/merge-checks.yaml true
scope_case pull_request app/crates/app/src/main.rs false
scope_case pull_request README.md false
# a push builds whatever it changed, because the git stand-in is never asked.
scope_case push README.md true

# every other job of the round trip runs only when the scope job says so, and needs
# it to read its output; a job that did not would run on a pull request the round trip
# does not cover.
expect "the round trip's jobs all read the scope job's output" 0 "all read the scope job" \
  node --input-type=module - "$repository" <<'JS'
import { pathToFileURL } from "node:url";
const root = process.argv[2];
const { readWorkflow } = await import(pathToFileURL(`${root}/.github/scripts/workflow-reader.mjs`));
const jobs = readWorkflow(`${root}/.github/workflows/merge-checks.yaml`).jobs;
const names = ["update-feed-pack", "update-feed", "update-feed-app", "update-feed-app-macos"];
const want = "needs.update-feed-scope.outputs.run == 'true'";
for (const name of names) {
  const needs = [jobs[name]?.needs ?? []].flat();
  if (!needs.includes("update-feed-scope") || jobs[name]?.if !== want) {
    console.error(`${name} does not need update-feed-scope and run only on its run output`);
    process.exit(1);
  }
}
console.log("all read the scope job's output");
JS

# the archive's lockfile check reads its list of accepted advisories from here.
[[ -f "${repository}/app/tauri-cli.deny.toml" ]] || {
  echo "FAIL app/tauri-cli.deny.toml is missing" >&2
  failures=$((failures + 1))
}

if [[ $failures -ne 0 ]]; then
  echo "${failures} update tool case(s) failed." >&2
  exit 1
fi
echo "All update tool cases passed."
