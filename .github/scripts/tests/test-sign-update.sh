#!/usr/bin/env bash
# runs release.yaml's sign-update scripts through run-sign-update.sh against a
# stand-in cargo-tauri and a stand-in unshare, which record how they were called.
# covered, each as a case below: a signature for the build's MSI and for the Mac update
# archive, made by the hash-checked signer under unshare with the two secrets in its
# environment and nowhere in the output; and a refusal, before the signer runs, of a
# changed MSI, an MSI the build's SHA256SUMS does not list once, an update archive
# that is a symbolic link or whose hash is not the one sign-macos output (changed, or
# not a hash at all), a changed signer, and an empty key or password. a two-file list signs both files and the archive,
# and corruption of any refuses the whole list before any signer runs. merge-checks.yaml's
# update-feed job runs the same scripts with the real signer and a throwaway key.
# the extractor's --job form refuses, each as a case: the wrong number of arguments
# (status 2 and the usage), a job the workflow lacks, and a run step whose script
# lacks the `# <job id>: <name>` first line (status 1 and a message).
# the step that lifts AppArmor's user namespace limit runs ahead of the signer, with
# a stand-in sudo, against a limit file of 1, of 0 and absent: it calls sudo only for 1.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
runner="${here}/run-sign-update.sh"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT

version=1.2.3
msi="marshal-${version}-windows-x64.msi"
archive="marshal-${version}-macos-arm64.app.tar.gz"
key="KEY-6c1f0e93a7"
password="PASSWORD-2b9d44e0"

# the stand-in signer writes a signature beside its file argument and records its
# arguments and the two variables where the stand-in unshare tells it, so a signer
# called without unshare fails. it drains standard input, so a signer left holding
# the loop's file list loses the names after the first.
cat >"${work}/cargo-tauri" <<'SIGNER'
#!/usr/bin/env bash
set -euo pipefail
cat >/dev/null
printf '%s\n' "$*" >>"${STANDIN_RECORD}.signer"
printf 'key=%s password=%s\n' "${TAURI_SIGNING_PRIVATE_KEY-}" "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD-}" >>"${STANDIN_RECORD}.secrets"
printf 'c2lnbmF0dXJl\n' >"${!#}.sig"
SIGNER
chmod +x "${work}/cargo-tauri"
line="$(sha256sum "${work}/cargo-tauri")"
tool_sha256="${line%% *}"

# SYSTEM_BIN for the scripts: the real awk and sha256sum, an unshare that
# records its options and runs the rest, and a sudo that records its arguments
# and runs nothing. the record path reaches it through a
# file, since each step runs with only its own environment.
bin="${work}/bin"
mkdir "$bin"
ln -s "$(command -v awk)" "${bin}/awk"
ln -s "$(command -v sha256sum)" "${bin}/sha256sum"
cat >"${bin}/unshare" <<UNSHARE
#!/usr/bin/env bash
set -euo pipefail
record="\$(<"${work}/record-path")"
options=()
while [[ "\${1:-}" == --* ]]; do
  options+=("\$1")
  shift
done
printf '%s\n' "\${options[*]}" >>"\${record}.unshare"
STANDIN_RECORD="\$record" exec "\$@"
UNSHARE
chmod +x "${bin}/unshare"
cat >"${bin}/sudo" <<SUDO
#!/usr/bin/env bash
set -euo pipefail
printf '%s\\n' "\$*" >>"\$(<"${work}/record-path").sudo"
SUDO
chmod +x "${bin}/sudo"

failures=0
fail() {
  echo "FAIL $*" >&2
  failures=$((failures + 1))
}

