#!/usr/bin/env bash
# runs check-release-shape.mjs against copies of the workflows, first unchanged
# (it must pass) and then with one change at a time (each must fail, and name
# the cause). every change is one the release record forbids. a sweep that
# neutralises one thing at a time in a copy of the check turns at least one case
# red for each problem() call and each named pattern: the refusals and throws of
# the script analysis, the case-insensitive flags of the secret and status
# patterns, the words kept out of assemble-signed, the forms of a write to
# SHA256SUMS, the protected variable names and the commands that name a variable
# to assign it. that holds per call, not per condition, so the update archive's
# hand-over, whose calls join several conditions, has a case for each. members of a
# ban list and alternatives inside one regex are not individually covered. the cases
# cover: an Environment on any job or step but sign-update and sign-macos, in a `.yml`
# workflow, or in a workflow a pull request calls; a signing secret read by an
# indirect name, an APPLE_ secret read anywhere but sign-macos, an UPDATE_FEED_ secret read anywhere but sign-update's
# sign step, in any case, sign-macos reading an UPDATE_FEED_ secret or
# APPLE_INSTALLER_P12_BASE64, or reading an Apple secret in a step or an entry
# that does not name it, sign-update reading an APPLE_ secret, any secret read in
# the release workflows outside sign-update and sign-macos, in sign-update outside
# its sign step, in the sign step outside its two env entries, or in sign-macos
# outside the env entries of its check, keychain and notarize steps;
# release.yaml triggered by anything but a dispatch; a job without its guard,
# its runner, its permissions, its timeout or its place in the chain; in
# sign-update, a checkout, another action, an action not on a major tag or with
# another input, a package manager, a fetcher, an interpreter, a tool called by
# name or at a path the job does not use, a `shell:`, an unmarked script or a
# `${{ }}` in one, a reference to the repository's files or to GITHUB_PATH,
# GITHUB_ENV or GITHUB_OUTPUT, an assignment to PATH, BASH_ENV or ENV, a command
# that names one of them to assign it, SYSTEM_BIN without its line, with another
# default or assigned, a script the analysis refuses (a command substitution or
# a quoted one run as a command, a backtick, an unterminated quote or
# arithmetic expansion, one that holds a command, a find option, a trap to
# something that is no function, or a trap's body), the signer run another way,
# $SYSTEM_BIN/unshare used in any step but the sign step or not once there, and a
# user namespace step that is missing, repeated, not before the sign step,
# unguarded, another command or another text; in sign-macos, a runner other than
# macos-latest, other permissions, no Environment, a checkout, another action or
# an artifact input, an update archive hash output taken from another step, an
# archive step with another id, no marker or a second one, with its archive or
# output line changed or repeated, and an upload of the archive that is missing,
# repeated or from another folder, a script without its marker, a tool called by name or outside
# its list, a command outside its list, a write to GITHUB_ENV beyond the one
# export or to GITHUB_PATH, a condition or `always()` anywhere but its clean-up
# and notary log upload, a check step that does not name a tool, and `hdiutil
# create` arguments other than the app job's, and a check step or the app job's
# measuring step that leaves tar out; in verify-macos, a runner other
# than macos-latest, other permissions, an Environment, a cache, a checkout that
# keeps credentials, a download of the update archive that is missing, repeated, from
# another artifact or into another folder, and a call of test-signed-dmg.sh that is
# missing, repeated, one argument short with the archive still last, or checking
# another file; in assemble-signed, a disk image hash other than sign-macos's
# output, a download of the disk image under another name or into another path, a
# copy that does not match that path, the same for the update archive, a feed
# check without its --recorded hash or with another, a changed call and a changed
# attested subject; in update-tool, a checkout that
# keeps credentials, a cache, no mise action, a `shell:` or a timeout beyond
# its bound; a feed checked against another key, without the checker's hashing
# block exactly once, as written, or with its run before it or not exactly
# once, with the word check, FEED_CHECK_SHA256, update-tools or
# marshal-feed-check on any other line (quoted or in a comment too), against a
# SHA-256 from another update-tool output, or without unsigned/SHA256SUMS; a
# line before the feed check run that names latest.json without writing it, and
# any line after the run but the feed's hash and the signed-mode call; an
# assemble step that does not name its mode; an attest subject list that is not
# five non-sum files; a step condition that could skip a check; a write to
# SHA256SUMS in the build's assemble job; a Mac app job that is missing, holds a secret,
# signs, uses a cache or an action other than checkout and artifact upload, does
# not check the compiler's host target or write the release version before it
# compiles, joins the unsigned set or leaves a measured tool out; PATH, BASH_ENV,
# ENV, SYSTEM_BIN or SYSTEM_SBIN set in release.yaml; and a way past a failed
# job, whatever the case of its status function. a change the test cannot find in the files fails
# the test, so it cannot go stale and pass.
# shellcheck disable=SC2016 # the texts the changes find and replace are literal, not expansions.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repository="$(cd "${here}/../../.." && pwd)"
check="${repository}/.github/scripts/check-release-shape.mjs"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT

pristine="${work}/pristine"
mkdir -p "${pristine}/.github"
cp -r "${repository}/.github/workflows" "${pristine}/.github/workflows"

failures=0

# alter <file> <exact text> <replacement>: replaces the first occurrence, and
# fails the test if there is none.
alter() {
  node -e '
const fs = require("node:fs");
const [file, from, to] = process.argv.slice(1);
const text = fs.readFileSync(file, "utf8");
const index = text.indexOf(from);
if (index === -1) {
  console.error("the test cannot find the text to change in " + file + ": " + from);
  process.exit(3);
}
fs.writeFileSync(file, text.slice(0, index) + to + text.slice(index + from.length));
' "$@"
}

# expect_pass <name>
expect_pass() {
  local output status=0
  output="$(node "$check" "$pristine" 2>&1)" || status=$?
  if [[ $status -ne 0 ]]; then
    echo "FAIL ${1}: exit ${status}: ${output}" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${1}"
  fi
}

# expect_pass_with <name> <file under the root> <exact text> <replacement>: the
# check must still pass on a copy with one change, which shows the rule it
# might trip over is not stricter than the change needs.
expect_pass_with() {
  local name="$1" root output status=0
  root="${work}/case-${name//[^a-zA-Z0-9]/-}"
  cp -r "$pristine" "$root"
  alter "${root}/$2" "$3" "$4" || {
    echo "FAIL ${name}: the change could not be made" >&2
    failures=$((failures + 1))
    return
  }
  output="$(node "$check" "$root" 2>&1)" || status=$?
  if [[ $status -ne 0 ]]; then
    echo "FAIL ${name}: exit ${status}: ${output}" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${name}"
  fi
}

# expect_fail <name> <text the output must hold> <file under the root> <exact text> <replacement> [<file> <text> <replacement>]...
expect_fail() {
  local name="$1" want="$2" root output status=0
  shift 2
  root="${work}/case-${name//[^a-zA-Z0-9]/-}"
  cp -r "$pristine" "$root"
  while [[ $# -gt 0 ]]; do
    alter "${root}/$1" "$2" "$3" || {
      echo "FAIL ${name}: the change could not be made" >&2
      failures=$((failures + 1))
      return
    }
    shift 3
  done
  output="$(node "$check" "$root" 2>&1)" || status=$?
  if [[ $status -ne 1 ]]; then
    echo "FAIL ${name}: exit ${status}, expected 1: ${output}" >&2
    failures=$((failures + 1))
  elif [[ "$output" != *"$want"* ]]; then
    echo "FAIL ${name}: the output does not hold '${want}': ${output}" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${name}"
  fi
}

# expect_fail_new_file <name> <text the output must hold> <file under the root> <content> [<file> <text> <replacement>]...:
# adds a file the unchanged workflows do not have, and then makes the changes, if any.
expect_fail_new_file() {
  local name="$1" want="$2" root output status=0 new="$3" content="$4"
  shift 4
  root="${work}/case-${name//[^a-zA-Z0-9]/-}"
  cp -r "$pristine" "$root"
  printf '%s' "$content" >"${root}/${new}"
  while [[ $# -gt 0 ]]; do
    alter "${root}/$1" "$2" "$3" || {
      echo "FAIL ${name}: the change could not be made" >&2
      failures=$((failures + 1))
      return
    }
    shift 3
  done
  output="$(node "$check" "$root" 2>&1)" || status=$?
  if [[ $status -ne 1 ]]; then
    echo "FAIL ${name}: exit ${status}, expected 1: ${output}" >&2
    failures=$((failures + 1))
  elif [[ "$output" != *"$want"* ]]; then
    echo "FAIL ${name}: the output does not hold '${want}': ${output}" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${name}"
  fi
}

# expect_fail_without <name> <text the output must hold> <file under the root>: removes a file.
expect_fail_without() {
  local name="$1" want="$2" root output status=0
  root="${work}/case-${name//[^a-zA-Z0-9]/-}"
  cp -r "$pristine" "$root"
  rm -- "${root}/$3"
  output="$(node "$check" "$root" 2>&1)" || status=$?
  if [[ $status -ne 1 ]]; then
    echo "FAIL ${name}: exit ${status}, expected 1: ${output}" >&2
    failures=$((failures + 1))
  elif [[ "$output" != *"$want"* ]]; then
    echo "FAIL ${name}: the output does not hold '${want}': ${output}" >&2
    failures=$((failures + 1))
  else
    echo "ok   ${name}"
  fi
}

release=.github/workflows/release.yaml
release_build=.github/workflows/release-build.yaml
merge_checks=.github/workflows/merge-checks.yaml

expect_pass "the unchanged workflows"

# the lines the changes below are made at.
guard="    if: github.ref == 'refs/heads/main' && needs.plan.outputs.version != ''"
assemble_header=$'  assemble-signed:\n    name: Assemble The Signed Release Files\n'
assemble_needs_list=$'    needs: [plan, build, update-tool, sign-update, sign-macos, verify-macos]\n'
assemble_needs="${assemble_needs_list}${guard}"
assemble_runner=$'    runs-on: ubuntu-latest\n    timeout-minutes: 10\n    permissions:\n      contents: read\n    outputs:\n      artifact: marshal-release-signed'
assemble_check=$'      - name: Check The Hashes, Write The Feed And Check It, And Write SHA256SUMS\n        env:\n          VERSION: ${{ needs.plan.outputs.version }}'
mac_header=$'  sign-macos:\n    name: Sign And Notarize The Mac App\n'
mac_needs=$'    needs: [plan, build]\n'"$guard"
mac_runner=$'    runs-on: macos-latest\n    timeout-minutes: 60\n    environment: release\n    permissions:\n      contents: read\n'
mac_check_env=$'          APPLE_TEAM_ID: ${{ vars.APPLE_TEAM_ID }}\n        run: |\n          # sign-macos: check\n'
mac_hash_marker=$'          # sign-macos: hash\n'
mac_cleanup_step=$'      - name: Delete The Keychain And The Key Files\n        if: always()\n        run: |\n          # sign-macos: cleanup\n'
mac_log_upload=$'      - name: Upload The Notary Log\n        if: always()\n'
verify_header=$'  verify-macos:\n    name: Verify The Signed Mac Disk Image\n'
verify_needs=$'    needs: [plan, build, sign-macos]\n'"$guard"
verify_runner=$'    runs-on: macos-latest\n    timeout-minutes: 20\n    permissions:\n      contents: read\n'
verify_checkout=$'    steps:\n      - name: Checkout\n        uses: actions/checkout@v7\n        with:\n          persist-credentials: false\n      - name: Download The Unsigned Mac App'
sign_header=$'  sign-update:\n    name: Sign The Update\n'
sign_needs=$'    needs: [plan, build, update-tool, sign-macos]\n'"$guard"
sign_runner=$'    runs-on: ubuntu-latest\n    timeout-minutes: 15\n    environment: release\n    permissions:\n      contents: read\n'
sign_key=$'          TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.UPDATE_FEED_SIGNING_KEY }}\n'
check_marker=$'          # sign-update: check\n'
sign_marker=$'          # sign-update: sign\n'
tool_header=$'  update-tool:\n    name: Build The Update Tools\n'
tool_needs="${tool_header}"$'    needs: plan\n'"$guard"
tool_runs_on=$'    runs-on: ubuntu-latest\n    # twice the whole time'
tool_limits=$'    timeout-minutes: 15\n    permissions:\n      contents: read\n    outputs:\n      tauri_cli_sha256'
attest_header=$'  attest:\n    name: Attest The Build Provenance\n'
attest_download=$'      - name: Download The Release Files\n        uses: actions/download-artifact@v8\n        with:\n          name: marshal-release-signed\n          path: release-files\n      # the same check'
release_download=$'      - name: Download The Release Files\n        uses: actions/download-artifact@v8\n        with:\n          name: marshal-release-signed\n          path: release-files\n      - name: Release'
# the user namespace step, whole, and the lines of it the cases change.
userns_step=$'      # unshare --map-root-user needs the user namespace limit AppArmor sets on\n      # Ubuntu 24.04 and later lifted. a runner without the limit never calls sudo.\n      - name: Lift The User Namespace Limit\n        run: |\n          # sign-update: userns\n          set -euo pipefail\n          : "${SYSTEM_BIN:=/usr/bin}"\n          knob=/proc/sys/kernel/apparmor_restrict_unprivileged_userns\n          if [[ -f "$knob" && "$(<"$knob")" != 0 ]]; then\n            "$SYSTEM_BIN/sudo" sysctl -w kernel.apparmor_restrict_unprivileged_userns=0\n          fi\n'
userns_guarded_sudo=$'          if [[ -f "$knob" && "$(<"$knob")" != 0 ]]; then\n            "$SYSTEM_BIN/sudo" sysctl -w kernel.apparmor_restrict_unprivileged_userns=0\n          fi\n'
userns_marker=$'          # sign-update: userns\n'
# a download step that is not the signer's, to put between two steps.
extra_download=$'      - name: Download Again\n        uses: actions/download-artifact@v8\n        with:\n          name: update-tools\n          path: ${{ runner.temp }}/update-tools\n'

# the messages each secret rule ends with, which only that rule writes.
signing_secret_rule="; a signing secret may be read only by name, in release.yaml's sign-update sign step and sign-macos steps"
apple_secret_rule="; only release.yaml's sign-macos may read an APPLE_ secret"
feed_secret_rule="; only release.yaml's sign-update sign step may read an UPDATE_FEED_ secret"
release_secret_rule="; no job of the release workflows but sign-update and sign-macos may read a secret"
signing_job_secret_rule="; sign-update may read a secret only in its sign step"
sign_step_secret_rule="; the sign step may read a secret only in its two env entries"
mac_job_secret_rule="; sign-macos may read a secret only in the env entry of its check, keychain or notarize step that names it, and only one of its five Apple secrets"

echo "-- the Environment --"
# sign-update and sign-macos are the two jobs that may declare one.
for job in plan build update-tool verify-macos assemble-signed attest release; do
  expect_fail "an Environment on ${job}" "job ${job} declares an environment" \
    "$release" $'\n  '"${job}"$':\n    name: ' $'\n  '"${job}"$':\n    environment: release\n    name: '
done
expect_fail "an Environment in release-build.yaml" "release-build.yaml: job assemble declares an environment" \
  "$release_build" $'  assemble:\n    name: Assemble The Release Files\n' $'  assemble:\n    name: Assemble The Release Files\n    environment: release\n'
expect_fail "an Environment on the build leg" "release-build.yaml: job build declares an environment" \
  "$release_build" $'  build:\n    name: Build windows-x64\n' $'  build:\n    name: Build windows-x64\n    environment: release\n'
expect_fail "an Environment in merge-checks.yaml" "merge-checks.yaml: job sneaky declares an environment" \
  "$merge_checks" $'jobs:\n' $'jobs:\n  sneaky:\n    runs-on: ubuntu-latest\n    environment: release\n    steps:\n      - run: echo hi\n'
expect_fail "an Environment in a step of sign-update" "a step of job sign-update declares an environment" \
  "$release" $'      - name: Download The Build\'s Release Files\n        uses: actions/download-artifact@v8\n        with:\n          name: ${{ needs.build.outputs.artifact }}\n          path: unsigned\n      - name: Download The Update Tools' $'      - name: Download The Build\'s Release Files\n        environment: release\n        uses: actions/download-artifact@v8\n        with:\n          name: ${{ needs.build.outputs.artifact }}\n          path: unsigned\n      - name: Download The Update Tools'
expect_fail "an Environment in a step of another job" "a step of job update-tool declares an environment" \
  "$release" $'      - name: Build The Update Tools\n' $'      - name: Build The Update Tools\n        environment: release\n'
expect_fail "sign-update in another Environment" "job sign-update declares an environment; only release.yaml's sign-update and sign-macos may, and only \`release\`" \
  "$release" "$sign_runner" $'    runs-on: ubuntu-latest\n    timeout-minutes: 15\n    environment: production\n    permissions:\n      contents: read\n'
expect_fail "sign-update without the Environment" "release.yaml sign-update must declare \`environment: release\`" \
  "$release" "$sign_runner" $'    runs-on: ubuntu-latest\n    timeout-minutes: 15\n    permissions:\n      contents: read\n'
expect_fail "an Environment in a step of sign-macos" "a step of job sign-macos declares an environment" \
  "$release" $'      - name: Download The Unsigned Mac App\n        timeout-minutes: 3\n' $'      - name: Download The Unsigned Mac App\n        environment: release\n        timeout-minutes: 3\n'
expect_fail "sign-macos in another Environment" "job sign-macos declares an environment; only release.yaml's sign-update and sign-macos may, and only \`release\`" \
  "$release" "$mac_runner" $'    runs-on: macos-latest\n    timeout-minutes: 60\n    environment: production\n    permissions:\n      contents: read\n'
expect_fail "sign-macos without the Environment" "release.yaml sign-macos must declare \`environment: release\`" \
  "$release" "$mac_runner" $'    runs-on: macos-latest\n    timeout-minutes: 60\n    permissions:\n      contents: read\n'
expect_fail "verify-macos with the Environment" "release.yaml verify-macos must declare no environment" \
  "$release" "$verify_runner" $'    runs-on: macos-latest\n    timeout-minutes: 20\n    environment: release\n    permissions:\n      contents: read\n'
expect_fail_new_file "an Environment in a .yml workflow" "extra.yml: job sneaky declares an environment" \
  .github/workflows/extra.yml $'name: Extra\non:\n  workflow_dispatch:\njobs:\n  sneaky:\n    runs-on: ubuntu-latest\n    environment: release\n    steps:\n      - run: echo hi\n'
expect_fail_new_file "a pull request workflow that calls a local workflow with an Environment" "a workflow that declares an environment" \
  .github/workflows/envcall.yaml $'name: Env Call\non:\n  workflow_call:\njobs:\n  deploy:\n    runs-on: ubuntu-latest\n    environment: release\n    steps:\n      - run: echo hi\n' \
  "$merge_checks" $'jobs:\n' $'jobs:\n  sneaky:\n    uses: ./.github/workflows/envcall.yaml\n'
expect_fail "a pull request workflow that calls a workflow it cannot be checked against" "which this check cannot follow" \
  "$merge_checks" $'jobs:\n' $'jobs:\n  sneaky:\n    uses: someone/else/.github/workflows/sign.yaml@main\n'
expect_fail "release.yaml triggered by pull requests" "release.yaml is triggered by" \
  "$release" $'on:\n  workflow_dispatch:\n' $'on:\n  workflow_dispatch:\n  pull_request:\n'

echo "-- the signing secrets, by name --"
# a signing secret is read only by sign-update's sign step, in any workflow.
expect_fail "a signing secret in attest" "reads \${{ secrets.APPLE_P12_PASSWORD }}${apple_secret_rule}" \
  "$release" "$attest_header" "$attest_header"$'    env:\n      PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n'
expect_fail "a signing secret in assemble-signed's step" "release.yaml: jobs.assemble-signed.steps[6].env.P8 reads \${{ secrets.APPLE_NOTARY_KEY_P8 }}${apple_secret_rule}" \
  "$release" "$assemble_check" $'      - name: Check The Hashes, Write The Feed And Check It, And Write SHA256SUMS\n        env:\n          P8: ${{ secrets.APPLE_NOTARY_KEY_P8 }}\n          VERSION: ${{ needs.plan.outputs.version }}'
expect_fail "a signing secret in the workflow's env" "release.yaml: env.P12 reads \${{ secrets.APPLE_INSTALLER_P12_BASE64 }}${apple_secret_rule}" \
  "$release" $'permissions:\n  contents: read\n' $'permissions:\n  contents: read\n\nenv:\n  P12: ${{ secrets.APPLE_INSTALLER_P12_BASE64 }}\n'
expect_fail "a signing secret read by bracket" "reads \${{ secrets['APPLE_P12_PASSWORD'] }}${signing_secret_rule}" \
  "$release" "$attest_header" "$attest_header"$'    env:\n      PASSWORD: ${{ secrets[\'APPLE_P12_PASSWORD\'] }}\n'
expect_fail "every secret read through toJSON" "reads \${{ toJSON(secrets) }}${signing_secret_rule}" \
  "$release" "$attest_header" "$attest_header"$'    env:\n      ALL: ${{ toJSON(secrets) }}\n'
expect_fail "a signing secret read in upper case" "reads \${{ SECRETS.UPDATE_FEED_SIGNING_KEY }}${feed_secret_rule}" \
  "$release" $'permissions:\n  contents: read\n' $'permissions:\n  contents: read\n\nenv:\n  K: ${{ SECRETS.UPDATE_FEED_SIGNING_KEY }}\n'
expect_fail "secrets: inherit on the build job" "release.yaml: jobs.build.secrets passes every secret on${signing_secret_rule}" \
  "$release" $'    uses: ./.github/workflows/release-build.yaml\n' $'    uses: ./.github/workflows/release-build.yaml\n    secrets: inherit\n'
expect_fail "a signing secret in a pull request workflow" "merge-checks.yaml: jobs.sneaky.env.PASSWORD reads \${{ secrets.APPLE_P12_PASSWORD }}${apple_secret_rule}" \
  "$merge_checks" $'jobs:\n' $'jobs:\n  sneaky:\n    runs-on: ubuntu-latest\n    env:\n      PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n    steps:\n      - run: echo hi\n'
# GitHub reads secret names and the context name without regard to case.
expect_fail "a signing secret read in lower case in a pull request workflow" "merge-checks.yaml: jobs.sneaky.env.PASSWORD reads \${{ secrets.apple_p12_password }}${apple_secret_rule}" \
  "$merge_checks" $'jobs:\n' $'jobs:\n  sneaky:\n    runs-on: ubuntu-latest\n    env:\n      PASSWORD: ${{ secrets.apple_p12_password }}\n    steps:\n      - run: echo hi\n'
expect_fail "an update-feed secret read in lower case in a pull request workflow" "merge-checks.yaml: jobs.sneaky.env.KEY reads \${{ secrets.update_feed_signing_key }}${feed_secret_rule}" \
  "$merge_checks" $'jobs:\n' $'jobs:\n  sneaky:\n    runs-on: ubuntu-latest\n    env:\n      KEY: ${{ secrets.update_feed_signing_key }}\n    steps:\n      - run: echo hi\n'
expect_fail "every secret read through toJSON in upper case in a pull request workflow" "merge-checks.yaml: jobs.sneaky.env.ALL reads \${{ toJSON(SECRETS) }}${signing_secret_rule}" \
  "$merge_checks" $'jobs:\n' $'jobs:\n  sneaky:\n    runs-on: ubuntu-latest\n    env:\n      ALL: ${{ toJSON(SECRETS) }}\n    steps:\n      - run: echo hi\n'
expect_fail "a signing secret read by bracket on SECRETS in a pull request workflow" "merge-checks.yaml: jobs.sneaky.env.PASSWORD reads \${{ SECRETS['APPLE_P12_PASSWORD'] }}${signing_secret_rule}" \
  "$merge_checks" $'jobs:\n' $'jobs:\n  sneaky:\n    runs-on: ubuntu-latest\n    env:\n      PASSWORD: ${{ SECRETS[\'APPLE_P12_PASSWORD\'] }}\n    steps:\n      - run: echo hi\n'
# the update-feed secrets are signing secrets too.
expect_fail "the update-feed key in a pull request workflow" "merge-checks.yaml: jobs.sneaky.env.KEY reads \${{ secrets.UPDATE_FEED_SIGNING_KEY }}${feed_secret_rule}" \
  "$merge_checks" $'jobs:\n' $'jobs:\n  sneaky:\n    runs-on: ubuntu-latest\n    env:\n      KEY: ${{ secrets.UPDATE_FEED_SIGNING_KEY }}\n    steps:\n      - run: echo hi\n'
expect_fail "the update-feed password in a pull request workflow" "merge-checks.yaml: jobs.sneaky.env.PASSWORD reads \${{ secrets.UPDATE_FEED_SIGNING_KEY_PASSWORD }}${feed_secret_rule}" \
  "$merge_checks" $'jobs:\n' $'jobs:\n  sneaky:\n    runs-on: ubuntu-latest\n    env:\n      PASSWORD: ${{ secrets.UPDATE_FEED_SIGNING_KEY_PASSWORD }}\n    steps:\n      - run: echo hi\n'
expect_fail_new_file "every secret passed on in a .yml workflow" "extra.yml: jobs.sneaky.secrets passes every secret on${signing_secret_rule}" \
  .github/workflows/extra.yml $'name: Extra\non:\n  workflow_dispatch:\njobs:\n  sneaky:\n    uses: ./.github/workflows/release-build.yaml\n    secrets: inherit\n'
expect_fail "a signing secret in release-build.yaml" "release-build.yaml: jobs.assemble.env.PASSWORD reads \${{ secrets.APPLE_P12_PASSWORD }}${apple_secret_rule}" \
  "$release_build" $'  assemble:\n    name: Assemble The Release Files\n' $'  assemble:\n    name: Assemble The Release Files\n    env:\n      PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n'
# another workflow keeps the name rule alone: a secret of another name passes.
expect_pass_with "another workflow's own secret" \
  "$merge_checks" $'jobs:\n' $'jobs:\n  sneaky:\n    runs-on: ubuntu-latest\n    env:\n      TOKEN: ${{ secrets.OTHER_TOKEN }}\n    steps:\n      - run: echo hi\n'

echo "-- sign-macos's and sign-update's secrets, by job --"
# each job reads only its own secrets, and an Apple secret is read only in the env entry of the step that needs it.
expect_fail "sign-macos reading an update-feed secret" "release.yaml: jobs.sign-macos.steps[1].env.KEY reads \${{ secrets.UPDATE_FEED_SIGNING_KEY }}; sign-macos may not read an UPDATE_FEED_ secret" \
  "$release" "$mac_check_env" $'          KEY: ${{ secrets.UPDATE_FEED_SIGNING_KEY }}\n        run: |\n          # sign-macos: check\n'
expect_fail "sign-update reading an Apple secret in its check step" "release.yaml: jobs.sign-update.steps[3].env.PASSWORD reads \${{ secrets.APPLE_P12_PASSWORD }}${apple_secret_rule}" \
  "$release" $'          TAURI_CLI_SHA256: ${{ needs.update-tool.outputs.tauri_cli_sha256 }}\n' $'          TAURI_CLI_SHA256: ${{ needs.update-tool.outputs.tauri_cli_sha256 }}\n          PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n'
expect_fail "sign-update's sign step reading an Apple secret" "reads \${{ secrets.APPLE_P12_PASSWORD }}${apple_secret_rule}" \
  "$release" "$sign_key" "$sign_key"$'          TAURI_SIGNING_PRIVATE_KEY_PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n' \
  "$release" $'          TAURI_SIGNING_PRIVATE_KEY_PASSWORD: ${{ secrets.UPDATE_FEED_SIGNING_KEY_PASSWORD }}\n' ""
expect_fail "sign-macos reading the Installer certificate" "release.yaml: jobs.sign-macos.steps[1].env.APPLE_INSTALLER_P12_BASE64 reads \${{ secrets.APPLE_INSTALLER_P12_BASE64 }}; sign-macos may not read APPLE_INSTALLER_P12_BASE64" \
  "$release" "$mac_check_env" $'          APPLE_INSTALLER_P12_BASE64: ${{ secrets.APPLE_INSTALLER_P12_BASE64 }}\n        run: |\n          # sign-macos: check\n'
expect_fail "sign-macos reading another Apple secret" "sign-macos may read only APPLE_APPLICATION_P12_BASE64, APPLE_P12_PASSWORD, APPLE_NOTARY_KEY_P8, APPLE_NOTARY_TEAM_KEY_ID, APPLE_NOTARY_ISSUER_ID" \
  "$release" "$mac_check_env" $'          APPLE_OTHER: ${{ secrets.APPLE_OTHER }}\n        run: |\n          # sign-macos: check\n'
expect_fail "sign-macos reading an Apple secret in a step that does not need any" "release.yaml: jobs.sign-macos.steps[9].env.APPLE_P12_PASSWORD reads \${{ secrets.APPLE_P12_PASSWORD }}; sign-macos may read APPLE_P12_PASSWORD only in the env entry named APPLE_P12_PASSWORD of its check and keychain steps" \
  "$release" $'      - name: Hash The Signed Disk Image\n        id: hash\n        env:\n' $'      - name: Hash The Signed Disk Image\n        id: hash\n        env:\n          APPLE_P12_PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n'
expect_fail "sign-macos's keychain step reading a notary secret" "sign-macos may read APPLE_NOTARY_KEY_P8 only in the env entry named APPLE_NOTARY_KEY_P8 of its check and notarize steps" \
  "$release" $'        run: |\n          # sign-macos: keychain\n' $'          APPLE_NOTARY_KEY_P8: ${{ secrets.APPLE_NOTARY_KEY_P8 }}\n        run: |\n          # sign-macos: keychain\n'
expect_fail "sign-macos's notarize step reading a certificate secret" "sign-macos may read APPLE_P12_PASSWORD only in the env entry named APPLE_P12_PASSWORD of its check and keychain steps" \
  "$release" $'        run: |\n          # sign-macos: notarize\n' $'          APPLE_P12_PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n        run: |\n          # sign-macos: notarize\n'
expect_fail "an Apple secret set under another name in sign-macos's keychain step" "sign-macos may read APPLE_P12_PASSWORD only in the env entry named APPLE_P12_PASSWORD" \
  "$release" $'          APPLE_P12_PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n        run: |\n          # sign-macos: keychain' $'          PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n        run: |\n          # sign-macos: keychain'
expect_fail "sign-macos's keychain step without its password" "release.yaml sign-macos: the keychain step must set APPLE_P12_PASSWORD to \${{ secrets.APPLE_P12_PASSWORD }}" \
  "$release" $'          APPLE_P12_PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n        run: |\n          # sign-macos: keychain' $'        run: |\n          # sign-macos: keychain'
expect_fail "an Apple entry of sign-macos read from another secret" "the keychain step must set APPLE_P12_PASSWORD to" \
  "$release" $'          APPLE_P12_PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n        run: |\n          # sign-macos: keychain' $'          APPLE_P12_PASSWORD: ${{ secrets.OTHER_PASSWORD }}\n        run: |\n          # sign-macos: keychain'
expect_fail "an Apple secret expanded inside sign-macos's script" "release.yaml: jobs.sign-macos.steps[9].run reads" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          echo "${{ secrets.APPLE_P12_PASSWORD }}"\n'
expect_fail "a secret in sign-macos's job env" "release.yaml: jobs.sign-macos.env.TOKEN reads \${{ secrets.NPM_TOKEN }}${mac_job_secret_rule}" \
  "$release" "$mac_header" "$mac_header"$'    env:\n      TOKEN: ${{ secrets.NPM_TOKEN }}\n'
expect_fail "a secret of another name in a step of sign-macos" "release.yaml: jobs.sign-macos.steps[1].env.TOKEN reads \${{ secrets.NPM_TOKEN }}${mac_job_secret_rule}" \
  "$release" "$mac_check_env" $'          TOKEN: ${{ secrets.NPM_TOKEN }}\n        run: |\n          # sign-macos: check\n'
expect_fail "an Apple secret in verify-macos" "release.yaml: jobs.verify-macos.env.PASSWORD reads \${{ secrets.APPLE_P12_PASSWORD }}${apple_secret_rule}" \
  "$release" "$verify_header" "$verify_header"$'    env:\n      PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n'

echo "-- any secret in the release workflows --"
# a name the signing rule does not know, so that only the any-secret rule can fail.
expect_fail "any secret in update-tool" "release.yaml: jobs.update-tool.env.TOKEN reads \${{ secrets.NPM_TOKEN }}${release_secret_rule}" \
  "$release" "$tool_header" "$tool_header"$'    env:\n      TOKEN: ${{ secrets.NPM_TOKEN }}\n'
expect_fail "any secret in release-build.yaml" "release-build.yaml: jobs.assemble.env.TOKEN reads \${{ secrets.NPM_TOKEN }}${release_secret_rule}" \
  "$release_build" $'  assemble:\n    name: Assemble The Release Files\n' $'  assemble:\n    name: Assemble The Release Files\n    env:\n      TOKEN: ${{ secrets.NPM_TOKEN }}\n'
expect_fail "any secret in the workflow's env" "release.yaml: env.TOKEN reads \${{ secrets.NPM_TOKEN }}${release_secret_rule}" \
  "$release" $'permissions:\n  contents: read\n' $'permissions:\n  contents: read\n\nenv:\n  TOKEN: ${{ secrets.NPM_TOKEN }}\n'

expect_fail "any secret read in upper case" "release.yaml: jobs.update-tool.env.TOKEN reads \${{ SECRETS.NPM_TOKEN }}${release_secret_rule}" \
  "$release" "$tool_header" "$tool_header"$'    env:\n      TOKEN: ${{ SECRETS.NPM_TOKEN }}\n'

echo "-- sign-update's secrets --"
expect_fail "a secret of another name in a step of sign-update that does not sign" "release.yaml: jobs.sign-update.steps[3].env.TOKEN reads \${{ secrets.NPM_TOKEN }}${signing_job_secret_rule}" \
  "$release" $'          TAURI_CLI_SHA256: ${{ needs.update-tool.outputs.tauri_cli_sha256 }}\n' $'          TAURI_CLI_SHA256: ${{ needs.update-tool.outputs.tauri_cli_sha256 }}\n          TOKEN: ${{ secrets.NPM_TOKEN }}\n'
expect_fail "the key in sign-update's check step" "release.yaml: jobs.sign-update.steps[3].env.KEY reads \${{ secrets.UPDATE_FEED_SIGNING_KEY }}${signing_job_secret_rule}" \
  "$release" $'          TAURI_CLI_SHA256: ${{ needs.update-tool.outputs.tauri_cli_sha256 }}\n' $'          TAURI_CLI_SHA256: ${{ needs.update-tool.outputs.tauri_cli_sha256 }}\n          KEY: ${{ secrets.UPDATE_FEED_SIGNING_KEY }}\n'
expect_fail "a secret in sign-update's job env" "release.yaml: jobs.sign-update.env.TOKEN reads \${{ secrets.NPM_TOKEN }}${signing_job_secret_rule}" \
  "$release" "$sign_header" "$sign_header"$'    env:\n      TOKEN: ${{ secrets.NPM_TOKEN }}\n'
expect_fail "another secret in the sign step's env" "release.yaml: jobs.sign-update.steps[5].env.TOKEN reads \${{ secrets.GITHUB_TOKEN }}${sign_step_secret_rule}" \
  "$release" "$sign_key" "$sign_key"$'          TOKEN: ${{ secrets.GITHUB_TOKEN }}\n'
expect_fail "a secret expanded inside the sign step's run" "release.yaml: jobs.sign-update.steps[5].run reads" \
  "$release" "$sign_marker" "$sign_marker"$'          echo "${{ secrets.NPM_TOKEN }}"\n'
expect_fail "the sign step's own secret expanded inside its run" "${sign_step_secret_rule}" \
  "$release" "$sign_marker" "$sign_marker"$'          echo "${{ secrets.UPDATE_FEED_SIGNING_KEY }}"\n'
expect_fail "a secret in the sign step's condition" "release.yaml: jobs.sign-update.steps[5].if reads" \
  "$release" $'      - name: Sign The Update Files\n' $'      - name: Sign The Update Files\n        if: ${{ secrets.NPM_TOKEN != \'\' }}\n'
expect_fail "the key read from another secret" "the sign step must set TAURI_SIGNING_PRIVATE_KEY to" \
  "$release" "$sign_key" $'          TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.OTHER_KEY }}\n'
expect_fail "the password read from another secret" "the sign step must set TAURI_SIGNING_PRIVATE_KEY_PASSWORD to" \
  "$release" $'secrets.UPDATE_FEED_SIGNING_KEY_PASSWORD }}\n' $'secrets.OTHER_PASSWORD }}\n'

echo "-- assemble-signed --"
expect_fail "assemble-signed with an extra permission" "release.yaml assemble-signed must hold exactly" \
  "$release" "$assemble_runner" $'    runs-on: ubuntu-latest\n    timeout-minutes: 10\n    permissions:\n      contents: read\n      id-token: write\n    outputs:\n      artifact: marshal-release-signed'
expect_fail "assemble-signed with contents: write" "release.yaml assemble-signed must hold exactly" \
  "$release" "$assemble_runner" $'    runs-on: ubuntu-latest\n    timeout-minutes: 10\n    permissions:\n      contents: write\n    outputs:\n      artifact: marshal-release-signed'
expect_fail "assemble-signed with a timeout beyond 10 minutes" "release.yaml assemble-signed must set timeout-minutes to at most 10" \
  "$release" "$assemble_runner" $'    runs-on: ubuntu-latest\n    timeout-minutes: 30\n    permissions:\n      contents: read\n    outputs:\n      artifact: marshal-release-signed'
expect_fail "assemble-signed on a self-hosted runner" "release.yaml assemble-signed must run on ubuntu-latest" \
  "$release" "$assemble_runner" $'    runs-on: [self-hosted, linux]\n    timeout-minutes: 10\n    permissions:\n      contents: read\n    outputs:\n      artifact: marshal-release-signed'
expect_fail "assemble-signed with a checkout that keeps credentials" "release.yaml assemble-signed: a checkout does not set persist-credentials: false" \
  "$release" "$assemble_runner"$'\n    steps:\n      - name: Checkout\n        uses: actions/checkout@v7\n        with:\n          persist-credentials: false\n' "$assemble_runner"$'\n    steps:\n      - name: Checkout\n        uses: actions/checkout@v7\n'
expect_fail "assemble-signed that does not call the script" "release.yaml assemble-signed does not run .github/scripts/assemble-release.sh" \
  "$release" 'bash .github/scripts/assemble-release.sh signed "$VERSION" dist "$windows_sha256"' 'bash .github/scripts/other.sh signed "$VERSION" dist "$windows_sha256"'
expect_fail "assemble-signed that writes no feed" "does not write the feed with write-update-feed.sh" \
  "$release" 'bash .github/scripts/write-update-feed.sh' 'bash .github/scripts/other-feed.sh'
expect_fail "assemble-signed in unsigned mode" "does not run assemble-release.sh in signed mode" \
  "$release" 'assemble-release.sh signed' 'assemble-release.sh unsigned'
expect_fail "assemble-signed without a mode" "does not run assemble-release.sh in signed mode" \
  "$release" 'assemble-release.sh signed "$VERSION"' 'assemble-release.sh "$VERSION"'
expect_fail "assemble-signed that does not check the feed" "does not run the feed check on dist/latest.json" \
  "$release" '"$check" dist/latest.json' 'echo dist/latest.json'
expect_fail "assemble-signed with a commented-out feed check" "does not run the feed check on dist/latest.json" \
  "$release" '"$check" dist/latest.json' '# "$check" dist/latest.json'
feed_check='"$check" dist/latest.json "$VERSION" unsigned/SHA256SUMS "windows-x86_64=dist/${windows_msi}" "darwin-aarch64=dist/${macos_archive}" --recorded "${macos_archive}=${MACOS_UPDATE_SHA256}"'
guarded_feed_check="${feed_check} || exit 1"
expect_fail "assemble-signed without the feed check failure guard" "does not run the feed check on dist/latest.json" \
  "$release" "$guarded_feed_check" "$feed_check"
expect_fail "assemble-signed with a disabled feed check failure guard" "does not run the feed check on dist/latest.json" \
  "$release" "$guarded_feed_check" "${feed_check} || exit 0"
expect_fail "assemble-signed with a successful feed check fallback" "does not run the feed check on dist/latest.json" \
  "$release" "$guarded_feed_check" "${feed_check} || true"
expect_fail "assemble-signed that disables errexit before an unguarded feed check" "does not run the feed check on dist/latest.json" \
  "$release" "$guarded_feed_check" $'set +e\n          '"$feed_check"
expect_pass_with "assemble-signed with errexit disabled and the feed check failure guard" \
  "$release" "$guarded_feed_check" $'set +e\n          '"$guarded_feed_check"
expect_fail "assemble-signed that ignores a failed feed check" "does not run the feed check on dist/latest.json" \
  "$release" '--recorded "${macos_archive}=${MACOS_UPDATE_SHA256}"' '--recorded "${macos_archive}=${MACOS_UPDATE_SHA256}" || true'
expect_fail "assemble-signed that checks the feed against another key" "the release checks the feed against the committed key" \
  "$release" '"$check" dist/latest.json' '"$check" --public-key other.pub dist/latest.json'
expect_fail "assemble-signed that passes a key override in another step" "the release checks the feed against the committed key" \
  "$release" "$assemble_check" $'      - name: Check The Hashes, Write The Feed And Check It, And Write SHA256SUMS\n        env:\n          KEY: --public-key\n          VERSION: ${{ needs.plan.outputs.version }}'
check_line=$'          check="${RUNNER_TEMP}/update-tools/marshal-feed-check"\n'
hash_line=$'          line="$(sha256sum "$check")"\n'
chmod_line=$'          chmod 0755 "$check"\n'
block="${check_line}${hash_line}"$'          if [[ "${line%% *}" != "$FEED_CHECK_SHA256" ]]; then\n            echo "error: marshal-feed-check has SHA-256 ${line%% *}, not the ${FEED_CHECK_SHA256} update-tool built" >&2\n            exit 1\n          fi\n'"${chmod_line}"
block_problem="the hashing block is not exactly as the release record writes it"
echo "-- the feed checker's hashing block --"
expect_fail "assemble-signed that compares the feed check's SHA-256 with another value" "$block_problem" \
  "$release" '!= "$FEED_CHECK_SHA256" ]]' '!= "$VERSION" ]]'
expect_fail "assemble-signed that hashes another file" "$block_problem" \
  "$release" 'sha256sum "$check")"' 'sha256sum -b "$check")"'
expect_fail "assemble-signed that goes on after a feed check with another SHA-256" "$block_problem" \
  "$release" 'update-tool built" >&2'$'\n            exit 1' 'update-tool built" >&2'$'\n            exit 0'
expect_fail "assemble-signed with a line inside the block" "$block_problem" \
  "$release" "$hash_line" "${hash_line}          line=x"$'\n'
expect_fail "assemble-signed that makes the feed check executable before hashing it" "$block_problem" \
  "$release" "$chmod_line" "" \
  "$release" "$hash_line" "${chmod_line}${hash_line}"
expect_fail "assemble-signed that sets check after hashing" "$block_problem" \
  "$release" "${check_line}${hash_line}" "${hash_line}${check_line}"
expect_fail "assemble-signed without the block" "$block_problem" \
  "$release" "$block" ""
expect_fail "assemble-signed with the block twice" "$block_problem" \
  "$release" "$block" "${block}${block}"
expect_fail "assemble-signed with the block broken up" "$block_problem" \
  "$release" "$chmod_line" $'          true\n'"$chmod_line"

echo "-- the feed check run --"
expect_fail "assemble-signed that runs the feed check before the block" "runs the feed check before the hashing block" \
  "$release" "$guarded_feed_check" "" \
  "$release" "$block" "          ${guarded_feed_check}"$'\n'"${block}"
expect_fail "assemble-signed that runs the feed check twice" "runs the feed check on dist/latest.json more than once" \
  "$release" "$guarded_feed_check" "${guarded_feed_check}"$'\n          '"${guarded_feed_check}"
expect_fail "assemble-signed that compares with another update-tool output" "FEED_CHECK_SHA256 is not \`\${{ needs.update-tool.outputs.feed_check_sha256 }}\`" \
  "$release" 'FEED_CHECK_SHA256: ${{ needs.update-tool.outputs.feed_check_sha256 }}' 'FEED_CHECK_SHA256: ${{ needs.update-tool.outputs.tauri_cli_sha256 }}'
expect_fail "assemble-signed without the comparing step's FEED_CHECK_SHA256 entry" "FEED_CHECK_SHA256 is not" \
  "$release" $'          FEED_CHECK_SHA256: ${{ needs.update-tool.outputs.feed_check_sha256 }}\n' ""

echo "-- the words the rest of the job does not hold --"
# outside <command> <word>: the command after the block must fail naming the word.
outside() {
  expect_fail "assemble-signed with ${1} after the block" "has the word ${2} outside the hashing block and the feed check run" \
    "$release" "$chmod_line" "${chmod_line}          ${1}"$'\n'
}
outside 'check=/tmp/evil' check
outside 'getopts "a" check' check
outside '"${RUNNER_TEMP}/x/marshal-feed-"check' check
outside 'export FEED_CHECK_SHA256=x' FEED_CHECK_SHA256
outside 'echo "FEED_CHECK_SHA256=x" >> "$GITHUB_ENV"' FEED_CHECK_SHA256
outside 'chmod 0755 "${RUNNER_TEMP}"/update-tools/*' update-tools
outside 'echo marshal-feed-check' marshal-feed-check
outside 'echo "the check failed"' check
outside 'echo "FEED_CHECK_SHA256 is unset"' FEED_CHECK_SHA256
outside 'echo "update-tools"' update-tools
outside 'echo "marshal-feed-check"' marshal-feed-check
outside 'true # check' check
outside 'true # FEED_CHECK_SHA256' FEED_CHECK_SHA256
outside 'true # update-tools' update-tools
outside 'true # marshal-feed-check' marshal-feed-check
expect_pass_with "assemble-signed with a message that says checksum" \
  "$release" "$chmod_line" "${chmod_line}"$'          echo "checksum ok"\n'
expect_pass_with "assemble-signed with a message that says checked" \
  "$release" "$chmod_line" "${chmod_line}"$'          echo "checked"\n'
expect_pass_with "assemble-signed with a message that says line=1" \
  "$release" "$chmod_line" "${chmod_line}"$'          echo "line=1"\n'
feed_hash_line='line="$(sha256sum dist/latest.json)"'
feed_write='bash .github/scripts/write-update-feed.sh "$VERSION" dist/latest.json "windows-x86_64=dist/${windows_msi}=signature/${windows_msi}.sig"'
assemble_signed_call='bash .github/scripts/assemble-release.sh signed "$VERSION" dist "$windows_sha256" "$windows_msi_sha256" "$MACOS_DMG_SHA256" "$MACOS_UPDATE_SHA256" "${line%% *}"'
tail_problem="the lines after the feed check run must be exactly"
expect_fail "assemble-signed that rewrites the feed between the check and its hash" "$tail_problem" \
  "$release" "$feed_hash_line" $'echo tampered > dist/latest.json\n          '"$feed_hash_line"
expect_fail "assemble-signed that rewrites the feed after the signed call" "$tail_problem" \
  "$release" "$assemble_signed_call" "${assemble_signed_call}"$'\n          echo tampered > dist/latest.json'
expect_fail "assemble-signed that writes the feed a second time after the check" "$tail_problem" \
  "$release" "$feed_hash_line" "${feed_write}"$'\n          '"$feed_hash_line"
expect_fail "assemble-signed that renames the feed after the check" "$tail_problem" \
  "$release" "$feed_hash_line" $'mv other.json dist/latest.json\n          '"$feed_hash_line"
expect_fail "assemble-signed whose hash line is swapped for another file's" "$tail_problem" \
  "$release" "$feed_hash_line" 'line="$(sha256sum dist/marshal.exe)"'
expect_fail "assemble-signed whose signed call is swapped for another call" "$tail_problem" \
  "$release" "$assemble_signed_call" 'bash .github/scripts/assemble-release.sh signed "$VERSION" dist "$windows_msi_sha256" "$windows_sha256" "$MACOS_DMG_SHA256" "$MACOS_UPDATE_SHA256" "${line%% *}"'
expect_fail "assemble-signed whose signed call passes no disk image hash" "$tail_problem" \
  "$release" "$assemble_signed_call" 'bash .github/scripts/assemble-release.sh signed "$VERSION" dist "$windows_sha256" "$windows_msi_sha256" "$MACOS_UPDATE_SHA256" "${line%% *}"'
expect_fail "assemble-signed whose signed call passes the MSI's hash for the disk image" "$tail_problem" \
  "$release" "$assemble_signed_call" 'bash .github/scripts/assemble-release.sh signed "$VERSION" dist "$windows_sha256" "$windows_msi_sha256" "$windows_msi_sha256" "$MACOS_UPDATE_SHA256" "${line%% *}"'
expect_fail "assemble-signed whose signed call puts the disk image's hash last" "$tail_problem" \
  "$release" "$assemble_signed_call" 'bash .github/scripts/assemble-release.sh signed "$VERSION" dist "$windows_sha256" "$windows_msi_sha256" "$MACOS_UPDATE_SHA256" "${line%% *}" "$MACOS_DMG_SHA256"'
expect_fail "assemble-signed whose signed call passes no update archive hash" "$tail_problem" \
  "$release" "$assemble_signed_call" 'bash .github/scripts/assemble-release.sh signed "$VERSION" dist "$windows_sha256" "$windows_msi_sha256" "$MACOS_DMG_SHA256" "${line%% *}"'
expect_fail "assemble-signed whose signed call passes the disk image's hash for the update archive" "$tail_problem" \
  "$release" "$assemble_signed_call" 'bash .github/scripts/assemble-release.sh signed "$VERSION" dist "$windows_sha256" "$windows_msi_sha256" "$MACOS_DMG_SHA256" "$MACOS_DMG_SHA256" "${line%% *}"'
expect_fail "assemble-signed whose signed call puts the update archive's hash before the disk image's" "$tail_problem" \
  "$release" "$assemble_signed_call" 'bash .github/scripts/assemble-release.sh signed "$VERSION" dist "$windows_sha256" "$windows_msi_sha256" "$MACOS_UPDATE_SHA256" "$MACOS_DMG_SHA256" "${line%% *}"'
expect_fail "assemble-signed whose signed call puts the update archive's hash last" "$tail_problem" \
  "$release" "$assemble_signed_call" 'bash .github/scripts/assemble-release.sh signed "$VERSION" dist "$windows_sha256" "$windows_msi_sha256" "$MACOS_DMG_SHA256" "${line%% *}" "$MACOS_UPDATE_SHA256"'
expect_fail "assemble-signed that hashes the feed twice" "$tail_problem" \
  "$release" "$feed_hash_line" "${feed_hash_line}"$'\n          '"$feed_hash_line"
expect_fail "assemble-signed without the feed's hash line" "$tail_problem" \
  "$release" $'          '"$feed_hash_line"$'\n' ""
expect_fail "assemble-signed with a command after the signed call" "$tail_problem" \
  "$release" "$assemble_signed_call" "${assemble_signed_call}"$'\n          chmod 0644 dist/marshal.exe'
expect_fail "assemble-signed that names latest.json before the check without writing it" "names latest.json without writing it with write-update-feed.sh" \
  "$release" $'          # against the committed public key' $'          echo tampered > dist/latest.json\n          # against the committed public key'
expect_pass_with "assemble-signed whose feed write is split over lines after the feed's name" \
  "$release" $'write-update-feed.sh "$VERSION" dist/latest.json \\' $'write-update-feed.sh "$VERSION" \\\n            dist/latest.json \\'
expect_pass_with "assemble-signed with a comment that names latest.json before the check" \
  "$release" $'          # against the committed public key' $'          # dist/latest.json comes from the line above\n          # against the committed public key'
expect_pass_with "assemble-signed that writes the feed a second time before the check" \
  "$release" $'          # against the committed public key' "          ${feed_write}"$'\n          # against the committed public key'
expect_fail "assemble-signed that runs the feed check without unsigned/SHA256SUMS" "does not run the feed check with unsigned/SHA256SUMS among its arguments" \
  "$release" '"$VERSION" unsigned/SHA256SUMS "windows-x86_64=dist/${windows_msi}" "darwin-aarch64=dist/${macos_archive}" --recorded' '"$VERSION" "windows-x86_64=dist/${windows_msi}" "darwin-aarch64=dist/${macos_archive}" --recorded'

echo "-- the update archive in assemble-signed --"
update_env=$'          MACOS_UPDATE_SHA256: ${{ needs.sign-macos.outputs.macos_update_sha256 }}\n'
recorded_option='--recorded "${macos_archive}=${MACOS_UPDATE_SHA256}"'
recorded_problem="must run the feed check with --recorded \"\${macos_archive}=\${MACOS_UPDATE_SHA256}\" exactly once"
expect_fail "assemble-signed that runs the feed check without the archive's recorded hash" "$recorded_problem" \
  "$release" " ${recorded_option}" ""
expect_fail "assemble-signed that records the disk image's hash for the archive" "$recorded_problem" \
  "$release" "$recorded_option" '--recorded "${macos_archive}=${MACOS_DMG_SHA256}"'
expect_fail "assemble-signed that records a hash for another file" "$recorded_problem" \
  "$release" "$recorded_option" '--recorded "${windows_msi}=${MACOS_UPDATE_SHA256}"'
expect_fail "assemble-signed that records the archive's hash twice" "$recorded_problem" \
  "$release" "$recorded_option" "${recorded_option} ${recorded_option}"
expect_fail "assemble-signed that records a hash for a second file" "$recorded_problem" \
  "$release" "$recorded_option" "${recorded_option} --recorded \"\${windows_msi}=\${windows_msi_sha256}\""
update_problem="release.yaml assemble-signed: MACOS_UPDATE_SHA256 is not \`\${{ needs.sign-macos.outputs.macos_update_sha256 }}\`, sign-macos's output"
# the entry of assemble-signed's step, which follows the disk image's hash, not sign-update's.
update_entry="${update_env}"$'        run: |\n          set -euo pipefail\n          windows='
expect_fail "assemble-signed with the archive's hash from another output" "$update_problem" \
  "$release" "$update_entry" $'          MACOS_UPDATE_SHA256: ${{ needs.sign-macos.outputs.macos_dmg_sha256 }}\n        run: |\n          set -euo pipefail\n          windows='
expect_fail "assemble-signed with the archive's hash from another job" "$update_problem" \
  "$release" "$update_entry" $'          MACOS_UPDATE_SHA256: ${{ needs.build.outputs.app_sha256 }}\n        run: |\n          set -euo pipefail\n          windows='
expect_fail "assemble-signed with a fixed archive hash" "$update_problem" \
  "$release" "$update_entry" $'          MACOS_UPDATE_SHA256: 0000000000000000000000000000000000000000000000000000000000000000\n        run: |\n          set -euo pipefail\n          windows='
expect_fail "assemble-signed without the archive hash entry" "$update_problem" \
  "$release" "$update_entry" $'        run: |\n          set -euo pipefail\n          windows='
update_download=$'          name: marshal-macos-update\n          path: update-macos\n'
expect_fail "assemble-signed that downloads another artifact for the archive" "release.yaml assemble-signed must download marshal-macos-update, the update archive sign-macos uploads, exactly once" \
  "$release" "$update_download" $'          name: marshal-macos-app\n          path: update-macos\n'
expect_fail "assemble-signed that does not download the archive" "release.yaml assemble-signed must download marshal-macos-update, the update archive sign-macos uploads, exactly once" \
  "$release" $'      - name: Download The Mac Update Archive\n        uses: actions/download-artifact@v8\n        with:\n'"$update_download" ""
expect_fail "assemble-signed that downloads the archive into another path" "release.yaml assemble-signed: the download of marshal-macos-update must be into update-macos, not update" \
  "$release" "$update_download" $'          name: marshal-macos-update\n          path: update\n'
update_copy='cp "update-macos/${macos_archive}" dist'
update_copy_problem="the update archive must be copied into dist with exactly cp"
expect_fail "assemble-signed that copies the archive from another path" "$update_copy_problem" \
  "$release" "$update_copy" 'cp "update/${macos_archive}" dist'
expect_fail "assemble-signed that copies the archive from the unsigned set" "$update_copy_problem" \
  "$release" "$update_copy" 'cp "unsigned/${macos_archive}" dist'
expect_fail "assemble-signed that copies another file for the archive" "$update_copy_problem" \
  "$release" "$update_copy" 'cp "update-macos/${windows_msi}" dist'
expect_fail "assemble-signed that copies the archive to another directory" "$update_copy_problem" \
  "$release" "$update_copy" 'cp "update-macos/${macos_archive}" .'
expect_fail "assemble-signed that does not copy the archive" "$update_copy_problem" \
  "$release" $'          '"$update_copy"$'\n' ""
expect_fail "assemble-signed that copies the archive twice" "$update_copy_problem" \
  "$release" "$update_copy" "${update_copy}"$'\n          '"${update_copy}"
expect_fail "assemble-signed that names the archive as another file" "must name the update archive exactly once, with macos_archive=" \
  "$release" 'macos_archive="marshal-${VERSION}-macos-arm64.app.tar.gz"' 'macos_archive="marshal-${VERSION}-macos-arm64-app.zip"'
expect_fail "assemble-signed with a line that names the archive besides its uses" "names the update archive besides its name, its copy, its feed entry and the feed check" \
  "$release" "$update_copy" "${update_copy}"$'\n          echo tampered > "dist/${macos_archive}"'
expect_fail "assemble-signed with a changed download path and a copy that follows it" "must be into update-macos, not update" \
  "$release" "$update_download" $'          name: marshal-macos-update\n          path: update\n' \
  "$release" "$update_copy" 'cp "update/${macos_archive}" dist'
# the feed check's option, spelled with quotes the shell takes off.
expect_fail "assemble-signed that records a second hash with the option quoted" "$recorded_problem" \
  "$release" "$recorded_option" "${recorded_option} \"--recorded\" \"\${windows_msi}=\${windows_msi_sha256}\""
expect_fail "assemble-signed that records the archive's hash a second time with the option single-quoted" "$recorded_problem" \
  "$release" "$recorded_option" "${recorded_option} '--recorded' \"\${macos_archive}=\${MACOS_UPDATE_SHA256}\""
# a write to the archive by its file name, which the variable's uses do not cover.
archive_literal='"dist/marshal-${VERSION}-macos-arm64.app.tar.gz"'
expect_fail "assemble-signed that copies another file over the archive by its literal name" "$update_copy_problem" \
  "$release" "$update_copy" "${update_copy}"$'\n          cp other.tar.gz '"${archive_literal}"
expect_fail "assemble-signed that writes the archive by its literal name" "names the update archive besides its name, its copy, its feed entry and the feed check" \
  "$release" "$update_copy" "${update_copy}"$'\n          echo tampered > '"${archive_literal}"
expect_fail "assemble-signed with a second line that holds the feed entry's text" "names the update archive besides its name, its copy, its feed entry and the feed check" \
  "$release" "$update_copy" "${update_copy}"$'\n          cp other.tar.gz "darwin-aarch64=dist/${macos_archive}=x"'
expect_fail "assemble-signed whose feed write names the archive another way" "names the update archive besides its name, its copy, its feed entry and the feed check" \
  "$release" '"darwin-aarch64=dist/${macos_archive}=signature/${macos_archive}.sig"' '"darwin-aarch64=dist/${macos_archive}=signature/${windows_msi}.sig"'

echo "-- the update archive's hand-over from sign-macos to verify-macos --"
update_upload=$'          name: marshal-macos-update\n          path: update\n          retention-days: 14\n'
update_upload_problem="release.yaml sign-macos must upload update as marshal-macos-update exactly once"
expect_fail "sign-macos that does not upload the archive" "$update_upload_problem" \
  "$release" $'      - name: Upload The Update Archive\n        uses: actions/upload-artifact@v7\n        with:\n'"${update_upload}"$'          if-no-files-found: error\n' ""
expect_fail "sign-macos that uploads the archive from another folder" "$update_upload_problem" \
  "$release" "$update_upload" $'          name: marshal-macos-update\n          path: signed\n          retention-days: 14\n'
expect_fail "sign-macos that uploads the archive's artifact twice" "$update_upload_problem" \
  "$release" $'          name: marshal-macos-arm64-signed\n          path: signed\n          retention-days: 14\n' "$update_upload"
update_output_problem="release.yaml sign-macos: the output macos_update_sha256 is not \`\${{ steps.update.outputs.update_sha256 }}\`"
expect_fail "sign-macos with the archive's hash output taken from the disk image's step" "$update_output_problem" \
  "$release" 'macos_update_sha256: ${{ steps.update.outputs.update_sha256 }}' 'macos_update_sha256: ${{ steps.hash.outputs.dmg_sha256 }}'
expect_fail "sign-macos with the archive's hash output taken from another variable" "$update_output_problem" \
  "$release" 'macos_update_sha256: ${{ steps.update.outputs.update_sha256 }}' 'macos_update_sha256: ${{ steps.update.outputs.hash }}'
expect_fail "sign-macos without the archive's hash output" "$update_output_problem" \
  "$release" $'      macos_update_sha256: ${{ steps.update.outputs.update_sha256 }}\n' ""
update_step_problem="release.yaml sign-macos must have exactly one \"# sign-macos: update-archive\" step, with \`id: update\`"
expect_fail "sign-macos whose archive step has another id" "$update_step_problem" \
  "$release" $'        id: update\n' $'        id: archive\n'
expect_fail "sign-macos whose archive step has no id" "$update_step_problem" \
  "$release" $'        id: update\n' ""
expect_fail "sign-macos without its archive step's marker" "$update_step_problem" \
  "$release" $'          # sign-macos: update-archive\n' $'          # sign-macos: archive\n'
expect_fail "sign-macos whose archive step does not write the hash output" "the update-archive step must hold the line echo \"update_sha256=\${hash}\" >>\"\$GITHUB_OUTPUT\" exactly once" \
  "$release" 'echo "update_sha256=${hash}" >>"$GITHUB_OUTPUT"' 'echo "archive_sha256=${hash}" >>"$GITHUB_OUTPUT"'
expect_fail "sign-macos whose archive step writes the hash output twice" "the update-archive step must hold the line echo \"update_sha256=\${hash}\" >>\"\$GITHUB_OUTPUT\" exactly once" \
  "$release" 'echo "update_sha256=${hash}" >>"$GITHUB_OUTPUT"' $'echo "update_sha256=${hash}" >>"$GITHUB_OUTPUT"\n          echo "update_sha256=${hash}" >>"$GITHUB_OUTPUT"'
expect_fail "sign-macos whose archive step names another path for the archive" "the update-archive step must hold the line archive=\"update/marshal-\${VERSION}-macos-arm64.app.tar.gz\" exactly once" \
  "$release" 'archive="update/marshal-${VERSION}-macos-arm64.app.tar.gz"' 'archive="signed/marshal-${VERSION}-macos-arm64.app.tar.gz"'
verify_download=$'          name: marshal-macos-update\n          path: update\n      # the archive must be the one the app job hashed'
verify_download_problem="release.yaml verify-macos must download marshal-macos-update into update exactly once"
expect_fail "verify-macos that does not download the archive" "$verify_download_problem" \
  "$release" $'      - name: Download The Mac Update Archive\n        uses: actions/download-artifact@v8\n        with:\n'"$verify_download" $'      # the archive must be the one the app job hashed'
expect_fail "verify-macos that downloads the archive into another folder" "$verify_download_problem" \
  "$release" "$verify_download" $'          name: marshal-macos-update\n          path: unsigned\n      # the archive must be the one the app job hashed'
expect_fail "verify-macos that downloads another artifact for the archive" "$verify_download_problem" \
  "$release" "$verify_download" $'          name: marshal-macos-app\n          path: update\n      # the archive must be the one the app job hashed'
verify_call='"$SUBMISSION_ID" "update/marshal-${VERSION}-macos-arm64.app.tar.gz"'
verify_call_problem="release.yaml verify-macos must call test-signed-dmg.sh exactly once, with seven arguments and \"update/marshal-\${VERSION}-macos-arm64.app.tar.gz\", the archive it downloaded, as the seventh"
expect_fail "verify-macos that checks another file as the archive" "$verify_call_problem" \
  "$release" "$verify_call" '"$SUBMISSION_ID" "signed/marshal-${VERSION}-macos-arm64.dmg"'
expect_fail "verify-macos that passes no archive" "$verify_call_problem" \
  "$release" "$verify_call" '"$SUBMISSION_ID"'
expect_fail "verify-macos that passes an eighth argument" "$verify_call_problem" \
  "$release" "$verify_call" "${verify_call} extra"
expect_fail "verify-macos that does not run the test script" "$verify_call_problem" \
  "$release" 'bash .github/scripts/tests/test-signed-dmg.sh ' 'echo '
# each of the next four reaches one condition of the hand-over alone: the call's argument
# count with the archive still last, and the "exactly once" of a call, a download and an
# archive step.
expect_fail "verify-macos that drops an argument and keeps the archive last" "$verify_call_problem" \
  "$release" 'notary/notary-log.json "$TEAM_ID" "$SUBMISSION_ID"' 'notary/notary-log.json "$SUBMISSION_ID"'
verify_line='bash .github/scripts/tests/test-signed-dmg.sh "$VERSION" "unsigned/marshal-${VERSION}-macos-arm64-app.zip" "signed/marshal-${VERSION}-macos-arm64.dmg" notary/notary-log.json "$TEAM_ID" "$SUBMISSION_ID" "update/marshal-${VERSION}-macos-arm64.app.tar.gz"'
expect_fail "verify-macos that calls the test script twice" "$verify_call_problem" \
  "$release" "$verify_line" "${verify_line}"$'\n          '"${verify_line}"
expect_fail "verify-macos that downloads the archive twice" "$verify_download_problem" \
  "$release" "$verify_download" $'          name: marshal-macos-update\n          path: update\n      - name: Download The Mac Update Archive Again\n        uses: actions/download-artifact@v8\n        with:\n          name: marshal-macos-update\n          path: update\n      # the archive must be the one the app job hashed'
expect_fail "sign-macos with a second step marked update-archive" "$update_step_problem" \
  "$release" $'          # sign-macos: cleanup\n' $'          # sign-macos: update-archive\n'

echo "-- the disk image in assemble-signed --"
dmg_env=$'          MACOS_DMG_SHA256: ${{ needs.sign-macos.outputs.macos_dmg_sha256 }}\n'"$update_env"$'        run: |\n          set -euo pipefail\n          windows='
dmg_env_problem="release.yaml assemble-signed: MACOS_DMG_SHA256 is not \`\${{ needs.sign-macos.outputs.macos_dmg_sha256 }}\`, sign-macos's output"
expect_fail "assemble-signed with the disk image's hash from another output" "$dmg_env_problem" \
  "$release" "$dmg_env" $'          MACOS_DMG_SHA256: ${{ needs.sign-macos.outputs.submission_id }}\n'"$update_env"$'        run: |\n          set -euo pipefail\n          windows='
expect_fail "assemble-signed with the disk image's hash from another job" "$dmg_env_problem" \
  "$release" "$dmg_env" $'          MACOS_DMG_SHA256: ${{ needs.build.outputs.app_sha256 }}\n'"$update_env"$'        run: |\n          set -euo pipefail\n          windows='
expect_fail "assemble-signed with a fixed disk image hash" "$dmg_env_problem" \
  "$release" "$dmg_env" $'          MACOS_DMG_SHA256: 0000000000000000000000000000000000000000000000000000000000000000\n'"$update_env"$'        run: |\n          set -euo pipefail\n          windows='
expect_fail "assemble-signed without the disk image hash entry" "$dmg_env_problem" \
  "$release" "$dmg_env" $'        run: |\n          set -euo pipefail\n          windows='
dmg_download=$'          name: marshal-macos-arm64-signed\n          path: signed-macos\n'
expect_fail "assemble-signed that downloads another artifact for the disk image" "release.yaml assemble-signed must download marshal-macos-arm64-signed, the disk image sign-macos uploads, exactly once" \
  "$release" "$dmg_download" $'          name: marshal-macos-app\n          path: signed-macos\n'
expect_fail "assemble-signed that does not download the disk image" "release.yaml assemble-signed must download marshal-macos-arm64-signed, the disk image sign-macos uploads, exactly once" \
  "$release" $'      - name: Download The Signed Mac Disk Image\n        uses: actions/download-artifact@v8\n        with:\n'"$dmg_download" ""
expect_fail "assemble-signed that downloads the disk image into another path" "release.yaml assemble-signed: the download of marshal-macos-arm64-signed must be into signed-macos, not signed" \
  "$release" "$dmg_download" $'          name: marshal-macos-arm64-signed\n          path: signed\n'
dmg_copy='cp "signed-macos/marshal-${VERSION}-macos-arm64.dmg" dist'
copy_problem="the disk image must be copied into dist with exactly cp"
expect_fail "assemble-signed that copies the disk image from another path" "$copy_problem" \
  "$release" "$dmg_copy" 'cp "signed/marshal-${VERSION}-macos-arm64.dmg" dist'
expect_fail "assemble-signed that copies the disk image from the unsigned set" "$copy_problem" \
  "$release" "$dmg_copy" 'cp "unsigned/marshal-${VERSION}-macos-arm64.dmg" dist'
expect_fail "assemble-signed that copies another file for the disk image" "$copy_problem" \
  "$release" "$dmg_copy" 'cp "signed-macos/marshal-${VERSION}-macos-arm64-app.zip" dist'
expect_fail "assemble-signed that copies the disk image to another directory" "$copy_problem" \
  "$release" "$dmg_copy" 'cp "signed-macos/marshal-${VERSION}-macos-arm64.dmg" .'
expect_fail "assemble-signed that does not copy the disk image" "$copy_problem" \
  "$release" $'          '"$dmg_copy"$'\n' ""
expect_fail "assemble-signed that copies the disk image twice" "$copy_problem" \
  "$release" "$dmg_copy" "${dmg_copy}"$'\n          '"${dmg_copy}"
expect_fail "assemble-signed with a changed download path and a copy that follows it" "must be into signed-macos, not signed" \
  "$release" "$dmg_download" $'          name: marshal-macos-arm64-signed\n          path: signed\n' \
  "$release" "$dmg_copy" 'cp "signed/marshal-${VERSION}-macos-arm64.dmg" dist'

echo "-- release-build.yaml's assemble --"
expect_fail "release-build's assemble with a checkout that keeps credentials" "release-build.yaml assemble: a checkout does not set persist-credentials: false" \
  "$release_build" $'    steps:\n      - name: Checkout\n        uses: actions/checkout@v7\n        with:\n          persist-credentials: false\n      - name: Download The Windows Files' $'    steps:\n      - name: Checkout\n        uses: actions/checkout@v7\n      - name: Download The Windows Files'
expect_fail "a release-build.yaml without an assemble job" "release-build.yaml has no assemble job" \
  "$release_build" $'  assemble:\n    name: Assemble The Release Files\n' $'  assemble-other:\n    name: Assemble The Release Files\n'
expect_fail "a build whose assemble job does not call the script" "release-build.yaml assemble does not call assemble-release.sh" \
  "$release_build" 'bash .github/scripts/assemble-release.sh' 'bash .github/scripts/other.sh'
expect_fail "a build whose assemble job runs the script in signed mode" "release-build.yaml assemble does not run assemble-release.sh in unsigned mode" \
  "$release_build" 'assemble-release.sh unsigned' 'assemble-release.sh signed'
expect_fail "a build whose assemble job runs the script without a mode" "release-build.yaml assemble does not run assemble-release.sh in unsigned mode" \
  "$release_build" 'assemble-release.sh unsigned "$VERSION"' 'assemble-release.sh "$VERSION"'
assemble_call='bash .github/scripts/assemble-release.sh unsigned "$VERSION" dist "$WINDOWS_SHA256" "$WINDOWS_MSI_SHA256"'
for writing in 'sha256sum dist/* > dist/SHA256SUMS' 'sha256sum dist/* >> dist/SHA256SUMS' 'sha256sum dist/* | tee dist/SHA256SUMS' 'cp sums.txt dist/SHA256SUMS' 'mv sums.txt "dist/SHA256SUMS"'; do
  expect_fail "release-build's assemble writing SHA256SUMS with ${writing}" "assemble-release.sh is the only writer" \
    "$release_build" "        run: ${assemble_call}" "        run: |"$'\n'"          ${assemble_call}"$'\n'"          ${writing}"
done
for reading in 'cat dist/SHA256SUMS' 'sha256sum -c dist/SHA256SUMS' 'cp dist/SHA256SUMS sums.txt' 'mv dist/SHA256SUMS dist/SHA256SUMS.old'; do
  expect_pass_with "release-build's assemble reading SHA256SUMS with ${reading}" \
    "$release_build" "        run: ${assemble_call}" "        run: |"$'\n'"          ${assemble_call}"$'\n'"          ${reading}"
done

echo "-- the chain and the guard --"
expect_fail "assemble-signed without the guard" "release.yaml assemble-signed must carry" \
  "$release" "$assemble_needs"$'\n' $'    needs: [plan, build, update-tool, sign-update, sign-macos, verify-macos]\n'
expect_fail "assemble-signed with a weaker guard" "release.yaml assemble-signed must carry" \
  "$release" "$assemble_needs" $'    needs: [plan, build, update-tool, sign-update, sign-macos, verify-macos]\n    if: github.ref == \'refs/heads/main\''
expect_fail "assemble-signed with a guard on another branch" "release.yaml assemble-signed must carry" \
  "$release" "$assemble_needs" $'    needs: [plan, build, update-tool, sign-update, sign-macos, verify-macos]\n    if: github.ref == \'refs/heads/dev\' && needs.plan.outputs.version != \'\''
expect_fail "build without the guard" "release.yaml build must carry" \
  "$release" $'    needs: plan\n'"$guard"$'\n    uses:' $'    needs: plan\n    uses:'
expect_fail "update-tool without the guard" "release.yaml update-tool must carry" \
  "$release" "$tool_needs"$'\n' "${tool_header}"$'    needs: plan\n'
expect_fail "sign-update without the guard" "release.yaml sign-update must carry" \
  "$release" "$sign_needs"$'\n' $'    needs: [plan, build, update-tool, sign-macos]\n'
expect_fail "attest without the guard" "release.yaml attest must carry" \
  "$release" $'    needs: [plan, assemble-signed]\n'"$guard"$'\n' $'    needs: [plan, assemble-signed]\n'
expect_fail "attest with a weaker guard" "release.yaml attest must carry" \
  "$release" $'    needs: [plan, assemble-signed]\n'"$guard" $'    needs: [plan, assemble-signed]\n    if: github.ref == \'refs/heads/main\''
expect_fail "release without the version in its guard" "release.yaml release must carry" \
  "$release" $'    needs: [plan, attest]\n'"$guard" $'    needs: [plan, attest]\n    if: github.ref == \'refs/heads/main\' && needs.plan.outputs.version != \'x\''
expect_fail "update-tool without plan in needs" "release.yaml update-tool must need plan directly" \
  "$release" "$tool_needs" "${tool_header}"$'    needs: []\n'"$guard"
expect_fail "sign-update without plan in needs" "release.yaml sign-update must need plan directly" \
  "$release" "$sign_needs" $'    needs: [build, update-tool, sign-macos]\n'"$guard"
expect_fail "sign-update not after build" "release.yaml sign-update must need build directly" \
  "$release" "$sign_needs" $'    needs: [plan, update-tool, sign-macos]\n'"$guard"
expect_fail "sign-update not after update-tool" "release.yaml sign-update must need update-tool directly" \
  "$release" "$sign_needs" $'    needs: [plan, build, sign-macos]\n'"$guard"
expect_fail "sign-update not after sign-macos" "release.yaml sign-update must need sign-macos directly" \
  "$release" "$sign_needs" $'    needs: [plan, build, update-tool]\n'"$guard"
expect_fail "assemble-signed without plan in needs" "release.yaml assemble-signed must need plan directly" \
  "$release" "$assemble_needs" $'    needs: [build, update-tool, sign-update, sign-macos, verify-macos]\n'"$guard"
expect_fail "assemble-signed not after build" "release.yaml assemble-signed must need build directly" \
  "$release" "$assemble_needs" $'    needs: [plan, update-tool, sign-update, sign-macos, verify-macos]\n'"$guard"
expect_fail "assemble-signed not after update-tool" "release.yaml assemble-signed must need update-tool directly" \
  "$release" "$assemble_needs" $'    needs: [plan, build, sign-update, sign-macos, verify-macos]\n'"$guard"
expect_fail "assemble-signed not after sign-update" "release.yaml assemble-signed must need sign-update directly" \
  "$release" "$assemble_needs" $'    needs: [plan, build, update-tool, sign-macos, verify-macos]\n'"$guard"
expect_fail "assemble-signed not after sign-macos" "release.yaml assemble-signed must need sign-macos directly" \
  "$release" "$assemble_needs" $'    needs: [plan, build, update-tool, sign-update, verify-macos]\n'"$guard"
expect_fail "assemble-signed not after verify-macos" "release.yaml assemble-signed must need verify-macos directly" \
  "$release" "$assemble_needs" $'    needs: [plan, build, update-tool, sign-update, sign-macos]\n'"$guard"
expect_fail "sign-macos without the guard" "release.yaml sign-macos must carry" \
  "$release" "$mac_needs"$'\n' $'    needs: [plan, build]\n'
expect_fail "sign-macos with a weaker guard" "release.yaml sign-macos must carry" \
  "$release" "$mac_needs" $'    needs: [plan, build]\n    if: github.ref == \'refs/heads/main\''
expect_fail "sign-macos without plan in needs" "release.yaml sign-macos must need plan directly" \
  "$release" "$mac_needs" $'    needs: [build]\n'"$guard"
expect_fail "sign-macos not after build" "release.yaml sign-macos must need build directly" \
  "$release" "$mac_needs" $'    needs: [plan]\n'"$guard"
expect_fail "verify-macos without the guard" "release.yaml verify-macos must carry" \
  "$release" "$verify_needs"$'\n' $'    needs: [plan, build, sign-macos]\n'
expect_fail "verify-macos without plan in needs" "release.yaml verify-macos must need plan directly" \
  "$release" "$verify_needs" $'    needs: [build, sign-macos]\n'"$guard"
expect_fail "verify-macos not after build" "release.yaml verify-macos must need build directly" \
  "$release" "$verify_needs" $'    needs: [plan, sign-macos]\n'"$guard"
expect_fail "verify-macos not after sign-macos" "release.yaml verify-macos must need sign-macos directly" \
  "$release" "$verify_needs" $'    needs: [plan, build]\n'"$guard"
expect_fail "a release.yaml without sign-macos" "release.yaml has no sign-macos job" \
  "$release" "$mac_header" $'  sign-other:\n    name: Sign And Notarize The Mac App\n'
expect_fail "a release.yaml without sign-macos, its signing rules unchecked" "sign-macos is missing from release.yaml, so its signing rules cannot be checked" \
  "$release" "$mac_header" $'  sign-other:\n    name: Sign And Notarize The Mac App\n'
expect_fail "a release.yaml without verify-macos" "release.yaml has no verify-macos job" \
  "$release" "$verify_header" $'  verify-other:\n    name: Verify The Signed Mac Disk Image\n'
expect_fail "attest not after assemble-signed" "release.yaml attest must need assemble-signed directly" \
  "$release" $'    needs: [plan, assemble-signed]' $'    needs: [plan, build]'
expect_fail "release not after attest" "release.yaml release must need attest directly" \
  "$release" $'    needs: [plan, attest]' $'    needs: [plan, build]'
expect_fail "a release.yaml without assemble-signed" "release.yaml has no assemble-signed job" \
  "$release" "$assemble_header" $'  assemble-other:\n    name: Assemble The Signed Release Files\n'
expect_fail "a release.yaml without update-tool" "release.yaml has no update-tool job" \
  "$release" "$tool_header" $'  update-other:\n    name: Build The Update Tools\n'
expect_fail "a release.yaml without sign-update" "sign-update is missing from release.yaml, so its signing rules cannot be checked" \
  "$release" "$sign_header" $'  sign-other:\n    name: Sign The Update\n'
expect_fail "a release step that reads the build's artifact" "release.yaml release must not read the build's artifact" \
  "$release" $'      - name: Release\n        working-directory: release\n        env:\n' $'      - name: Release\n        working-directory: release\n        env:\n          BUILT: ${{ needs.build.outputs.artifact }}\n'
expect_fail "attest reading the unsigned set" "release.yaml attest must download exactly marshal-release-signed" \
  "$release" "$attest_download" $'      - name: Download The Release Files\n        uses: actions/download-artifact@v8\n        with:\n          name: marshal-release\n          path: release-files\n      # the same check'
expect_fail "release reading the unsigned set" "release.yaml release must download exactly marshal-release-signed" \
  "$release" "$release_download" $'      - name: Download The Release Files\n        uses: actions/download-artifact@v8\n        with:\n          name: ${{ needs.build.outputs.artifact }}\n          path: release-files\n      - name: Release'
expect_fail "attest with a further permission" "release.yaml attest must hold exactly" \
  "$release" $'      id-token: write\n      attestations: write\n' $'      id-token: write\n      attestations: write\n      contents: write\n'

echo "-- the variables no release job may set --"
expect_fail "a step of release.yaml that sets PATH in its env" "release.yaml: .jobs.assemble-signed.steps[6].env.PATH sets PATH; nothing may change" \
  "$release" "$assemble_check" $'      - name: Check The Hashes, Write The Feed And Check It, And Write SHA256SUMS\n        env:\n          PATH: /tmp/fake\n          VERSION: ${{ needs.plan.outputs.version }}'
expect_fail "a workflow that sets BASH_ENV in its env" "release.yaml: .env.BASH_ENV sets BASH_ENV; nothing may change" \
  "$release" $'permissions:\n  contents: read\n' $'permissions:\n  contents: read\n\nenv:\n  BASH_ENV: /tmp/fake.sh\n'
expect_fail "a workflow that sets ENV in its env" "release.yaml: .env.ENV sets ENV; nothing may change" \
  "$release" $'permissions:\n  contents: read\n' $'permissions:\n  contents: read\n\nenv:\n  ENV: /tmp/fake.sh\n'
expect_fail "a job that sets SYSTEM_BIN in its env" "release.yaml: .jobs.attest.env.SYSTEM_BIN sets SYSTEM_BIN; nothing may change" \
  "$release" "$attest_header" "$attest_header"$'    env:\n      SYSTEM_BIN: /tmp/bin\n'
expect_fail "a job that sets SYSTEM_SBIN in its env" "release.yaml: .jobs.attest.env.SYSTEM_SBIN sets SYSTEM_SBIN; nothing may change" \
  "$release" "$attest_header" "$attest_header"$'    env:\n      SYSTEM_SBIN: /tmp/sbin\n'
expect_fail "the sign step that sets SYSTEM_BIN in its env" "release.yaml: .jobs.sign-update.steps[5].env.SYSTEM_BIN sets SYSTEM_BIN; nothing may change" \
  "$release" "$sign_key" "$sign_key"$'          SYSTEM_BIN: /tmp/bin\n'

echo "-- no way past a failed job --"
expect_fail "continue-on-error on assemble-signed" "release.yaml assemble-signed sets continue-on-error" \
  "$release" "$assemble_header" "$assemble_header"$'    continue-on-error: true\n'
expect_fail "continue-on-error on sign-update" "release.yaml sign-update sets continue-on-error" \
  "$release" "$sign_header" "$sign_header"$'    continue-on-error: true\n'
expect_fail "continue-on-error on sign-macos" "release.yaml sign-macos sets continue-on-error" \
  "$release" "$mac_header" "$mac_header"$'    continue-on-error: true\n'
expect_fail "continue-on-error on verify-macos" "release.yaml verify-macos sets continue-on-error" \
  "$release" "$verify_header" "$verify_header"$'    continue-on-error: true\n'
expect_fail "continue-on-error on release" "release.yaml release sets continue-on-error" \
  "$release" $'  release:\n    name: Release\n' $'  release:\n    name: Release\n    continue-on-error: true\n'
expect_fail "continue-on-error on a step" "sets continue-on-error" \
  "$release" $'      - name: Attest The Build Provenance\n' $'      - name: Attest The Build Provenance\n        continue-on-error: true\n'
expect_fail "always() in assemble-signed's condition" "has a job-level condition that can run it after a failure" \
  "$release" "$assemble_needs" $'    needs: [plan, build, update-tool, sign-update, sign-macos, verify-macos]\n    if: always() && needs.plan.outputs.version != \'\''
expect_fail "!cancelled() in attest's condition" "has a job-level condition that can run it after a failure" \
  "$release" $'    needs: [plan, assemble-signed]\n'"$guard" $'    needs: [plan, assemble-signed]\n    if: ${{ !cancelled() }}'
expect_fail "failure() in release's condition" "has a job-level condition that can run it after a failure" \
  "$release" $'    needs: [plan, attest]\n'"$guard" $'    needs: [plan, attest]\n    if: failure()'
expect_fail "always() on a step of attest" "can run after a failure" \
  "$release" $'      - name: Attest The Build Provenance\n' $'      - name: Attest The Build Provenance\n        if: always()\n'
expect_fail "Always() in assemble-signed's condition" "has a job-level condition that can run it after a failure" \
  "$release" "$assemble_needs" $'    needs: [plan, build, update-tool, sign-update, sign-macos, verify-macos]\n    if: Always() && needs.plan.outputs.version != \'\''
expect_fail "ALWAYS() on a step of release" "can run after a failure" \
  "$release" $'      - name: Release\n' $'      - name: Release\n        if: ${{ ALWAYS() }}\n'
# always() is allowed on sign-macos's clean-up and its notary log upload, and only there.
expect_fail "always() on another step of sign-macos" "release.yaml sign-macos: step \"Hash The Signed Disk Image\" can run after a failure" \
  "$release" $'      - name: Hash The Signed Disk Image\n' $'      - name: Hash The Signed Disk Image\n        if: always()\n'
expect_fail "always() on another step of sign-macos, named in its own message" "the condition \`always()\` of step \"Hash The Signed Disk Image\" is allowed only on the clean-up and notary-log upload steps" \
  "$release" $'      - name: Hash The Signed Disk Image\n' $'      - name: Hash The Signed Disk Image\n        if: always()\n'
expect_fail "always() on a step of verify-macos" "release.yaml verify-macos: step \"Check The Files Against Their Jobs' Hashes\" can run after a failure" \
  "$release" $'      - name: Check The Files Against Their Jobs\' Hashes\n' $'      - name: Check The Files Against Their Jobs\' Hashes\n        if: always()\n'
expect_fail "always() in sign-macos's condition" "has a job-level condition that can run it after a failure" \
  "$release" "$mac_needs" $'    needs: [plan, build]\n    if: always() && needs.plan.outputs.version != \'\''
expect_fail "sign-macos's clean-up without always()" "release.yaml sign-macos must have exactly one clean-up step, with \`if: always()\`" \
  "$release" "$mac_cleanup_step" $'      - name: Delete The Keychain And The Key Files\n        run: |\n          # sign-macos: cleanup\n'
expect_fail "sign-macos's clean-up that runs only after a failure" "release.yaml sign-macos must have exactly one clean-up step, with \`if: always()\`" \
  "$release" "$mac_cleanup_step" $'      - name: Delete The Keychain And The Key Files\n        if: failure()\n        run: |\n          # sign-macos: cleanup\n'
expect_fail "sign-macos's clean-up with another condition" "release.yaml sign-macos must have exactly one clean-up step, with \`if: always()\`" \
  "$release" "$mac_cleanup_step" $'      - name: Delete The Keychain And The Key Files\n        if: always() && false\n        run: |\n          # sign-macos: cleanup\n'
expect_fail "sign-macos's notary log upload without always()" "release.yaml sign-macos must upload notary-log-macos once, with \`if: always()\`" \
  "$release" "$mac_log_upload" $'      - name: Upload The Notary Log\n'
expect_fail "sign-macos's notary log uploaded twice" "release.yaml sign-macos must upload notary-log-macos once, with \`if: always()\`" \
  "$release" "$mac_log_upload" "${mac_log_upload}"$'        uses: actions/upload-artifact@v7\n        with:\n          name: notary-log-macos\n          path: x\n      - name: Upload The Notary Log Again\n        if: always()\n'
# a condition that skips a step also skips a check.
expect_fail "a condition on a step of assemble-signed" "release.yaml assemble-signed: step \"Check The Hashes, Write The Feed And Check It, And Write SHA256SUMS\" has a condition" \
  "$release" "$assemble_check" $'      - name: Check The Hashes, Write The Feed And Check It, And Write SHA256SUMS\n        if: false\n        env:\n          VERSION: ${{ needs.plan.outputs.version }}'
expect_fail "a condition on a step of verify-macos" "release.yaml verify-macos: step \"Test The Signed Disk Image\" has a condition" \
  "$release" $'      - name: Test The Signed Disk Image\n' $'      - name: Test The Signed Disk Image\n        if: false\n'
expect_fail "a condition on a step of sign-macos that is neither its clean-up nor its log upload" "release.yaml sign-macos: the condition \`false\` of step \"Sign The App\" is allowed only on the clean-up and notary-log upload steps" \
  "$release" $'      - name: Sign The App\n' $'      - name: Sign The App\n        if: false\n'
expect_fail "a condition on the sign step" "release.yaml sign-update: step \"Sign The Update Files\" has a condition" \
  "$release" $'      - name: Sign The Update Files\n' $'      - name: Sign The Update Files\n        if: false\n'
expect_fail "a condition on a step of update-tool" "release.yaml update-tool: step \"Build The Update Tools\" has a condition" \
  "$release" $'      - name: Build The Update Tools\n' $'      - name: Build The Update Tools\n        if: false\n'

echo "-- sign-update's job --"
expect_fail "sign-update with contents: write" "release.yaml sign-update must hold exactly" \
  "$release" "$sign_runner" $'    runs-on: ubuntu-latest\n    timeout-minutes: 15\n    environment: release\n    permissions:\n      contents: write\n'
expect_fail "sign-update with a further permission" "release.yaml sign-update must hold exactly" \
  "$release" "$sign_runner" $'    runs-on: ubuntu-latest\n    timeout-minutes: 15\n    environment: release\n    permissions:\n      contents: read\n      id-token: write\n'
expect_fail "sign-update on a self-hosted runner" "release.yaml sign-update must run on ubuntu-latest" \
  "$release" "$sign_runner" $'    runs-on: [self-hosted, linux]\n    timeout-minutes: 15\n    environment: release\n    permissions:\n      contents: read\n'
expect_fail "sign-update with a timeout beyond 15 minutes" "release.yaml sign-update must set timeout-minutes to at most 15" \
  "$release" "$sign_runner" $'    runs-on: ubuntu-latest\n    timeout-minutes: 30\n    environment: release\n    permissions:\n      contents: read\n'
expect_fail "sign-update with no timeout" "release.yaml sign-update must set timeout-minutes to at most 15" \
  "$release" "$sign_runner" $'    runs-on: ubuntu-latest\n    environment: release\n    permissions:\n      contents: read\n'
expect_fail "a shell set for the whole workflow" "release.yaml sign-update: the workflow sets defaults.run.shell" \
  "$release" $'permissions:\n  contents: read\n' $'permissions:\n  contents: read\n\ndefaults:\n  run:\n    shell: bash\n'
expect_fail "a shell set for sign-update's job" "release.yaml sign-update: sign-update sets defaults.run.shell" \
  "$release" "$sign_runner" "${sign_runner}"$'    defaults:\n      run:\n        shell: bash\n'
expect_fail "a shell set for a step of sign-update" "release.yaml sign-update: step \"Sign The Update Files\" sets shell" \
  "$release" $'      - name: Sign The Update Files\n' $'      - name: Sign The Update Files\n        shell: bash\n'
expect_fail "a checkout in sign-update" "release.yaml sign-update: step \"Checkout\" checks out the repository" \
  "$release" "$sign_runner"$'    steps:\n' "$sign_runner"$'    steps:\n      - name: Checkout\n        uses: actions/checkout@v7\n        with:\n          persist-credentials: false\n'
expect_fail "another action in sign-update" "uses actions/setup-node@v7; only actions/download-artifact and actions/upload-artifact are allowed" \
  "$release" "$sign_runner"$'    steps:\n' "$sign_runner"$'    steps:\n      - name: Node\n        uses: actions/setup-node@v7\n'
expect_fail "an artifact action of sign-update that is not on a major tag" "uses actions/upload-artifact@main, not a major tag" \
  "$release" $'        uses: actions/upload-artifact@v7\n        with:\n          name: update-signature' $'        uses: actions/upload-artifact@main\n        with:\n          name: update-signature'
expect_fail "an artifact download from another repository" "gives actions/download-artifact the input repository" \
  "$release" $'          name: update-tools\n          path: ${{ runner.temp }}/update-tools\n      - name: Download The Mac Update Archive' $'          name: update-tools\n          repository: someone/else\n          path: ${{ runner.temp }}/update-tools\n      - name: Download The Mac Update Archive'
expect_fail "an artifact download of another run" "gives actions/download-artifact the input run-id" \
  "$release" $'          name: update-tools\n          path: ${{ runner.temp }}/update-tools\n      - name: Download The Mac Update Archive' $'          name: update-tools\n          run-id: 1\n          path: ${{ runner.temp }}/update-tools\n      - name: Download The Mac Update Archive'
expect_fail "an artifact download with a token" "gives actions/download-artifact the input github-token" \
  "$release" $'          name: update-tools\n          path: ${{ runner.temp }}/update-tools\n      - name: Download The Mac Update Archive' $'          name: update-tools\n          github-token: ${{ github.token }}\n          path: ${{ runner.temp }}/update-tools\n      - name: Download The Mac Update Archive'
expect_fail "an artifact upload with another input" "gives actions/upload-artifact the input overwrite" \
  "$release" $'          name: update-signature\n          path: signature\n' $'          name: update-signature\n          overwrite: true\n          path: signature\n'

echo "-- what sign-update's scripts may run --"
expect_pass_with "another file in the checked update list" \
  "$release" '"marshal-${VERSION}-windows-x64.msi" > checked-files' \
  $'"marshal-${VERSION}-windows-x64.msi" \\\n            "stand-in-update.archive" > checked-files'
expect_fail "a package manager in sign-update" "runs the package manager npm" \
  "$release" "$check_marker" "$check_marker"$'          npm ci\n'
expect_fail "a download in sign-update" "runs curl; the job downloads nothing but its artifacts" \
  "$release" "$check_marker" "$check_marker"$'          curl -o x https://example.com/x\n'
expect_fail "an interpreter in sign-update" "runs bash, which could run a file from the repository" \
  "$release" "$check_marker" "$check_marker"$'          bash other.sh\n'
expect_fail "a tool called by name in sign-update" "calls sha256sum by name, not by its system path" \
  "$release" "$check_marker" "$check_marker"$'          sha256sum x\n'
expect_fail "a system tool sign-update does not use" "calls \$SYSTEM_BIN/python3, which is not one of" \
  "$release" "$check_marker" "$check_marker"$'          "$SYSTEM_BIN/python3" x\n'
expect_fail "sudo outside the userns step" "calls \$SYSTEM_BIN/sudo, which is not one of awk, sha256sum, unshare" \
  "$release" "$check_marker" "$check_marker"$'          "$SYSTEM_BIN/sudo" true\n'
expect_fail "sudo called by name in sign-update" "calls sudo by name, not by its system path" \
  "$release" "$check_marker" "$check_marker"$'          sudo true\n'
expect_fail "the limit file's value read outside the userns step" "step \"Check The Update Files And The Signer\" runs a quoted or expanded word as a command" \
  "$release" "$check_marker" "$check_marker"$'          [[ "$(<"$knob")" != 0 ]]\n'
expect_fail "SBIN used by sign-update" "uses SYSTEM_SBIN; sign-update calls only" \
  "$release" "$check_marker" "$check_marker"$'          "$SYSTEM_SBIN/sysctl" x\n'
expect_fail "SYSTEM_BIN used without its line" "uses SYSTEM_BIN without the line" \
  "$release" "$check_marker"$'          set -euo pipefail\n          : "${SYSTEM_BIN:=/usr/bin}"\n' "$check_marker"$'          set -euo pipefail\n'
expect_fail "another default for SYSTEM_BIN" "gives SYSTEM_BIN a default other than /usr/bin" \
  "$release" "$check_marker"$'          set -euo pipefail\n          : "${SYSTEM_BIN:=/usr/bin}"' "$check_marker"$'          set -euo pipefail\n          : "${SYSTEM_BIN:=/tmp/bin}"'
expect_fail "SYSTEM_BIN assigned in sign-update" "the script of step \"Check The Update Files And The Signer\" assigns SYSTEM_BIN" \
  "$release" "$check_marker" "$check_marker"$'          SYSTEM_BIN=/tmp/bin\n'
expect_fail "a script the analysis cannot read" "the script of step \"Check The Update Files And The Signer\" cannot be analysed: an unterminated double quote" \
  "$release" "$check_marker" "$check_marker"$'          echo "unterminated\n'
expect_fail "a command substitution run as a command in sign-update" "runs a command substitution as a command" "$release" "$check_marker" "$check_marker"$'          $(echo true)\n'
expect_fail "a quoted command substitution run as a command" "runs a quoted command substitution as a command" "$release" "$check_marker" "$check_marker"$'          "$(echo true)" x\n'
expect_fail "find -exec in sign-update" "runs find with -exec" "$release" "$check_marker" "$check_marker"$'          find . -exec true {} +\n'
expect_fail "a trap whose quoted body runs a download" "runs curl; the job downloads nothing but its artifacts" "$release" "$check_marker" "$check_marker"$'          trap \x27curl -o x https://example.com/x\x27 EXIT\n'
expect_fail "a command substitution inside a [[ ]] test" "runs curl; the job downloads nothing but its artifacts" "$release" "$check_marker" "$check_marker"$'          [[ $(curl -s x) == y ]]\n'
expect_pass_with "an apostrophe in a comment of sign-update" \
  "$release" "$check_marker" "$check_marker"$'          # it\x27s read as a comment, not as a quote\n'
# find options, quoted or escaped so that the shell still reads -exec.
expect_fail "find with a backslash before -exec" "runs find with -exec" "$release" "$check_marker" "$check_marker"$'          find . \\-exec true {} +\n'
expect_fail "find with -exec in \$'...'" "runs find with -exec" "$release" "$check_marker" "$check_marker"$'          find . $\x27-exec\x27 true {} +\n'
expect_fail "find with -exec in \$\"...\"" "runs find with -exec" "$release" "$check_marker" "$check_marker"$'          find . $"-exec" true {} +\n'
expect_fail "a trap to a command that is no function" "sets a trap to evil" "$release" "$check_marker" "$check_marker"$'          trap evil EXIT\n'
expect_fail "a backtick substitution in sign-update" "cannot be analysed: a backtick command substitution" "$release" "$check_marker" "$check_marker"$'          echo `true`\n'
expect_fail "a backtick substitution inside double quotes" "cannot be analysed: a backtick command substitution" "$release" "$check_marker" "$check_marker"$'          echo "`true`"\n'
expect_fail "an unterminated arithmetic expansion" "cannot be analysed: an unterminated arithmetic expansion" "$release" "$check_marker" "$check_marker"$'          echo $(( 1 + 2\n'
expect_fail "an arithmetic expansion that holds a command" "cannot be analysed: an arithmetic expansion that contains a command" "$release" "$check_marker" "$check_marker"$'          echo $(( $(true) + 1 ))\n'
# at the script's last line, so no quote of the script closes it.
check_last=$'          echo "${archive} has the hash sign-macos output."\n'
expect_fail "an unterminated single quote" "cannot be analysed: an unterminated single quote" "$release" "$check_last" "$check_last"$'          echo \x27unterminated\n'
expect_fail "an unknown tool in sign-update" "runs frobnicate, which is neither a shell built-in, a base utility nor a tool at its system path" \
  "$release" "$check_marker" "$check_marker"$'          frobnicate x\n'
expect_fail "a script without its marker" "does not start with a \"# sign-update: <name>\" marker line" \
  "$release" "$check_marker" $'          # check\n'
expect_fail "a \${{ }} inside a sign-update script" "expands \${{ }} inside run" \
  "$release" "$check_marker" "$check_marker"$'          echo "${{ github.ref }}"\n'
expect_fail "a reference to the repository's files in sign-update" "refers to the repository's files" \
  "$release" "$check_marker" "$check_marker"$'          cat .github/scripts/x\n'
expect_fail "a reference to the workspace in sign-update" "refers to the repository's files" \
  "$release" "$check_marker" "$check_marker"$'          echo "$GITHUB_WORKSPACE"\n'
expect_fail "a write to GITHUB_PATH in sign-update" "refers to GITHUB_PATH" \
  "$release" "$check_marker" "$check_marker"$'          echo /tmp >> "$GITHUB_PATH"\n'
expect_fail "a write to GITHUB_ENV in sign-update" "refers to GITHUB_ENV" \
  "$release" "$check_marker" "$check_marker"$'          echo x=y >> "$GITHUB_ENV"\n'
expect_fail "a write to GITHUB_OUTPUT in sign-update" "refers to GITHUB_OUTPUT" \
  "$release" "$check_marker" "$check_marker"$'          echo x=y >> "$GITHUB_OUTPUT"\n'
expect_fail "an assignment to PATH in sign-update" "assigns PATH" \
  "$release" "$check_marker" "$check_marker"$'          PATH=/tmp/bin\n'
expect_fail "an assignment to BASH_ENV in sign-update" "assigns BASH_ENV" \
  "$release" "$check_marker" "$check_marker"$'          BASH_ENV=/tmp/x.sh\n'
expect_fail "a read into PATH in sign-update" "names PATH to read, which could assign it" \
  "$release" "$check_marker" "$check_marker"$'          read -r PATH\n'
expect_fail "a printf into PATH in sign-update" "names PATH to printf -v, which assigns it" \
  "$release" "$check_marker" "$check_marker"$'          printf -v PATH %s /tmp/bin\n'
expect_fail "an append to PATH in sign-update" "assigns PATH" \
  "$release" "$check_marker" "$check_marker"$'          PATH+=:/tmp\n'
expect_fail "a command at ./ in sign-update" "runs ./x, which could run a file from the repository" \
  "$release" "$check_marker" "$check_marker"$'          ./x\n'
expect_fail "a command at ../ in sign-update" "runs ../x, which could run a file from the repository" \
  "$release" "$check_marker" "$check_marker"$'          ../x\n'
expect_fail "a command in .github in sign-update" "runs .github/scripts/x, which could run a file from the repository" \
  "$release" "$check_marker" "$check_marker"$'          .github/scripts/x\n'
expect_fail "wget in sign-update" "runs wget; the job downloads nothing but its artifacts" \
  "$release" "$check_marker" "$check_marker"$'          wget https://example.com/x\n'
# each command that names a variable to assign it, and `for` and `select`.
for naming in 'mapfile PATH' 'readarray PATH' 'getopts a PATH' 'declare PATH' 'typeset PATH' 'local PATH' 'export PATH' 'readonly PATH' 'for PATH in x; do :; done' 'select PATH in x; do :; done'; do
  expect_fail "${naming%% *} naming PATH in sign-update" "names PATH to ${naming%% *}, which could assign it" \
    "$release" "$check_marker" "$check_marker"$'          '"${naming}"$'\n'
done
expect_fail "the signer run outside unshare" "the sign step does not run the signer as" \
  "$release" '"$SYSTEM_BIN/unshare" --map-root-user --net "${RUNNER_TEMP}/update-tools/cargo-tauri" signer sign' '"${RUNNER_TEMP}/update-tools/cargo-tauri" signer sign'
expect_fail "the signer run with a network" "the sign step does not run the signer as" \
  "$release" '--map-root-user --net' '--map-root-user'
expect_fail "the signer run in the check step" "runs the signer outside the sign step" \
  "$release" "$check_marker" "$check_marker"$'          "$SYSTEM_BIN/unshare" --map-root-user --net "${RUNNER_TEMP}/update-tools/cargo-tauri" signer sign x\n'
expect_fail "unshare used for another command in the check step" "step \"Check The Update Files And The Signer\" calls \$SYSTEM_BIN/unshare; only the sign step may, to run the signer" \
  "$release" "$check_marker" "$check_marker"$'          "$SYSTEM_BIN/unshare" --map-root-user /bin/sh -c true\n'
expect_fail "a second unshare call in the sign step, in braces" "the sign step must call \$SYSTEM_BIN/unshare exactly once, to run the signer, not 2 times" \
  "$release" "$sign_marker" "$sign_marker"$'          "${SYSTEM_BIN}/unshare" --map-root-user /bin/sh -c true\n'
expect_fail "a second unshare call in the sign step" "the sign step must call \$SYSTEM_BIN/unshare exactly once, to run the signer, not 2 times" \
  "$release" "$sign_marker" "$sign_marker"$'          "$SYSTEM_BIN/unshare" --map-root-user /bin/sh -c true\n'
expect_fail "no unshare call in the sign step" "the sign step must call \$SYSTEM_BIN/unshare exactly once, to run the signer, not 0 times" \
  "$release" '"$SYSTEM_BIN/unshare" --map-root-user --net "${RUNNER_TEMP}/update-tools/cargo-tauri" signer sign' '"${RUNNER_TEMP}/update-tools/cargo-tauri" signer sign'
expect_fail "the signer line followed by another command" "the sign step's call of \$SYSTEM_BIN/unshare is not the line" \
  "$release" '"signing/${file}" </dev/null' '"signing/${file}" </dev/null; true'
expect_fail "the sign step's one unshare call running a shell" "the sign step's call of \$SYSTEM_BIN/unshare is not the line" \
  "$release" '--net "${RUNNER_TEMP}/update-tools/cargo-tauri" signer sign --app-version "$VERSION"' '--net /bin/sh -c "${RUNNER_TEMP}/update-tools/cargo-tauri signer sign --app-version $VERSION"'
expect_fail "a sign step without its marker" "must have exactly one \"# sign-update: sign\" step" \
  "$release" "$sign_marker" $'          # sign-update: signing\n'
expect_fail "two sign steps" "must have exactly one \"# sign-update: sign\" step" \
  "$release" "$check_marker" "$sign_marker"

echo "-- the user namespace step --"
expect_fail "a sign-update without the userns step" "release.yaml sign-update has no \"# sign-update: userns\" step" \
  "$release" "$userns_step" ""
expect_fail "a sign-update with the userns step twice" "release.yaml sign-update has more than one \"# sign-update: userns\" step" \
  "$release" "$userns_step" "${userns_step}${userns_step}"
expect_fail "a step between the userns step and the sign step" "the userns step must come immediately before the sign step" \
  "$release" "$userns_step" "${userns_step}${extra_download}"
expect_fail "the userns step after the sign step" "the userns step must come immediately before the sign step" \
  "$release" "$userns_step" "" \
  "$release" $'      - name: Upload The Signature\n' "${userns_step}"$'      - name: Upload The Signature\n'
expect_fail "the userns step that calls sudo unguarded" "the userns step must call sudo only inside" \
  "$release" "$userns_guarded_sudo" $'          "$SYSTEM_BIN/sudo" sysctl -w kernel.apparmor_restrict_unprivileged_userns=0\n'
expect_fail "the userns step guarded by another condition" "the userns step must call sudo only inside" \
  "$release" '"$(<"$knob")" != 0 ]]; then' '"$(<"$knob")" != 1 ]]; then'
expect_fail "the userns step that runs another command through sudo" "the userns step must run exactly" \
  "$release" 'sysctl -w kernel.apparmor_restrict_unprivileged_userns=0' 'sysctl -w kernel.apparmor_restrict_unprivileged_userns=1'
expect_fail "the userns step that runs a second command through sudo" "the userns step must run exactly" \
  "$release" "$userns_guarded_sudo" $'          if [[ -f "$knob" && "$(<"$knob")" != 0 ]]; then\n            "$SYSTEM_BIN/sudo" sysctl -w kernel.apparmor_restrict_unprivileged_userns=0\n            "$SYSTEM_BIN/sudo" sysctl -w kernel.x=0\n          fi\n'
expect_fail "the userns step with another text" "the userns step is not the text the release record pins" \
  "$release" "$userns_marker" "$userns_marker"$'          echo lifting\n'

echo "-- sign-macos's job --"
expect_fail "sign-macos with contents: write" "release.yaml sign-macos must hold exactly" \
  "$release" "$mac_runner" $'    runs-on: macos-latest\n    timeout-minutes: 60\n    environment: release\n    permissions:\n      contents: write\n'
expect_fail "sign-macos with a further permission" "release.yaml sign-macos must hold exactly" \
  "$release" "$mac_runner" $'    runs-on: macos-latest\n    timeout-minutes: 60\n    environment: release\n    permissions:\n      contents: read\n      id-token: write\n'
expect_fail "sign-macos on ubuntu-latest" "release.yaml sign-macos must run on macos-latest" \
  "$release" "$mac_runner" $'    runs-on: ubuntu-latest\n    timeout-minutes: 60\n    environment: release\n    permissions:\n      contents: read\n'
expect_fail "sign-macos on a self-hosted runner" "release.yaml sign-macos must run on macos-latest" \
  "$release" "$mac_runner" $'    runs-on: [self-hosted, macOS]\n    timeout-minutes: 60\n    environment: release\n    permissions:\n      contents: read\n'
expect_fail "sign-macos with a timeout beyond 60 minutes" "release.yaml sign-macos must set timeout-minutes to at most 60" \
  "$release" "$mac_runner" $'    runs-on: macos-latest\n    timeout-minutes: 120\n    environment: release\n    permissions:\n      contents: read\n'
expect_fail "sign-macos with no timeout" "release.yaml sign-macos must set timeout-minutes to at most 60" \
  "$release" "$mac_runner" $'    runs-on: macos-latest\n    environment: release\n    permissions:\n      contents: read\n'
expect_fail "a shell set for sign-macos's job" "release.yaml sign-macos: sign-macos sets defaults.run.shell" \
  "$release" "$mac_runner" "${mac_runner}"$'    defaults:\n      run:\n        shell: bash\n'
expect_fail "a shell set for a step of sign-macos" "release.yaml sign-macos: step \"Sign The App\" sets shell" \
  "$release" $'      - name: Sign The App\n' $'      - name: Sign The App\n        shell: bash\n'
expect_fail "a checkout in sign-macos" "release.yaml sign-macos: step \"Checkout\" checks out the repository" \
  "$release" $'      - name: Download The Unsigned Mac App\n        timeout-minutes: 3\n' $'      - name: Checkout\n        uses: actions/checkout@v7\n        with:\n          persist-credentials: false\n      - name: Download The Unsigned Mac App\n        timeout-minutes: 3\n'
expect_fail "another action in sign-macos" "uses actions/setup-node@v7; only actions/download-artifact and actions/upload-artifact are allowed" \
  "$release" $'      - name: Download The Unsigned Mac App\n        timeout-minutes: 3\n' $'      - name: Node\n        uses: actions/setup-node@v7\n      - name: Download The Unsigned Mac App\n        timeout-minutes: 3\n'
expect_fail "an artifact action of sign-macos that is not on a major tag" "uses actions/upload-artifact@main, not a major tag" \
  "$release" $'        uses: actions/upload-artifact@v7\n        with:\n          name: notary-log-macos' $'        uses: actions/upload-artifact@main\n        with:\n          name: notary-log-macos'
expect_fail "an artifact download of sign-macos from another repository" "gives actions/download-artifact the input repository" \
  "$release" $'          name: marshal-macos-app\n          path: unsigned\n      # refuses' $'          name: marshal-macos-app\n          repository: someone/else\n          path: unsigned\n      # refuses'
expect_fail "an artifact upload of sign-macos with another input" "gives actions/upload-artifact the input overwrite" \
  "$release" $'          name: marshal-macos-arm64-signed\n          path: signed\n' $'          name: marshal-macos-arm64-signed\n          overwrite: true\n          path: signed\n'
expect_fail "a script of sign-macos without its marker" "the script of step \"Hash The Signed Disk Image\" does not start with a \"# sign-macos: <name>\" marker line" \
  "$release" "$mac_hash_marker" $'          # hash\n'
expect_fail "a \${{ }} inside a sign-macos script" "release.yaml sign-macos: step \"Hash The Signed Disk Image\" expands \${{ }} inside run" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          echo "${{ github.ref }}"\n'
expect_fail "a sign-macos script that names another job's marker" "does not start with a \"# sign-macos: <name>\" marker line" \
  "$release" "$mac_hash_marker" $'          # sign-update: hash\n'
# a marker's name is lowercase words joined by single hyphens, as update-archive is.
mac_archive_marker=$'          # sign-macos: update-archive\n'
for malformed in update--archive -update-archive update-archive-; do
  expect_fail "a sign-macos script marked with the malformed name ${malformed}" "does not start with a \"# sign-macos: <name>\" marker line" \
    "$release" "$mac_archive_marker" $'          # sign-macos: '"${malformed}"$'\n'
done
expect_fail "a sign-macos without its notarize step" "release.yaml sign-macos must have exactly one \"# sign-macos: notarize\" step" \
  "$release" $'          # sign-macos: notarize\n' $'          # sign-macos: submit\n'
expect_fail "a sign-macos with two keychain steps" "release.yaml sign-macos must have exactly one \"# sign-macos: keychain\" step" \
  "$release" $'          # sign-macos: dmg\n' $'          # sign-macos: keychain\n'

echo "-- what sign-macos's scripts may run --"
expect_fail "a signing tool called by name in sign-macos" "calls shasum by name, not by its system path" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          shasum -a 256 x\n'
expect_fail "hdiutil called by name in sign-macos" "calls hdiutil by name, not by its system path" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          hdiutil info\n'
expect_fail "ditto called by name in sign-macos" "calls ditto by name, not by its system path" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          ditto a b\n'
expect_fail "a signing tool called at a literal path in sign-macos" "runs /usr/bin/codesign, which is neither a shell built-in, a base utility nor a tool at its system path" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          /usr/bin/codesign --verify x\n'
expect_fail "a system tool sign-macos does not use" "calls \$SYSTEM_BIN/python3, which is not one of security, codesign, openssl, plutil, shasum, xcrun, ditto, hdiutil" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          "$SYSTEM_BIN/python3" x\n'
expect_fail "a system tool of sign-update called in sign-macos" "calls \$SYSTEM_BIN/unshare, which is not one of security" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          "$SYSTEM_BIN/unshare" true\n'
expect_fail "SBIN used by sign-macos" "uses SYSTEM_SBIN; sign-macos calls only" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          "$SYSTEM_SBIN/diskutil" list\n'
expect_fail "a command outside sign-macos's list" "runs grep, which is neither a shell built-in, a base utility nor a tool at its system path" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          grep x y\n'
expect_fail "a package manager in sign-macos" "runs the package manager brew" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          brew install x\n'
expect_fail "a download in sign-macos" "runs curl; the job downloads nothing but its artifacts" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          curl -o x https://example.com/x\n'
expect_fail "an interpreter in sign-macos" "runs bash, which could run a file from the repository" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          bash other.sh\n'
expect_fail "a reference to the repository's files in sign-macos" "refers to the repository's files" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          cat .github/scripts/x\n'
expect_fail "SYSTEM_BIN used in sign-macos without its line" "uses SYSTEM_BIN without the line" \
  "$release" "$mac_hash_marker"$'          set -euo pipefail\n          : "${SYSTEM_BIN:=/usr/bin}"\n' "$mac_hash_marker"$'          set -euo pipefail\n'
expect_fail "another default for SYSTEM_BIN in sign-macos" "gives SYSTEM_BIN a default other than /usr/bin" \
  "$release" "$mac_hash_marker"$'          set -euo pipefail\n          : "${SYSTEM_BIN:=/usr/bin}"' "$mac_hash_marker"$'          set -euo pipefail\n          : "${SYSTEM_BIN:=/tmp/bin}"'
expect_fail "an assignment to PATH in sign-macos" "assigns PATH" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          PATH=/tmp/bin\n'
expect_fail "a script of sign-macos the analysis cannot read" "cannot be analysed: an unterminated double quote" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          echo "unterminated\n'
expect_fail "find -exec in sign-macos" "runs find with -exec" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          find . -exec true {} +\n'
expect_fail "a write to GITHUB_PATH in sign-macos" "refers to GITHUB_PATH, which could change where the tools are found" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          echo /tmp >> "$GITHUB_PATH"\n'
expect_fail "a write to GITHUB_ENV in sign-macos outside its one export" "refers to GITHUB_ENV other than to set APPLICATION_IDENTITY" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          echo "x=y" >> "$GITHUB_ENV"\n'
expect_fail "a write to GITHUB_ENV beside sign-macos's one export" "writes GITHUB_ENV outside its block of APPLICATION_IDENTITY" \
  "$release" "$mac_hash_marker" "$mac_hash_marker"$'          echo "x=y" >> "$GITHUB_ENV"\n          {\n            echo "APPLICATION_IDENTITY=${hash}"\n          } >>"$GITHUB_ENV"\n'
expect_fail "another name in sign-macos's GITHUB_ENV export" "refers to GITHUB_ENV other than to set APPLICATION_IDENTITY" \
  "$release" $'            echo "APPLICATION_IDENTITY=${application_identity}"\n' $'            echo "APPLICATION_IDENTITY=${application_identity}"\n            echo "PATH=${application_identity}"\n'
expect_fail "a sign-macos check step that does not name a tool it calls" "release.yaml sign-macos: the check script does not check that ditto exists" \
  "$release" 'bin_tools="security codesign openssl plutil shasum xcrun ditto hdiutil tar"' 'bin_tools="security codesign openssl plutil shasum xcrun hdiutil tar"'
expect_fail "a sign-macos check step that does not name hdiutil" "release.yaml sign-macos: the check script does not check that hdiutil exists" \
  "$release" 'bin_tools="security codesign openssl plutil shasum xcrun ditto hdiutil tar"' 'bin_tools="security codesign openssl plutil shasum xcrun ditto tar"'
expect_fail "a sign-macos check step that does not name tar" "release.yaml sign-macos: the check script does not check that tar exists" \
  "$release" 'bin_tools="security codesign openssl plutil shasum xcrun ditto hdiutil tar"' 'bin_tools="security codesign openssl plutil shasum xcrun ditto hdiutil"'
expect_fail "a sign-macos check step that does not look for the xcrun tools" "release.yaml sign-macos: the check script does not look for notarytool and stapler with xcrun --find" \
  "$release" 'for tool in notarytool stapler; do' 'for tool in notarytool; do'
# the disk image is built with the arguments the app job uses.
expect_fail "sign-macos building the disk image with another format" "release.yaml sign-macos: hdiutil create's arguments differ from the app job's" \
  "$release" '-format UDZO -ov "$image"; do' '-format UDBZ -ov "$image"; do'
expect_fail "the app job building the disk image with another format" "release.yaml sign-macos: hdiutil create's arguments differ from the app job's" \
  "$release_build" '-format UDZO -ov "$image"; do' '-format UDBZ -ov "$image"; do'
expect_fail "the app job with no hdiutil create" "release-build.yaml's app-macos job must call hdiutil create exactly once, not 0 times" \
  "$release_build" '-format UDZO -ov "$image"; do' '-format UDZO -ov "$image"; do # no'
expect_fail "sign-macos with no hdiutil create" "release.yaml sign-macos must call hdiutil create exactly once, not 0 times" \
  "$release" '-format UDZO -ov "$image"; do' '-format UDZO -ov "$image"; do # no
          :; done
          until "$SYSTEM_BIN/hdiutil" info; do'

echo "-- verify-macos's job --"
expect_fail "verify-macos on ubuntu-latest" "release.yaml verify-macos must run on macos-latest" \
  "$release" "$verify_runner" $'    runs-on: ubuntu-latest\n    timeout-minutes: 20\n    permissions:\n      contents: read\n'
expect_fail "verify-macos on a self-hosted runner" "release.yaml verify-macos must run on macos-latest" \
  "$release" "$verify_runner" $'    runs-on: [self-hosted, macOS]\n    timeout-minutes: 20\n    permissions:\n      contents: read\n'
expect_fail "verify-macos with contents: write" "release.yaml verify-macos must hold exactly" \
  "$release" "$verify_runner" $'    runs-on: macos-latest\n    timeout-minutes: 20\n    permissions:\n      contents: write\n'
expect_fail "verify-macos with a further permission" "release.yaml verify-macos must hold exactly" \
  "$release" "$verify_runner" $'    runs-on: macos-latest\n    timeout-minutes: 20\n    permissions:\n      contents: read\n      id-token: write\n'
expect_fail "verify-macos with a timeout beyond 20 minutes" "release.yaml verify-macos must set timeout-minutes to at most 20" \
  "$release" "$verify_runner" $'    runs-on: macos-latest\n    timeout-minutes: 60\n    permissions:\n      contents: read\n'
expect_fail "verify-macos with a checkout that keeps credentials" "release.yaml verify-macos: a checkout does not set persist-credentials: false" \
  "$release" "$verify_checkout" $'    steps:\n      - name: Checkout\n        uses: actions/checkout@v7\n      - name: Download The Unsigned Mac App'
expect_fail "verify-macos with a checkout that sets persist-credentials to true" "release.yaml verify-macos: a checkout does not set persist-credentials: false" \
  "$release" "$verify_checkout" $'    steps:\n      - name: Checkout\n        uses: actions/checkout@v7\n        with:\n          persist-credentials: true\n      - name: Download The Unsigned Mac App'
expect_fail "verify-macos with a cache action" "release.yaml verify-macos uses a cache" \
  "$release" "$verify_checkout" $'    steps:\n      - name: Cache\n        uses: actions/cache@v4\n        with:\n          path: x\n          key: y\n      - name: Checkout\n        uses: actions/checkout@v7\n        with:\n          persist-credentials: false\n      - name: Download The Unsigned Mac App'
expect_fail "verify-macos without a checkout" "release.yaml verify-macos has no checkout" \
  "$release" "$verify_checkout" $'    steps:\n      - name: Download The Unsigned Mac App'

echo "-- update-tool --"
expect_fail "update-tool with contents: write" "release.yaml update-tool must hold exactly" \
  "$release" "$tool_limits" $'    timeout-minutes: 15\n    permissions:\n      contents: write\n    outputs:\n      tauri_cli_sha256'
expect_fail "update-tool on a self-hosted runner" "release.yaml update-tool must run on ubuntu-latest" \
  "$release" "$tool_runs_on" $'    runs-on: [self-hosted, linux]\n    # twice the whole time'
expect_fail "update-tool with a timeout beyond 15 minutes" "release.yaml update-tool must set timeout-minutes to at most 15" \
  "$release" "$tool_limits" $'    timeout-minutes: 40\n    permissions:\n      contents: read\n    outputs:\n      tauri_cli_sha256'
expect_fail "update-tool with a checkout that keeps credentials" "release.yaml update-tool: a checkout does not set persist-credentials: false" \
  "$release" $'      - name: Checkout\n        uses: actions/checkout@v7\n        with:\n          persist-credentials: false\n      - name: Install Pinned Rust Toolchain\n        working-directory: app' $'      - name: Checkout\n        uses: actions/checkout@v7\n      - name: Install Pinned Rust Toolchain\n        working-directory: app'
expect_fail "update-tool with mise's cache left out" "release.yaml update-tool: mise-action must set cache: false" \
  "$release" $'          install_args: cargo-deny\n          cache: false\n' $'          install_args: cargo-deny\n'
expect_fail "update-tool with mise's cache on" "release.yaml update-tool: mise-action must set cache: false" \
  "$release" $'          install_args: cargo-deny\n          cache: false\n' $'          install_args: cargo-deny\n          cache: true\n'
expect_fail "update-tool without the mise action" "release.yaml update-tool does not use jdx/mise-action" \
  "$release" 'uses: jdx/mise-action@3277a0f272901982804abc53abd93520db809be4 # v5.4.0' 'uses: other/mise-action@3277a0f272901982804abc53abd93520db809be4 # v5.4.0'
expect_fail "update-tool with a cache action" "release.yaml update-tool uses a cache" \
  "$release" $'      - name: Build The Update Tools\n' $'      - name: Cache\n        uses: actions/cache@v4\n        with:\n          path: x\n          key: y\n      - name: Build The Update Tools\n'
expect_fail "update-tool that does not run the script" "release.yaml update-tool does not run .github/scripts/build-update-tools.sh" \
  "$release" 'run: bash .github/scripts/build-update-tools.sh' 'run: bash .github/scripts/other-tools.sh'
expect_fail "a shell set for a step of update-tool" "release.yaml update-tool: step \"Build The Update Tools\" sets shell" \
  "$release" $'      - name: Build The Update Tools\n' $'      - name: Build The Update Tools\n        shell: bash\n'
expect_fail "a shell set for update-tool's job" "release.yaml update-tool sets defaults.run.shell" \
  "$release" "$tool_limits" $'    timeout-minutes: 15\n    defaults:\n      run:\n        shell: bash\n    permissions:\n      contents: read\n    outputs:\n      tauri_cli_sha256'

echo "-- what attest attests --"
expect_fail "an attest subject list without latest.json" "release.yaml attest's subject-path must list exactly" \
  "$release" $'            release-files/latest.json\n' ""
expect_fail "an attest subject list with SHA256SUMS" "release.yaml attest's subject-path must list exactly" \
  "$release" $'            release-files/latest.json\n' $'            release-files/latest.json\n            release-files/SHA256SUMS\n'
expect_fail "an attest subject list without the disk image" "release.yaml attest's subject-path must list exactly" \
  "$release" $'            release-files/${{ steps.files.outputs.macos_dmg }}\n' ""
expect_fail "an attest subject list with another disk image output" "release.yaml attest's subject-path must list exactly" \
  "$release" $'            release-files/${{ steps.files.outputs.macos_dmg }}\n' $'            release-files/${{ steps.files.outputs.windows }}\n'
expect_fail "an attest subject list without the update archive" "release.yaml attest's subject-path must list exactly" \
  "$release" $'            release-files/${{ steps.files.outputs.macos_update }}\n' ""
expect_fail "an attest subject list with another update archive output" "release.yaml attest's subject-path must list exactly" \
  "$release" $'            release-files/${{ steps.files.outputs.macos_update }}\n' $'            release-files/${{ steps.files.outputs.windows }}\n'
expect_fail "an attest subject list without the MSI" "release.yaml attest's subject-path must list exactly" \
  "$release" $'            release-files/${{ steps.files.outputs.windows_msi }}\n' ""
expect_fail "an attest job without its attest step" "release.yaml attest must have exactly one actions/attest step" \
  "$release" 'uses: actions/attest@v4' 'uses: actions/other@v4'

echo "-- the Mac app job --"
expect_fail "the Mac app job on a self-hosted runner" "app-macos job must run on macos-latest" \
  "$release_build" $'    name: Build The Mac App\n    runs-on: macos-latest' $'    name: Build The Mac App\n    runs-on: self-hosted'
expect_fail "the Mac app job with another time bound" "app-macos job must be bounded at 45 minutes" \
  "$release_build" $'    name: Build The Mac App\n    runs-on: macos-latest\n    timeout-minutes: 45' $'    name: Build The Mac App\n    runs-on: macos-latest\n    timeout-minutes: 90'
expect_fail "an Environment on the Mac app job" "release-build.yaml: job app-macos declares an environment" \
  "$release_build" $'    name: Build The Mac App\n' $'    name: Build The Mac App\n    environment: release\n'
expect_fail "a signing secret in the Mac app job" "release-build.yaml: jobs.app-macos.env.APPLE_P12_PASSWORD reads" \
  "$release_build" $'    name: Build The Mac App\n' $'    name: Build The Mac App\n    env:\n      APPLE_P12_PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n'
expect_fail "the Mac app job without its hash output" "must output app_sha256 from its hash step" \
  "$release_build" $'      app_sha256: ${{ steps.hash.outputs.app_sha256 }}\n' ''
expect_fail "a workflow that does not hand over the app hash" "must hand over the app-macos job's app_sha256" \
  "$release_build" 'value: ${{ jobs.app-macos.outputs.app_sha256 }}' 'value: ${{ jobs.assemble.outputs.artifact }}'
expect_fail "a cache action in the Mac app job" "app-macos job uses actions/cache" \
  "$release_build" $'      # holds no secret. sign-macos and' $'      - name: Cache\n        uses: actions/cache@v4\n        with:\n          path: target\n          key: mac\n      # holds no secret. sign-macos and'
expect_fail "the Mac app in the unsigned set's artifact" "must upload marshal-macos-app once and no other artifact" \
  "$release_build" $'          name: marshal-macos-app\n' $'          name: marshal-release\n'
expect_fail "a Mac app build that signs" "must build with \`cargo tauri build ... --no-sign\`" \
  "$release_build" 'cargo tauri build --bundles app --no-sign' 'cargo tauri build --bundles app'
expect_fail "a Mac app build installed without --locked" "must build with \`cargo tauri build ... --no-sign\`" \
  "$release_build" '--version "=${tauri_cli_version}" --locked' '--version "=${tauri_cli_version}"'
expect_fail "an unsigned set that waits for the Mac app" "assemble needs app-macos" \
  "$release_build" $'  assemble:\n    name: Assemble The Release Files\n    needs: build\n' $'  assemble:\n    name: Assemble The Release Files\n    needs: [build, app-macos]\n'
stamp_step=$'          bash ../.github/scripts/set-release-version.sh "$VERSION"\n          git diff > "${RUNNER_TEMP}/stamp.diff"\n'
expect_fail "a Mac app job that never writes the release version" "app-macos job must write the release version with set-release-version.sh" \
  "$release_build" "$stamp_step" $'          git diff > "${RUNNER_TEMP}/stamp.diff"\n'
expect_fail "a Mac app job that writes the release version only after the build" "app-macos job must write the release version before any step that runs cargo" \
  "$release_build" "$stamp_step" $'          git diff > "${RUNNER_TEMP}/stamp.diff"\n' \
  "$release_build" $'      - name: Fail If The Build Changed A Tracked File\n        run: |\n' $'      - name: Fail If The Build Changed A Tracked File\n        run: |\n          bash ../.github/scripts/set-release-version.sh x\n'
expect_fail "a Mac app job that writes the release version after the location test" "app-macos job must write the release version before any step that runs cargo" \
  "$release_build" "$stamp_step" $'          git diff > "${RUNNER_TEMP}/stamp.diff"\n' \
  "$release_build" 'run: cargo test --locked --release --package marshal-session --lib location' $'run: |\n          cargo test --locked --release --package marshal-session --lib location\n          bash ../.github/scripts/set-release-version.sh x'
expect_fail "a release version step with a condition" "must write the release version with set-release-version.sh in a step with no condition" \
  "$release_build" $'      # stamped tree is kept for the check after the build.\n      - name: Write The Release Version\n' $'      # stamped tree is kept for the check after the build.\n      - name: Write The Release Version\n        if: github.event_name == \'workflow_dispatch\'\n'
expect_fail "a release version step that writes a fixed version" "must pass set-release-version.sh \"\$VERSION\", set from inputs.version, and no fixed version" \
  "$release_build" "$stamp_step" $'          bash ../.github/scripts/set-release-version.sh 1.2.3\n          git diff > "${RUNNER_TEMP}/stamp.diff"\n'
expect_fail "a release version step that only mentions the script in a comment" "must write the release version with set-release-version.sh in a step with no condition" \
  "$release_build" "$stamp_step" $'          # bash ../.github/scripts/set-release-version.sh "$VERSION"\n          git diff > "${RUNNER_TEMP}/stamp.diff"\n'
expect_fail "a release version step whose VERSION is not the input" "must pass set-release-version.sh \"\$VERSION\", set from inputs.version, and no fixed version" \
  "$release_build" $'        env:\n          VERSION: ${{ inputs.version }}\n        run: |\n          bash ../.github/scripts/set-release-version.sh "$VERSION"' $'        env:\n          VERSION: 9.9.9\n        run: |\n          bash ../.github/scripts/set-release-version.sh "$VERSION"'
expect_fail "a release version step that ignores the script's failure" "must pass set-release-version.sh \"\$VERSION\", set from inputs.version, and no fixed version" \
  "$release_build" "$stamp_step" $'          bash ../.github/scripts/set-release-version.sh "$VERSION" || true\n          git diff > "${RUNNER_TEMP}/stamp.diff"\n'
expect_fail "a release version step that gives the script another argument" "must pass set-release-version.sh \"\$VERSION\", set from inputs.version, and no fixed version" \
  "$release_build" "$stamp_step" $'          bash ../.github/scripts/set-release-version.sh "$VERSION" "$RUNNER_TEMP"\n          git diff > "${RUNNER_TEMP}/stamp.diff"\n'
host_block=$'      # the build is native, so a change of runner image fails here instead of\n      # shipping an executable of the wrong architecture.\n      - name: Check The Compiler\'s Host Target\n        run: |\n          host="$(rustc -vV | tr -d \'\\r\' | sed -n \'s/^host: //p\')"\n          if [[ "$host" != "aarch64-apple-darwin" ]]; then\n            echo "error: rustc\'s host target is \'${host}\', not aarch64-apple-darwin; this runner image builds the wrong architecture" >&2\n            exit 1\n          fi\n          echo "rustc\'s host target is ${host}."\n'
expect_fail "a Mac app job that does not check the compiler's host target" "must fail unless rustc's host target is aarch64-apple-darwin" \
  "$release_build" "$host_block" ''
expect_fail "a Mac app job that checks for another host target" "must fail unless rustc's host target is aarch64-apple-darwin" \
  "$release_build" '[[ "$host" != "aarch64-apple-darwin" ]]' '[[ "$host" != "x86_64-apple-darwin" ]]'
expect_fail "a host target check with a condition" "must fail unless rustc's host target is aarch64-apple-darwin" \
  "$release_build" $'      - name: Check The Compiler\'s Host Target\n        run: |\n          host="$(rustc -vV | tr -d \'\\r\' | sed -n \'s/^host: //p\')"\n          if [[ "$host" != "aarch64-apple' $'      - name: Check The Compiler\'s Host Target\n        if: github.event_name == \'workflow_dispatch\'\n        run: |\n          host="$(rustc -vV | tr -d \'\\r\' | sed -n \'s/^host: //p\')"\n          if [[ "$host" != "aarch64-apple'
location_test='run: cargo test --locked --release --package marshal-session --lib location'
expect_fail "a Mac app job that checks the compiler's host target after the location test" "must check rustc's host target before any step that runs cargo" \
  "$release_build" "$host_block" '' \
  "$release_build" "$location_test" "${location_test}"$'\n'"${host_block%$'\n'}"
signing_anchor='          test -f "${app}/Contents/Resources/icon.icns"'
for signing in '/usr/bin/codesign --force --sign - "$app"' '/usr/bin/codesign -s - "$app"' '/usr/bin/codesign -fs - "$app"' '/usr/bin/security import cert.p12 -k login.keychain' '/usr/bin/xcrun notarytool submit app.zip' '/usr/bin/xcrun stapler staple app.dmg'; do
  expect_fail "the Mac app job running ${signing}" "signs, imports a certificate, notarizes or staples" \
    "$release_build" "$signing_anchor" "${signing_anchor}"$'\n          '"${signing}"
done
expect_fail "the measuring step's marker in a comment of another step" "signs, imports a certificate, notarizes or staples" \
  "$release_build" "$signing_anchor" "${signing_anchor}"$'\n          # MEASURED: signing tools\n          /usr/bin/xcrun notarytool submit app.zip'
expect_fail "a measuring step that does not run the openssl decode" "does not run /usr/bin/openssl enc -base64 -d -A" \
  "$release_build" "printf 'dGVzdA==' | /usr/bin/openssl enc -base64 -d -A" "printf 'dGVzdA==' | /usr/bin/openssl version"
for operation in '/usr/bin/xcrun notarytool submit app.zip' '/usr/bin/xcrun stapler staple app.dmg'; do
  expect_fail "the measuring step running ${operation}" "signs, imports a certificate, notarizes or staples" \
    "$release_build" '          echo "MEASURED: signing tools:${found}"' $'          echo "MEASURED: signing tools:${found}"\n          '"${operation}"
done
expect_fail "a measuring step that does not list hdiutil" "does not measure /usr/bin/hdiutil" \
  "$release_build" 'bin_tools="security codesign openssl plutil shasum xcrun ditto hdiutil tar"' 'bin_tools="security codesign openssl plutil shasum xcrun ditto tar"'
expect_fail "a measuring step that does not list tar" "does not measure /usr/bin/tar" \
  "$release_build" 'bin_tools="security codesign openssl plutil shasum xcrun ditto hdiutil tar"' 'bin_tools="security codesign openssl plutil shasum xcrun ditto hdiutil"'
expect_fail "a measuring step that does not list ditto" "does not measure /usr/bin/ditto" \
  "$release_build" 'bin_tools="security codesign openssl plutil shasum xcrun ditto hdiutil tar"' 'bin_tools="security codesign openssl plutil shasum xcrun hdiutil tar"'
expect_fail "a measuring step that does not look for the xcrun tools" "does not look for notarytool and stapler with xcrun --find" \
  "$release_build" 'for tool in notarytool stapler; do' 'for tool in notarytool; do'
expect_fail "a measuring step that does not fail" "does not fail when a tool is missing" \
  "$release_build" $'            echo "error: the signing jobs call tools that are missing or do not behave as they rely on:${missing}" >&2\n            exit 1' $'            echo "error: the signing jobs call tools that are missing or do not behave as they rely on:${missing}" >&2'
expect_fail "a measuring step with a condition" "has a condition, which could skip it" \
  "$release_build" $'      - name: Check The Signing Tools\n' $'      - name: Check The Signing Tools\n        if: github.event_name == \'workflow_dispatch\'\n'
expect_fail "a measuring step that receives a signing value" "receives a signing value" \
  "$release_build" $'      - name: Check The Signing Tools\n' $'      - name: Check The Signing Tools\n        env:\n          APPLE_P12_PASSWORD: ${{ secrets.APPLE_P12_PASSWORD }}\n'
expect_fail "a measuring step that does not print MEASURED" "has no step that prints the MEASURED: signing tools line" \
  "$release_build" 'echo "MEASURED: signing tools:${found}"' 'echo "signing tools:${found}"'

expect_fail "a release build without the Mac app job" "release-build.yaml has no app-macos job" \
  "$release_build" $'  app-macos:\n    name: Build The Mac App' $'  app-mac:\n    name: Build The Mac App'

echo "-- a file the check cannot read --"
expect_fail_without "a missing release.yaml" "release.yaml is missing or unreadable" "$release"
expect_fail_without "a missing release-build.yaml" "release-build.yaml is missing or unreadable" "$release_build"
expect_fail "a workflow in a syntax the check does not support" "cannot be read" \
  "$release" $'permissions:\n  contents: read\n' $'permissions: {contents: read}\n'

if [[ $failures -ne 0 ]]; then
  echo "${failures} release shape case(s) failed." >&2
  exit 1
fi
echo "All release shape cases passed."