# run_case <name> <SHA256SUMS file> [VAR=value...] -- <file>...: runs the scripts
# in a directory of the case's own, with the update archive archive_path and the hash
# archive_sha256 that sign-macos is taken to have output for it; sets status, output and
# record.
run_case() {
  local name="$1" sums="$2"
  shift 2
  local environment=()
  while [[ "${1:-}" != -- ]]; do
    [[ $# -gt 0 ]] || { fail "${name}: missing -- before files"; return; }
    environment+=("$1")
    shift
  done
  shift
  record="${work}/${name}/record"
  mkdir -p "${work}/${name}"
  echo "$record" >"${work}/record-path"
  status=0
  output="$(env SIGN_VERSION="$version" SIGN_TAURI_CLI_SHA256="$tool_sha256" \
    SIGN_MACOS_UPDATE_SHA256="$archive_sha256" \
    SIGN_KEY="$key" SIGN_PASSWORD="$password" SIGN_SYSTEM_BIN="$bin" "${environment[@]}" \
    bash "$runner" "${work}/${name}/run" "$sums" "${work}/cargo-tauri" "$archive_path" "$@" 2>&1)" || status=$?
}

# expect_refusal <name> <text>: the case failed naming <text>, and never signed.
expect_refusal() {
  if [[ $status -eq 0 ]]; then
    fail "$1: the scripts passed: ${output}"
  elif [[ "$output" != *"$2"* ]]; then
    fail "$1: the output does not contain '$2': ${output}"
  elif [[ -e "${record}.signer" ]]; then
    fail "$1: the signer ran"
  else
    echo "ok   $1"
  fi
}

printf 'windows installer\n' >"${work}/${msi}"
(cd "$work" && sha256sum "$msi" >"${work}/SHA256SUMS")
# the Mac update archive, which the build's SHA256SUMS does not list, and the hash
# sign-macos is taken to have output for it.
printf 'mac update archive\n' >"${work}/${archive}"
line="$(sha256sum "${work}/${archive}")"
archive_sha256="${line%% *}"
archive_path="${work}/${archive}"

run_case pass "${work}/SHA256SUMS" -- "${work}/${msi}"
if [[ $status -ne 0 ]]; then
  fail "a signature for the build's MSI and the update archive: exit ${status}: ${output}"
else
  signature="${output##*$'\n'}"
  msi_signature="$(tail -n 2 <<<"$output" | head -n 1)"
  expected_calls="$(printf 'signer sign --app-version %s signing/%s\n' "$version" "$msi" "$version" "$archive")"
  if [[ "$msi_signature" != */signature/"${msi}.sig" || ! -f "$msi_signature" ]]; then
    fail "the MSI's signature is not signature/${msi}.sig: ${msi_signature}"
  elif [[ "$signature" != */signature/"${archive}.sig" || ! -f "$signature" ]]; then
    fail "the update archive's signature is not signature/${archive}.sig: ${signature}"
  elif [[ "$(<"${record}.signer")" != "$expected_calls" ]]; then
    fail "the signer was called as: $(<"${record}.signer")"
  elif [[ "$(<"${record}.unshare")" != $'--map-root-user --net\n--map-root-user --net' ]]; then
    fail "the signer did not run under unshare --map-root-user --net: $(cat "${record}.unshare" 2>&1)"
  elif [[ "$(<"${record}.secrets")" != "$(printf 'key=%s password=%s\n' "$key" "$password" "$key" "$password")" ]]; then
    fail "the signer did not get the two secrets: $(<"${record}.secrets")"
  elif [[ "$output" == *"$key"* || "$output" == *"$password"* ]]; then
    fail "a secret appears in the job's output"
  else
    echo "ok   a signature for the build's MSI and the update archive, by the signer under unshare, with the secrets in its environment only"
  fi
fi

# the user namespace step calls sudo exactly when the limit file exists and holds
# something other than 0. it reads a fixed /proc path, so each state runs a copy of
# the extracted script with that path replaced by a file of the test's own.
knob=/proc/sys/kernel/apparmor_restrict_unprivileged_userns
sysctl_call="sysctl -w kernel.apparmor_restrict_unprivileged_userns=0"
userns_scripts=("${work}"/pass/run/scripts/*-userns.sh)
userns_script="${userns_scripts[0]}"
if [[ ${#userns_scripts[@]} -ne 1 || ! -f "$userns_script" ]]; then
  fail "the runner extracted no single user namespace script: ${userns_scripts[*]}"
elif [[ "$(grep -owF -- "$knob" "$userns_script" | wc -l)" != 1 ]]; then
  fail "the user namespace script does not name ${knob} exactly once"
else
  # run_userns <state: the file's contents, or absent> <wanted sudo record>
  run_userns() {
    local state="$1" want="$2" dir="${work}/userns-${1}" calls
    mkdir -p "$dir"
    sed "s|${knob}|${dir}/knob|" "$userns_script" >"${dir}/userns.sh"
    [[ "$state" == absent ]] || printf '%s\n' "$state" >"${dir}/knob"
    echo "${dir}/record" >"${work}/record-path"
    if ! env -i PATH=/usr/bin:/bin SYSTEM_BIN="$bin" bash --noprofile --norc -eo pipefail "${dir}/userns.sh" >"${dir}/output" 2>&1; then
      fail "the user namespace step failed with the limit file ${state}: $(<"${dir}/output")"
      return
    fi
    calls="$(cat "${dir}/record.sudo" 2>/dev/null || true)"
    if [[ "$calls" != "$want" ]]; then
      fail "the user namespace step called sudo as '${calls}' with the limit file ${state}, not '${want}'"
    else
      echo "ok   the user namespace step with the limit file ${state}"
    fi
  }
  run_userns 1 "$sysctl_call"
  run_userns 0 ""
  run_userns absent ""
fi

extra=stand-in-update.archive
printf 'another update file\n' >"${work}/${extra}"
(cd "$work" && sha256sum "$msi" "$extra" >"${work}/two-file-sums")
node - "${here}/../../workflows/release.yaml" "${work}/two-files.yaml" "$extra" <<'WORKFLOW'
const fs = require("node:fs");
const [source, target, extra] = process.argv.slice(2);
const workflow = fs.readFileSync(source, "utf8");
const from = '"marshal-${VERSION}-windows-x64.msi" > checked-files';
if (workflow.split(from).length !== 2) {
  throw new Error("the workflow does not declare its checked-file list exactly once");
}
fs.writeFileSync(target, workflow.replace(from,
  '"marshal-${VERSION}-windows-x64.msi" \\\n            "' + extra + '" > checked-files'));
WORKFLOW

run_case two-files "${work}/two-file-sums" SIGN_WORKFLOW="${work}/two-files.yaml" -- "${work}/${msi}" "${work}/${extra}"
if [[ $status -ne 0 ]]; then
  fail "two checked files: exit ${status}: ${output}"
else
  expected_calls="$(printf 'signer sign --app-version %s signing/%s\n' "$version" "$msi" "$version" "$extra" "$version" "$archive")"
  expected_paths="$(printf '%s/run/job/signature/%s.sig\n' "${work}/two-files" "$msi" "${work}/two-files" "$extra" "${work}/two-files" "$archive")"
  if [[ "$(<"${record}.signer")" != "$expected_calls" ]]; then
    fail "two checked files: the signer calls were: $(<"${record}.signer")"
  elif [[ "$(<"${record}.unshare")" != $'--map-root-user --net\n--map-root-user --net\n--map-root-user --net' ]]; then
    fail "two checked files: every signer call must run under unshare"
  elif [[ "$(<"${record}.secrets")" != "$(printf 'key=%s password=%s\n' "$key" "$password" "$key" "$password" "$key" "$password")" ]]; then
    fail "two checked files: every signer call must receive the secrets"
  elif [[ "$(printf '%s\n' "$output" | tail -n 3)" != "$expected_paths" ]]; then
    fail "two checked files: the runner did not return every signature path: ${output}"
  elif [[ "$output" == *"$key"* || "$output" == *"$password"* ]]; then
    fail "two checked files: a secret appears in the output"
  else
    for file in "$msi" "$extra" "$archive"; do
      signature="${work}/two-files/run/job/signature/${file}.sig"
      if [[ ! -f "$signature" || "$(<"$signature")" != c2lnbmF0dXJl ]]; then
        fail "two checked files: no expected signature for ${file}"
      fi
    done
    echo "ok   both checked files and the update archive signed under unshare, with secrets only in the environment"
  fi
fi

cp "${work}/${msi}" "${work}/changed.msi"
printf 'changed\n' >>"${work}/changed.msi"
mkdir -p "${work}/changed"
mv "${work}/changed.msi" "${work}/changed/${msi}"
run_case changed-msi "${work}/SHA256SUMS" -- "${work}/changed/${msi}"
expect_refusal "a changed MSI" "${msi} has SHA-256"

run_case two-files-changed-msi "${work}/two-file-sums" SIGN_WORKFLOW="${work}/two-files.yaml" -- "${work}/changed/${msi}" "${work}/${extra}"
expect_refusal "a changed first file of two, before any signer runs" "${msi} has SHA-256"
cp "${work}/${extra}" "${work}/changed/${extra}"
printf 'changed\n' >>"${work}/changed/${extra}"
run_case two-files-changed-extra "${work}/two-file-sums" SIGN_WORKFLOW="${work}/two-files.yaml" -- "${work}/${msi}" "${work}/changed/${extra}"
expect_refusal "a changed second file of two, before any signer runs" "${extra} has SHA-256"

printf '%s  %s\n' "$(cut -d' ' -f1 "${work}/SHA256SUMS")" other.msi >"${work}/unlisted-sums"
run_case unlisted "${work}/unlisted-sums" -- "${work}/${msi}"
expect_refusal "an MSI the build's SHA256SUMS does not list" "does not list ${msi} exactly once"

cat "${work}/SHA256SUMS" "${work}/SHA256SUMS" >"${work}/twice-sums"
run_case twice "${work}/twice-sums" -- "${work}/${msi}"
expect_refusal "an MSI the build's SHA256SUMS lists twice" "does not list ${msi} exactly once"

run_case changed-tool "${work}/SHA256SUMS" SIGN_TAURI_CLI_SHA256="$(printf '0%.0s' {1..64})" -- "${work}/${msi}"
expect_refusal "a changed signer" "cargo-tauri has SHA-256"

run_case empty-key "${work}/SHA256SUMS" SIGN_KEY= -- "${work}/${msi}"
expect_refusal "an empty key" "must both be set"

run_case empty-password "${work}/SHA256SUMS" SIGN_PASSWORD= -- "${work}/${msi}"
expect_refusal "an empty password" "must both be set"

# the update archive is checked against the hash sign-macos output, not the build's list.
mkdir -p "${work}/changed-archive"
cp "${work}/${archive}" "${work}/changed-archive/${archive}"
printf 'changed\n' >>"${work}/changed-archive/${archive}"
archive_path="${work}/changed-archive/${archive}"
run_case changed-archive "${work}/SHA256SUMS" -- "${work}/${msi}"
expect_refusal "an update archive that differs from the hash sign-macos output" "${archive} has SHA-256"
# a link to the right archive has the right hash, so only the regular-file guard refuses it.
mkdir -p "${work}/linked-archive"
ln -s "${work}/${archive}" "${work}/linked-archive/${archive}"
archive_path="${work}/linked-archive/${archive}"
run_case linked-archive "${work}/SHA256SUMS" -- "${work}/${msi}"
expect_refusal "an update archive that is a symbolic link" "update/${archive} is not a regular file"
archive_path="${work}/${archive}"
run_case other-archive-hash "${work}/SHA256SUMS" SIGN_MACOS_UPDATE_SHA256="$(printf '0%.0s' {1..64})" -- "${work}/${msi}"
expect_refusal "a sign-macos hash that is not the archive's" "not the $(printf '0%.0s' {1..64}) that sign-macos output"
for bad in "not-a-hash" "${archive_sha256}0" "$(tr 'a-f' 'A-F' <<<"$archive_sha256")"; do
  run_case "bad-archive-hash-${#bad}-${bad:0:3}" "${work}/SHA256SUMS" SIGN_MACOS_UPDATE_SHA256="$bad" -- "${work}/${msi}"
  expect_refusal "a sign-macos hash '${bad:0:12}' that is not a SHA-256" "is not a SHA-256"
done

# expect_extractor_refusal <name> <status> <text> <argument>...: extract-run-scripts.mjs
# --job exits with <status> printing <text>. each call starts from an empty
# ${work}/extractor-out, so a refusal that wrote steps.json fails only its own case.
expect_extractor_refusal() {
  local name="$1" want_status="$2" text="$3"
  shift 3
  rm -rf "${work}/extractor-out"
  status=0
  output="$(node "${here}/extract-run-scripts.mjs" --job "$@" 2>&1)" || status=$?
  if [[ $status -ne $want_status ]]; then
    fail "${name}: exit ${status}, not ${want_status}: ${output}"
  elif [[ "$output" != *"$text"* ]]; then
    fail "${name}: the output does not contain '${text}': ${output}"
  elif [[ -e "${work}/extractor-out/steps.json" ]]; then
    fail "${name}: steps.json was written"
  else
    echo "ok   $name"
  fi
}

release="${here}/../../workflows/release.yaml"
expect_extractor_refusal "the extractor's --job with too few arguments" 2 \
  "Usage: extract-run-scripts.mjs --step" "$release" sign-update
expect_extractor_refusal "the extractor's --job with too many arguments" 2 \
  "Usage: extract-run-scripts.mjs --step" "$release" sign-update "${work}/extractor-out" extra
expect_extractor_refusal "the extractor's --job for a job the workflow lacks" 1 \
  "has no job no-such-job with steps" "$release" no-such-job "${work}/extractor-out"

cat >"${work}/unmarked.yaml" <<'UNMARKED'
jobs:
  sign-update:
    steps:
      - name: Sign
        run: |
          echo signing
UNMARKED
expect_extractor_refusal "the extractor's --job for a script without its marker line" 1 \
  'the script of step "Sign" does not start with a "# sign-update: <name>" marker line' \
  "${work}/unmarked.yaml" sign-update "${work}/extractor-out"

if [[ $failures -ne 0 ]]; then
  echo "${failures} sign-update case(s) failed." >&2
  exit 1
fi
echo "All sign-update cases passed."
