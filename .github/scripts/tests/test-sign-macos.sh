#!/usr/bin/env bash
# runs the `run:` scripts of release.yaml's sign-macos job in order, against
# recording stand-ins of the macOS signing tools, because nothing before a release
# can run the job with real credentials. it also runs the hash step of the
# verify-macos job, which no other test reaches. the scripts are extracted from
# release.yaml, not copied, and each runs with only the environment its own step
# declares, with the secrets resolved to fake values, and with a PATH that holds no
# signing tool,
# so a call that skips the SYSTEM_BIN prefix fails. the stand-ins record every
# call, and check what only the tools can see: that the keychain password and
# every line of the .p8 were masked before they were used, and that the .p12 and
# the key file have mode 0600.
#
# covered, each as a case below:
#   - the refusals before any `security` call, and after, among them a certificate
#     that is another team's, expired, a second of its name, or not the identity's,
#     an app archive that is not one Marshal.app with one executable and no nested
#     code, and a designated requirement that is not form A or B;
#   - the flags of ditto, codesign, hdiutil, notarytool, stapler and tar, and their order,
#     among them that the update archive is packed from the signed app, after the disk
#     image is stapled and hashed, with COPYFILE_DISABLE set, and that its hash is an
#     output of the job;
#   - hdiutil create's three attempts;
#   - the deletion of the keychain and the files after a pass, after a failure
#     injected at each stand-in call, and after a failure at the end of each step;
#   - that no secret value and no line of the .p8 appears in the job's output;
#   - that the notary log is where the upload step looks whenever a submission
#     ID exists;
#   - verify-macos's hash step, which compares the app archive with the app job's
#     hash and the disk image and the update archive with sign-macos's before the
#     repository script runs: a pass, an app archive that has another hash, and a
#     disk image and an update archive that each have another, each refused.
# it also runs check-macos-app-jobs.mjs, which checks that the jobs name no
# Installer secret, that their hdiutil create arguments equal the app job's, that
# their designated requirement forms, normalizer and clause splitter equal
# test-signed-dmg.sh's, that sign-macos's tar flags equal the feed round trip's pack
# job's, that test-signed-dmg.sh and that pack job run check-update-archive.sh and keep
# no entry rule of their own, which their tar lines pin (a listing with tar, with bsdtar
# or without a dash each has an altered copy), and that the pack job checks the
# repository out, without credentials, and holds `contents: read` with no Environment and
# no secret (an altered copy for each of those), and that the app job measures every
# tool they call, and shows each of those checks fail on an altered copy. takes an
# optional workflow file for the job cases; the default is release.yaml. needs GNU sed and sha256sum, so it
# runs on Linux (CI), not on macOS.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repository="$(cd "${here}/../../.." && pwd)"
workflow="${1:-${repository}/.github/workflows/release.yaml}"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT

command -v jq >/dev/null || {
  echo "error: jq is required; mise provides it" >&2
  exit 1
}

version=1.2.3
team=ABCDE12345
identifier=app.axross.marshal
application_identity=A1A1A1A1A1A1A1A1A1A1A1A1A1A1A1A1A1A1A1A1
# the hash the find-identity stand-in gives its Apple Development identity.
development_identity=C1C1C1C1C1C1C1C1C1C1C1C1C1C1C1C1C1C1C1C1
application_name="Developer ID Application: Test Maintainer (${team})"
keychain_password=6b1f0e9c2d4a8b7e3f5c1a0d9e8b7c6a5f4e3d2c1b0a9f8e
submission=8c4f2a1e-0b3d-4a6e-9f7c-1d2e3f4a5b6c
archive="marshal-${version}-macos-arm64-app.zip"
image="marshal-${version}-macos-arm64.dmg"
update_archive="marshal-${version}-macos-arm64.app.tar.gz"
archive_content="app archive bytes"
archive_sha256="$(printf '%s\n' "$archive_content" | sha256sum | cut -d' ' -f1)"
image_content="signed disk image bytes"
image_sha256="$(printf '%s\n' "$image_content" | sha256sum | cut -d' ' -f1)"
update_content="update archive bytes"
update_sha256="$(printf '%s\n' "$update_content" | sha256sum | cut -d' ' -f1)"

node "${here}/check-macos-app-jobs.mjs" "$repository"
# shellcheck disable=SC2016 # the text the sed edits find is literal, not an expansion.
for check in hdiutil-arguments tar-flags tar-flags-after-a-valued-option pack-job-checker-removed pack-job-lists-entries pack-job-lists-entries-with-bsdtar pack-job-lists-entries-without-a-dash pack-job-no-checkout pack-job-checkout-keeps-credentials pack-job-write-permission pack-job-environment pack-job-secret signed-dmg-checker-removed signed-dmg-lists-entries checker-unmeasured-tool requirement-form-a requirement-form-b requirement-normalizer requirement-clauses unmeasured-tool unmeasured-tar unmeasured-literal-tool unmeasured-literal-xcrun-tool; do
  altered="${work}/altered-${check}"
  mkdir -p "${altered}/.github/workflows" "${altered}/.github/scripts/tests"
  cp "${repository}/.github/scripts/check-update-archive.sh" "${altered}/.github/scripts/"
  cp "${repository}/.github/workflows/release.yaml" "${repository}/.github/workflows/release-build.yaml" "${repository}/.github/workflows/merge-checks.yaml" "${altered}/.github/workflows/"
  cp "${repository}/.github/scripts/tests/test-signed-dmg.sh" "${altered}/.github/scripts/tests/"
  case "$check" in
    hdiutil-arguments) sed -i 's/-format UDZO -ov "\$image"; do/-format UDBZ -ov "$image"; do/' "${altered}/.github/workflows/release.yaml" ;;
    tar-flags) sed -i 's/--no-mac-metadata --no-xattrs -czf "\$archive" -C app/--no-xattrs -czf "$archive" -C app/' "${altered}/.github/workflows/release.yaml" ;;
    tar-flags-after-a-valued-option)
      # both lines gain an option that takes a separate value, and only the flags after it differ.
      sed -i 's/"\$SYSTEM_BIN\/tar" --no-mac-metadata --no-xattrs -czf/"$SYSTEM_BIN\/tar" --format ustar --no-xattrs -czf/' "${altered}/.github/workflows/release.yaml"
      sed -i 's|/usr/bin/tar --no-mac-metadata --no-xattrs -czf|/usr/bin/tar --format ustar --no-mac-metadata --no-xattrs -czf|' "${altered}/.github/workflows/merge-checks.yaml"
      ;;
    pack-job-checker-removed) sed -i '/check-update-archive\.sh/d' "${altered}/.github/workflows/merge-checks.yaml" ;;
    pack-job-lists-entries) sed -i '/COPYFILE_DISABLE=1 \/usr\/bin\/tar/a\          entries="$(/usr/bin/tar -tzf "$archive")"' "${altered}/.github/workflows/merge-checks.yaml" ;;
    pack-job-lists-entries-with-bsdtar) sed -i '/COPYFILE_DISABLE=1 \/usr\/bin\/tar/a\          entries="$(/usr/bin/bsdtar -tzf "$archive")"' "${altered}/.github/workflows/merge-checks.yaml" ;;
    pack-job-lists-entries-without-a-dash) sed -i '/COPYFILE_DISABLE=1 \/usr\/bin\/tar/a\          entries="$(/usr/bin/tar tzf "$archive")"' "${altered}/.github/workflows/merge-checks.yaml" ;;
    pack-job-no-checkout) sed -i '/^  update-feed-pack:/,/Download The Unsigned Mac App/{/- name: Checkout$/,/persist-credentials: false/d}' "${altered}/.github/workflows/merge-checks.yaml" ;;
    pack-job-checkout-keeps-credentials) sed -i '/^  update-feed-pack:/,/Download The Unsigned Mac App/s/persist-credentials: false/persist-credentials: true/' "${altered}/.github/workflows/merge-checks.yaml" ;;
    pack-job-environment) sed -i '/^  update-feed-pack:/,/^    steps:/s/^    runs-on: macos-latest$/&\n    environment: release/' "${altered}/.github/workflows/merge-checks.yaml" ;;
    pack-job-secret) sed -i '/^  update-feed-pack:/,/^    steps:/s/^      RELEASE_VERSION: .*$/&\n      X: ${{ secrets.X }}/' "${altered}/.github/workflows/merge-checks.yaml" ;;
    pack-job-write-permission) sed -i '/^  update-feed-pack:/,/^    outputs:/s/contents: read/contents: write/' "${altered}/.github/workflows/merge-checks.yaml" ;;
    signed-dmg-checker-removed) sed -i '/check-update-archive\.sh" "\$update_archive"/d' "${altered}/.github/scripts/tests/test-signed-dmg.sh" ;;
    signed-dmg-lists-entries) sed -i '/check-update-archive\.sh" "\$update_archive"/a\update_entries="$("$SYSTEM_BIN/tar" -tzf "$update_archive")"' "${altered}/.github/scripts/tests/test-signed-dmg.sh" ;;
    checker-unmeasured-tool) sed -i '/^ok() {/i\"$SYSTEM_BIN/stat" -f %z "$archive" >/dev/null' "${altered}/.github/scripts/check-update-archive.sh" ;;
    requirement-form-a) sed -i '/^ *form_a=/s/6\.2\.6/6.2.7/' "${altered}/.github/workflows/release.yaml" ;;
    requirement-form-b) sed -i '/^ *form_b=/s/6\.1\.9\]/6.1.8]/' "${altered}/.github/workflows/release.yaml" ;;
    requirement-normalizer) sed -i "s| -e 's/^ //'||" "${altered}/.github/workflows/release.yaml" ;;
    requirement-clauses) sed -i 's|split(\$0, parts, / and /)|split($0, parts, / or /)|' "${altered}/.github/workflows/release.yaml" ;;
    unmeasured-tool) sed -i 's/bin_tools="security codesign openssl plutil shasum xcrun ditto hdiutil tar"/bin_tools="security codesign openssl plutil shasum xcrun ditto tar"/' "${altered}/.github/workflows/release-build.yaml" ;;
    unmeasured-tar) sed -i 's/xcrun ditto hdiutil tar"/xcrun ditto hdiutil"/' "${altered}/.github/workflows/release-build.yaml" ;;
    unmeasured-literal-tool) sed -i '/check_hash "unsigned\//a\          /usr/bin/stat -f %z x' "${altered}/.github/workflows/release.yaml" ;;
    unmeasured-literal-xcrun-tool)
      sed -i 's|"\$SYSTEM_BIN/xcrun" stapler|/usr/bin/xcrun stapler|' "${altered}/.github/workflows/release.yaml" "${altered}/.github/scripts/tests/test-signed-dmg.sh"
      sed -i 's/for tool in notarytool stapler; do/for tool in notarytool; do/' "${altered}/.github/workflows/release-build.yaml"
      ;;
  esac
  if node "${here}/check-macos-app-jobs.mjs" "$altered" >/dev/null 2>&1; then
    echo "FAIL the macOS app job checks accept an altered copy: ${check}" >&2
    exit 1
  fi
  echo "ok   the macOS app job checks refuse an altered copy: ${check}"
done

node "${here}/extract-job-scripts.mjs" "$workflow" sign-macos "${work}/scripts"
steps="${work}/scripts/steps.json"
# the run steps, read once: marker, script, condition and the env pairs of each.
step_markers=()
step_scripts=()
step_conditions=()
step_envs=()
while IFS=$'\t' read -r marker script condition pairs; do
  step_markers+=("$marker")
  step_scripts+=("$script")
  step_conditions+=("$condition")
  step_envs+=("$pairs")
done < <(jq -r '.[] | select(.kind == "run") | [.marker, .script, (.if // "-"), (.env | to_entries | map("\(.key)=\(.value)") | join("|"))] | @tsv' "$steps")

# the fake secrets. none may appear in the job's output.
p8_one="P8LINEONE-0f3a9c51d2"
p8_two="P8LINETWO-77be41aa90"
# the one base64 in the suite. the stand-in openssl decodes with it by this path, so
# a sign-macos script that calls a bare base64 finds none on the base PATH.
decode_base64="$(command -v base64)"
secret_application="$(printf 'application p12 bytes' | base64 | tr -d '\n')"
password="p12-password-4f81c2"
key_id="KEYID-9d3b71e0"
issuer="ISSUER-5e7a2c44-b1d0"

# a PATH with the base utilities and nothing else. sleep returns at once, so the
# hdiutil retries do not wait.
mkdir -p "${work}/base"
for tool in bash env awk sed tr cat rm mkdir cp mv chmod ln mktemp find sort grep wc head tail cut date stat dirname basename readlink tee sha256sum; do
  ln -s "$(command -v "$tool")" "${work}/base/${tool}"
done
printf '#!/bin/sh\nexit 0\n' >"${work}/base/sleep"
chmod +x "${work}/base/sleep"

# one stand-in answers to every tool's name. what it reports comes from the
# `scenario` file of the case.
cat >"${work}/standin" <<'STANDIN'
#!/usr/bin/env bash
set -euo pipefail
tool="$(basename "$0")"

# scn <key> <default>: the last `key=value` line of the scenario.
scn() {
  local key value="" found
  while IFS='=' read -r key found; do
    if [[ "$key" == "$1" ]]; then value="$found"; fi
  done <"$SCENARIO"
  if [[ -z "$value" ]]; then echo "$2"; else echo "$value"; fi
}

count=0
if [[ -e "${RECORD}.count" ]]; then read -r count <"${RECORD}.count"; fi
count=$((count + 1))
echo "$count" >"${RECORD}.count"
echo "${count} ${STANDIN_STEP} ${tool} $*" >>"$RECORD"
if [[ "$(scn fail_at 0)" == "$count" ]]; then
  echo "stand-in: injected failure of call ${count}" >&2
  exit 1
fi

masked() {
  grep -qxF "::add-mask::$1" "$OUT" || {
    echo "UNMASKED $1" >>"${RECORD}.problems"
    echo "stand-in: a value was used before it was masked" >&2
    exit 97
  }
}
# file_mode <path>: the permission bits, with GNU or BSD stat.
file_mode() {
  stat -c %a "$1" 2>/dev/null || stat -f %Lp "$1"
}
mode_is_600() {
  [[ "$(file_mode "$1")" == 600 ]] || {
    echo "MODE $1 $(file_mode "$1")" >>"${RECORD}.problems"
    echo "stand-in: $1 does not have mode 0600" >&2
    exit 96
  }
}

# identity_hash <letter> <number>: a 40-digit hex hash for the identity.
identity_hash() {
  local hash=""
  while [[ ${#hash} -lt 40 ]]; do hash="${hash}${1}${2}"; done
  echo "${hash:0:40}"
}

case "$tool" in
  shasum)
    shift 2
    sha256sum "$@"
    ;;
  security)
    command="$1"
    shift
    case "$command" in
      create-keychain | unlock-keychain)
        masked "$2"
        [[ "$command" == unlock-keychain ]] || : >"$3"
        ;;
      set-key-partition-list)
        masked "$4"
        ;;
      import)
        [[ -e "$1" ]] || exit 95
        [[ -e "$3" ]] || exit 94
        case "$1" in
          *.p12)
            mode_is_600 "$1"
            [[ "$(cat "$1")" == "$(scn p12_content 'unset')" ]] || exit 93
            [[ "$7" == "$(scn p12_password 'unset')" ]] || exit 92
            ;;
        esac
        ;;
      find-identity)
        # find-identity prints "Matching identities" (every identity) and then
        # "Valid identities only" (those not marked invalid, numbered again); with
        # -v it prints only the valid ones, without the headers (assumed; no runner
        # log has shown it yet). the scenario's `invalid` is `application` (every
        # Application identity is invalid) or `duplicate` (the second Application
        # identity is).
        listing() {
          local n=0 i
          for ((i = 1; i <= $(scn application_count 1); i++)); do
            if [[ "$1" == valid ]]; then
              case "$(scn invalid none)/${i}" in
                application/* | duplicate/2) continue ;;
              esac
            fi
            n=$((n + 1))
            printf '  %d) %s "Developer ID Application: Test Maintainer (%s)"\n' "$n" "$(identity_hash A "$i")" "$(scn application_team ABCDE12345)"
          done
          printf '  %d) %s "Apple Development: someone (ZZZZZZZZZZ)"\n' "$((n + 1))" "$(identity_hash C 1)"
          if [[ "$1" == valid ]]; then echo "     $((n + 1)) valid identities found"; else echo "     $((n + 1)) identities found"; fi
        }
        if [[ "$1" == -v ]]; then
          listing valid
        else
          printf '\nPolicy: X.509 Basic\n  Matching identities\n'
          listing all
          printf '\n  Valid identities only\n'
          listing valid
        fi
        ;;
      find-certificate)
        # find-certificate -a -Z -c <name> -p <keychain>: the SHA-1 hash and the
        # PEM of each certificate whose name holds <name>. the scenario's
        # `certificates` is `one` (the identity's own certificate, the default),
        # `other` (a certificate of another hash) or `two` (the identity's and a
        # second one).
        [[ "$1 $2 $3 $5" == "-a -Z -c -p" ]] || exit 89
        certificate() {
          printf 'SHA-1 hash: %s\n-----BEGIN CERTIFICATE-----\nFAKE Application\n-----END CERTIFICATE-----\n' "$1"
        }
        case "$(scn certificates one)" in
          one) certificate "$(identity_hash A 1)" ;;
          other) certificate "$(identity_hash D 1)" ;;
          two)
            certificate "$(identity_hash A 1)"
            certificate "$(identity_hash D 1)"
            ;;
        esac
        ;;
      delete-keychain)
        if [[ "$(scn delete_fails 0)" == 1 ]]; then exit 1; fi
        rm -f "$1"
        ;;
      *) ;;
    esac
    ;;
  openssl)
    case "$1" in
      enc)
        [[ "$*" == "enc -base64 -d -A" ]] || exit 91
        encoded="$(cat)"
        [[ "$encoded" != *$'\n'* && "$encoded" != *$'\r'* ]] || exit 91
        printf '%s' "$encoded" | "$DECODE_BASE64" --decode
        ;;
      rand) echo "$KEYCHAIN_PASSWORD" ;;
      x509)
        team_of="$(scn application_team ABCDE12345)"
        days="$(scn application_days 400)"
        if [[ "$*" == *-checkend* ]]; then
          seconds="${*: -1}"
          if ((seconds >= days * 86400)); then
            echo "Certificate will expire"
            exit 1
          fi
        else
          echo "subject=UID=${team_of},CN=Developer ID Application: Test Maintainer (${team_of}),OU=${team_of},O=Test Maintainer,C=US"
          echo "notAfter=Nov  3 12:00:00 2027 GMT"
        fi
        ;;
    esac
    ;;
  ditto)
    if [[ "$1" == -x ]]; then
      # ditto -x -k <archive> <directory>: lays out the app the scenario's
      # `layout` names.
      [[ "$2" == -k && -f "$3" ]] || exit 88
      contents="$4/Marshal.app/Contents"
      mkdir -p "${contents}/MacOS"
      printf 'marshal-app binary\n' >"${contents}/MacOS/marshal-app"
      printf '{"CFBundleIdentifier": "%s", "CFBundleShortVersionString": "%s"}\n' \
        "$(scn app_identifier app.axross.marshal)" "$(scn app_version "$VERSION_OF_APP")" >"${contents}/Info.plist"
      case "$(scn layout good)" in
        good) ;;
        extra-entry) printf 'readme\n' >"$4/README" ;;
        extra-executable) printf 'helper\n' >"${contents}/MacOS/fake-docker" ;;
        *) mkdir -p "${contents}/$(scn layout good)" ;;
      esac
    else
      # ditto <source> <destination>: a copy.
      [[ -d "$1" ]] || exit 88
      cp -R "$1" "$2"
    fi
    ;;
  plutil)
    # plutil -extract <key> raw -o - <file>
    key="$2"
    file="${*: -1}"
    value="$(sed -n "s/.*\"${key}\" *: *\"\([^\"]*\)\".*/\1/p" "$file" 2>/dev/null | head -n 1)"
    [[ -n "$value" ]] || exit 1
    echo "$value"
    ;;
  codesign)
    target="${*: -1}"
    if [[ "$1" == --force ]]; then
      if [[ -d "$target" ]]; then
        echo "# signed" >>"${target}/Contents/MacOS/marshal-app"
      else
        [[ -f "$target" ]] || exit 91
        echo "# signed" >>"$target"
      fi
    fi
    if [[ "$1" == --display ]]; then
      echo "Executable=${target}/Contents/MacOS/marshal-app" >&2
      case "$(scn requirement A)" in
        A) echo "designated => identifier \"app.axross.marshal\" and anchor apple generic and certificate leaf[subject.OU] = ABCDE12345 and certificate 1[field.1.2.840.113635.100.6.2.6] /* exists */ and certificate leaf[field.1.2.840.113635.100.6.1.13] /* exists */" ;;
        B) echo "designated => anchor apple generic and identifier \"app.axross.marshal\" and (certificate leaf[field.1.2.840.113635.100.6.1.9] /* exists */ or certificate 1[field.1.2.840.113635.100.6.2.6] /* exists */ and certificate leaf[field.1.2.840.113635.100.6.1.13] /* exists */ and certificate leaf[subject.OU] = \"ABCDE12345\")" ;;
        other-team) echo "designated => anchor apple generic and identifier \"app.axross.marshal\" and certificate 1[field.1.2.840.113635.100.6.2.6] /* exists */ and certificate leaf[field.1.2.840.113635.100.6.1.13] /* exists */ and certificate leaf[subject.OU] = ZZZZZ99999" ;;
        ad-hoc) echo "designated => cdhash H\"0123456789abcdef0123456789abcdef01234567\"" ;;
        none) ;;
      esac
    fi
    ;;
  tar)
    # tar --no-mac-metadata --no-xattrs -czf <archive> -C <folder> Marshal.app, with
    # COPYFILE_DISABLE=1: writes an archive that holds the app's executable as it is
    # when the tar runs, so the test can tell whether the app was signed first.
    [[ "$*" == "--no-mac-metadata --no-xattrs -czf ${4} -C ${6} Marshal.app" ]] || exit 85
    [[ "${COPYFILE_DISABLE:-}" == 1 ]] || exit 84
    [[ -f "${6}/Marshal.app/Contents/MacOS/marshal-app" ]] || exit 83
    {
      echo "update archive of ${6}/Marshal.app"
      cat "${6}/Marshal.app/Contents/MacOS/marshal-app"
    } >"$4"
    ;;
  hdiutil)
    # hdiutil create ... -srcfolder <stage> ... <image>: fails the scenario's
    # `hdiutil_failures` times first.
    failed=0
    if [[ -e "${RECORD}.hdiutil" ]]; then read -r failed <"${RECORD}.hdiutil"; fi
    if ((failed < $(scn hdiutil_failures 0))); then
      echo "$((failed + 1))" >"${RECORD}.hdiutil"
      echo "hdiutil: create failed - Resource busy" >&2
      exit 1
    fi
    stage=""
    previous=""
    for argument in "$@"; do
      [[ "$previous" == -srcfolder ]] && stage="$argument"
      previous="$argument"
    done
    grep -q '^# signed$' "${stage}/Marshal.app/Contents/MacOS/marshal-app" || exit 90
    [[ "$(readlink "${stage}/Applications")" == /Applications ]] || exit 87
    echo "a disk image" >"${*: -1}"
    ;;
  xcrun)
    case "$1" in
      --find)
        [[ "$(scn xcrun_missing none)" != "$2" ]] || exit 1
        echo "/stand-in/xcrun/$2"
        ;;
      notarytool)
        key=""
        previous=""
        for argument in "$@"; do
          [[ "$previous" == --key ]] && key="$argument"
          previous="$argument"
        done
        mode_is_600 "$key"
        while IFS= read -r line; do
          [[ -z "$line" ]] || masked "$line"
        done <"$key"
        if [[ "$2" == submit ]]; then
          status="$(scn notary_status Accepted)"
          case "$status" in
            none) echo "Error: could not reach the notary service" >&2 ;;
            garbage) echo "not json at all" ;;
            noid) echo '{"message": "no id here", "status": "Accepted"}' ;;
            nostatus) echo "{\"id\": \"${SUBMISSION}\", \"message\": \"processing\"}" ;;
            *) echo "{\"id\": \"${SUBMISSION}\", \"message\": \"Processing complete\", \"name\": \"x.dmg\", \"path\": \"/x.dmg\", \"status\": \"${status}\"}" ;;
          esac
          exit "$(scn notary_exit 0)"
        fi
        if [[ "$2" == log ]]; then
          if [[ "$(scn log_fails 0)" == 1 ]]; then
            echo "Error: could not fetch the log" >&2
            exit 1
          fi
          echo "{\"jobId\": \"$3\", \"status\": \"$(scn notary_status Accepted)\"}" >"${*: -1}"
        fi
        ;;
      stapler)
        [[ "$2" == validate ]] || echo "# stapled" >>"$3"
        ;;
    esac
    ;;
esac
STANDIN
chmod +x "${work}/standin"

failures=0

# --- one run of the job ------------------------------------------------------

# the variables a case sets before run_job.
reset_case() {
  s_application_p12="$secret_application"
  s_password="$password"
  s_p8="-----BEGIN PRIVATE KEY-----
${p8_one}
${p8_two}
-----END PRIVATE KEY-----"
  s_key_id="$key_id"
  s_issuer="$issuer"
  s_team="$team"
  job_version="$version"
  job_app_sha256="$archive_sha256"
  job_dmg_sha256="$image_sha256"
  job_update_sha256="$update_sha256"
  scenario_lines=""
  missing_tools=""
  fail_after_step=""
  mutate_script=""
  mutate_expression=""
  fixture_change=""
  verify_change=""
}

# resolve <expression>: the value of a `${{ ... }}` expression of a step's env.
resolve() {
  local expression="$1" inner
  inner="${expression#\$\{\{ }"
  inner="${inner% \}\}}"
  case "$inner" in
    secrets.APPLE_APPLICATION_P12_BASE64) printf '%s' "$s_application_p12" ;;
    secrets.APPLE_P12_PASSWORD) printf '%s' "$s_password" ;;
    secrets.APPLE_NOTARY_KEY_P8) printf '%s' "$s_p8" ;;
    secrets.APPLE_NOTARY_TEAM_KEY_ID) printf '%s' "$s_key_id" ;;
    secrets.APPLE_NOTARY_ISSUER_ID) printf '%s' "$s_issuer" ;;
    vars.APPLE_TEAM_ID) printf '%s' "$s_team" ;;
    needs.plan.outputs.version) printf '%s' "$job_version" ;;
    needs.build.outputs.app_sha256) printf '%s' "$job_app_sha256" ;;
    needs.sign-macos.outputs.macos_dmg_sha256) printf '%s' "$job_dmg_sha256" ;;
    needs.sign-macos.outputs.macos_update_sha256) printf '%s' "$job_update_sha256" ;;
    *)
      echo "error: the test does not know the expression ${expression}" >&2
      exit 1
      ;;
  esac
}

# run_job <case name>: lays out the files the download step would, runs every
# run step with the environment its step declares, and leaves the case's
# directory (case_dir) holding the output (out), the record of the stand-in
# calls, and what the job ended with (job_status).
run_job() {
  case_dir="${work}/case-${1//[^a-zA-Z0-9]/-}"
  rm -rf "$case_dir"
  mkdir -p "${case_dir}/ws/unsigned" "${case_dir}/tmp" "${case_dir}/bin"
  out="${case_dir}/out"
  record="${case_dir}/record"
  : >"$out"
  : >"$record"
  # the tools. a case may remove some.
  for tool in security codesign openssl plutil shasum xcrun ditto hdiutil tar; do
    ln -s "${work}/standin" "${case_dir}/bin/${tool}"
  done
  for tool in $missing_tools; do rm -f "${case_dir}/bin/${tool}"; done
  {
    printf 'p12_content=application p12 bytes\n'
    printf 'p12_password=%s\n' "$password"
    printf '%s\n' "$scenario_lines"
  } >"${case_dir}/scenario"

  # the files of marshal-macos-app.
  local unsigned="${case_dir}/ws/unsigned"
  printf '%s\n' "$archive_content" >"${unsigned}/${archive}"
  printf 'unsigned disk image\n' >"${unsigned}/${image}"
  case "$fixture_change" in
    "") ;;
    extra-file) printf 'helper\n' >"${unsigned}/fake-docker" ;;
    missing-dmg) rm "${unsigned}/${image}" ;;
    other-version) mv "${unsigned}/${archive}" "${unsigned}/marshal-9.9.9-macos-arm64-app.zip" ;;
    changed-archive) printf 'changed\n' >>"${unsigned}/${archive}" ;;
    symlink) rm "${unsigned}/${archive}" && ln -s "${unsigned}/${image}" "${unsigned}/${archive}" ;;
    *)
      echo "error: unknown fixture change ${fixture_change}" >&2
      exit 1
      ;;
  esac

  # the scripts, with a mutation if the case asks for one.
  cp -r "${work}/scripts" "${case_dir}/scripts"
  if [[ -n "$mutate_script" ]]; then
    sed -e "$mutate_expression" "${case_dir}/scripts/${mutate_script}" >"${case_dir}/mutated"
    mv "${case_dir}/mutated" "${case_dir}/scripts/${mutate_script}"
  fi

  : >"${case_dir}/github_env"
  : >"${case_dir}/github_output"
  job_status=pass
  local index condition marker script step_failed env_args line pair key value resolved
  for index in "${!step_markers[@]}"; do
    marker="${step_markers[$index]}"
    script="${case_dir}/scripts/${step_scripts[$index]}"
    condition="${step_conditions[$index]}"
    if [[ "$job_status" == fail && "$condition" != "always()" ]]; then
      continue
    fi
    env_args=(
      "PATH=${work}/base" "HOME=${case_dir}/home" "RUNNER_TEMP=${case_dir}/tmp"
      "GITHUB_ENV=${case_dir}/github_env" "GITHUB_OUTPUT=${case_dir}/github_output"
      "SYSTEM_BIN=${case_dir}/bin" "SYSTEM_SBIN=${case_dir}/sbin"
      "SCENARIO=${case_dir}/scenario" "RECORD=${record}" "OUT=${out}"
      "STANDIN_STEP=${marker}" "KEYCHAIN_PASSWORD=${keychain_password}" "SUBMISSION=${submission}"
      "VERSION_OF_APP=${version}" "DECODE_BASE64=${decode_base64}"
    )
    while IFS= read -r line; do
      [[ -n "$line" ]] && env_args+=("$line")
    done <"${case_dir}/github_env"
    # the pairs are KEY=${{ expression }}, separated by |.
    while IFS= read -r pair; do
      [[ -n "$pair" ]] || continue
      key="${pair%%=*}"
      value="${pair#*=}"
      # the trailing x keeps a value that ends in a newline whole.
      resolved="$(
        resolve "$value"
        printf x
      )"
      resolved="${resolved%x}"
      env_args+=("${key}=${resolved}")
    done < <(tr '|' '\n' <<<"${step_envs[$index]}")
    echo "== ${marker} ==" >>"$out"
    step_failed=0
    (cd "${case_dir}/ws" && env -i "${env_args[@]}" "${work}/base/bash" --noprofile --norc -eo pipefail "$script") >>"$out" 2>&1 || step_failed=1
    if [[ "$fail_after_step" == "$marker" ]]; then
      echo "stand-in: the step ${marker} is made to fail" >>"$out"
      step_failed=1
    fi
    [[ $step_failed -eq 0 ]] || job_status=fail
  done
}

# job_output: the job's output without the ::add-mask:: commands, which the runner
# consumes and does not print.
job_output() {
  grep -v '^::add-mask::' "$out" >"${case_dir}/visible" || true
}

# --- the checks every run gets -----------------------------------------------

check_clean_and_quiet() {
  local problem="" leftovers value
  job_output
  leftovers="$(find "${case_dir}/tmp" -mindepth 1 \( -name '*.keychain*' -o -name '*.p12' -o -name '*.p8' -o -name 'marshal-signing*' \) 2>/dev/null | tr '\n' ' ')"
  if [[ -n "$leftovers" ]]; then
    problem="the clean-up left ${leftovers}"
  fi
  for value in "$secret_application" "$password" "$p8_one" "$p8_two" "$key_id" "$issuer" "$keychain_password" "BEGIN PRIVATE KEY"; do
    if grep -q -F -e "$value" "${case_dir}/visible"; then
      problem="${problem:+${problem}; }the output holds a secret: ${value:0:12}..."
    fi
  done
  if [[ -s "${record}.problems" ]]; then
    problem="${problem:+${problem}; }the stand-ins saw: $(tr '\n' ' ' <"${record}.problems")"
  fi
  echo "$problem"
}

failed_case() {
  echo "FAIL $1: $2" >&2
  echo "---- output" >&2
  tail -n 25 "$out" >&2
  failures=$((failures + 1))
}

# run_case <name> <pass|fail> <text the output must hold> <security: none|some> [<extra check function>]
# sets up the case with the variables of reset_case, which the caller changed first.
run_case() {
  local name="$1" want="$2" text="$3" security="$4" extra="${5:-}" problem
  run_job "$name"
  problem="$(check_clean_and_quiet)"
  if [[ "$job_status" != "$want" ]]; then
    problem="the job ended with ${job_status}, expected ${want}"
  elif [[ -n "$text" ]] && ! grep -q -F -e "$text" "${case_dir}/visible"; then
    problem="the output does not hold '${text}'"
  elif [[ "$security" == none ]] && grep -q ' security ' "$record"; then
    problem="security was called before the refusal: $(grep ' security ' "$record" | head -n 1)"
  elif [[ -n "$extra" && -z "$problem" ]]; then
    problem="$("$extra")"
  fi
  if [[ -n "$problem" ]]; then
    failed_case "$name" "$problem"
  else
    echo "ok   ${name}"
  fi
}

# --- extra checks ------------------------------------------------------------

# line_of <pattern>: the number of the first record line that holds the fixed text.
line_of() {
  grep -n -F -e "$1" "$record" | head -n 1 | cut -d: -f1
}

# deep_in_record: whether any recorded codesign call carries --deep, wherever
# in its arguments, since the expected calls are matched as substrings.
deep_in_record() {
  grep -q -E ' codesign .*--deep' "$record"
}

check_no_deep() {
  ! deep_in_record || echo "a codesign call carries --deep: $(grep -E ' codesign .*--deep' "$record" | head -n 1)"
}

# check_deep_seen: the check above finds a --deep among the flags.
check_deep_seen() {
  deep_in_record || echo "an appended --deep passed unseen"
}

check_flags() {
  local keychain="${case_dir}/tmp/marshal-signing.keychain-db" dir="${case_dir}/tmp/marshal-signing" stage="${case_dir}/tmp/marshal-dmg" expected sign_app build sign_image submit staple validate hash_image
  for expected in \
    "security create-keychain -p ${keychain_password} ${keychain}" \
    "security unlock-keychain -p ${keychain_password} ${keychain}" \
    "security import ${dir}/DeveloperIDG2CA.cer -k ${keychain} -t cert" \
    "security import ${dir}/application.p12 -k ${keychain} -f pkcs12 -P ${password} -T ${case_dir}/bin/codesign" \
    "security set-key-partition-list -S apple-tool:,apple: -k ${keychain_password} ${keychain}" \
    "security find-identity ${keychain}" \
    "security find-identity -v ${keychain}" \
    "security find-certificate -a -Z -c ${application_name} -p ${keychain}" \
    "ditto -x -k unsigned/${archive} app" \
    "codesign --force --sign ${application_identity} --keychain ${keychain} --options runtime --timestamp --identifier ${identifier} app/Marshal.app" \
    "codesign --verify --strict --verbose=2 app/Marshal.app" \
    "codesign --display --requirements - app/Marshal.app" \
    "ditto app/Marshal.app ${stage}/Marshal.app" \
    "hdiutil create -volname Marshal -srcfolder ${stage} -format UDZO -ov signed/${image}" \
    "codesign --force --sign ${application_identity} --keychain ${keychain} --timestamp --identifier ${identifier}.dmg signed/${image}" \
    "codesign --verify --strict --verbose=2 signed/${image}" \
    "xcrun notarytool submit signed/${image} --key ${dir}/AuthKey.p8 --key-id ${key_id} --issuer ${issuer} --wait --timeout 30m --output-format json" \
    "xcrun notarytool log ${submission} --key ${dir}/AuthKey.p8 --key-id ${key_id} --issuer ${issuer} ${case_dir}/tmp/marshal-notary/notary-log.json" \
    "xcrun stapler staple signed/${image}" \
    "xcrun stapler validate signed/${image}" \
    "shasum -a 256 signed/${image}" \
    "tar --no-mac-metadata --no-xattrs -czf update/${update_archive} -C app Marshal.app" \
    "shasum -a 256 update/${update_archive}" \
    "xcrun --find notarytool" \
    "xcrun --find stapler"; do
    if ! grep -q -F -e "$expected" "$record"; then
      echo "the record has no call '${expected}'"
      return
    fi
  done
  expected="$(check_no_deep)"
  if [[ -n "$expected" ]]; then
    echo "$expected"
    return
  fi
  if grep -q -E ' (pkgbuild|pkgutil|productsign) |Installer' "$record"; then
    echo "the job calls a package tool or names an Installer identity: $(grep -E ' (pkgbuild|pkgutil|productsign) |Installer' "$record" | head -n 1)"
    return
  fi
  sign_app="$(line_of "codesign --force --sign ${application_identity} --keychain ${keychain} --options runtime")"
  build="$(line_of " hdiutil create ")"
  sign_image="$(line_of "--identifier ${identifier}.dmg")"
  submit="$(line_of "notarytool submit")"
  staple="$(line_of "stapler staple")"
  validate="$(line_of "stapler validate")"
  hash_image="$(line_of "shasum -a 256 signed/${image}")"
  pack="$(line_of " tar ")"
  if ! ((sign_app < build && build < sign_image && sign_image < submit && submit < staple && staple < validate)); then
    echo "the tools ran in the wrong order: sign the app ${sign_app}, build the image ${build}, sign the image ${sign_image}, submit ${submit}, staple ${staple}, validate ${validate}"
  elif ! ((sign_app < pack && validate < pack && hash_image < pack)); then
    echo "the update archive was packed before the app was signed, or before the disk image was stapled and hashed: sign the app ${sign_app}, validate ${validate}, hash the image ${hash_image}, pack ${pack}"
  elif [[ "$(grep -c ' tar ' "$record")" -ne 1 ]]; then
    echo "tar ran $(grep -c ' tar ' "$record") times, not once"
  fi
}

# check_identities_logged: the identities step logs the two-section listing and
# then, after its label line, the -v listing.
check_identities_logged() {
  local label="valid identities (find-identity -v):" expected actual
  expected="$(printf '%s\n  1) %s "%s"\n  2) %s "Apple Development: someone (ZZZZZZZZZZ)"\n     2 valid identities found' "$label" "$application_identity" "$application_name" "$development_identity")"
  actual="$(grep -x -A3 -F -e "$label" "${case_dir}/visible" || true)"
  [[ "$actual" == "$expected" ]] || echo "the log does not hold the -v listing after '${label}': ${actual}"
  grep -q -x '  Matching identities' "${case_dir}/visible" && grep -q -x '  Valid identities only' "${case_dir}/visible" || echo "the log does not hold the two-section listing"
}

check_default_run() {
  local problem
  problem="$(check_flags)"
  if [[ -n "$problem" ]]; then
    echo "$problem"
    return
  fi
  check_identities_logged
}

check_outputs() {
  local image_hash packed_hash
  image_hash="$(sha256sum "${case_dir}/ws/signed/${image}" | cut -d' ' -f1)"
  packed_hash="$(sha256sum "${case_dir}/ws/update/${update_archive}" | cut -d' ' -f1)"
  for expected in "dmg_sha256=${image_hash}" "update_sha256=${packed_hash}" "team_id=${team}" "submission_id=${submission}"; do
    grep -qxF "$expected" "${case_dir}/github_output" || {
      echo "the job outputs lack ${expected}"
      return
    }
  done
  grep -q '^# stapled$' "${case_dir}/ws/signed/${image}" || echo "the disk image hash was taken before stapling"
  grep -q '^# signed$' "${case_dir}/ws/signed/${image}" || echo "the disk image was not signed"
  [[ "$(find "${case_dir}/ws/signed" -mindepth 1 | wc -l | tr -d ' ')" -eq 1 ]] || echo "the signed directory holds other files than the disk image"
  [[ "$(find "${case_dir}/ws/update" -mindepth 1 | wc -l | tr -d ' ')" -eq 1 ]] || echo "the update directory holds other files than the update archive"
  grep -q '^# signed$' "${case_dir}/ws/update/${update_archive}" || echo "the update archive was packed from an app that was not signed"
  [[ -s "${case_dir}/tmp/marshal-notary/notary-log.json" ]] || echo "the notary log is not where the upload step reads it"
}

# the upload step reads the directory the script writes the log to.
check_upload_path() {
  local upload path
  upload="$(jq -c '.[] | select(.kind == "uses" and .with.name == "notary-log-macos")' "$steps")"
  path="$(jq -r '.with.path' <<<"$upload")"
  # shellcheck disable=SC2016 # the expression is compared as text.
  if [[ "$path" != '${{ runner.temp }}/marshal-notary' ]]; then
    echo "the notary log upload reads ${path}, not the directory the script writes to"
  fi
  if [[ "$(jq -r '.if' <<<"$upload")" != "always()" || "$(jq -r '.with["if-no-files-found"]' <<<"$upload")" != ignore ]]; then
    echo "the notary log upload does not run after a failure, or fails when there is no log"
  fi
}

check_log_kept() {
  [[ -s "${case_dir}/tmp/marshal-notary/notary-log.json" ]] || echo "no notary log is kept although a submission ID exists"
}

check_no_log() {
  [[ ! -e "${case_dir}/tmp/marshal-notary/notary-log.json" ]] || echo "a notary log exists although there is no submission ID"
}

check_warning() {
  grep -q '^::warning::' "$out" || echo "no warning about an expiry within 90 days"
}

check_no_warning() {
  ! grep -q '^::warning::the Developer ID' "$out" || echo "a warning for a certificate that expires in more than 90 days"
}

# check_two_retries: hdiutil create ran three times, two failures and a pass.
check_two_retries() {
  local calls
  calls="$(grep -c ' hdiutil create ' "$record" || true)"
  [[ "$calls" -eq 3 ]] || echo "hdiutil create ran ${calls} times, not 3"
}

check_not_signed() {
  ! grep -q -F -e "--identifier ${identifier}.dmg" "$record" || echo "the disk image was signed after hdiutil create failed"
}

# --- the cases ---------------------------------------------------------------

reset_case
run_case "a passing run" pass "Deleted the keychain, the certificate files and the key file." some check_default_run
reset_case
s_application_p12="${secret_application:0:8}"$'\n'"${secret_application:8}"
run_case "a passing run with an LF-wrapped P12 secret" pass "Imported the Developer ID G2 certificate and the Developer ID Application identity." some
reset_case
s_application_p12="${secret_application:0:8}"$'\r\n'"${secret_application:8}"
run_case "a passing run with a CRLF-wrapped P12 secret" pass "Imported the Developer ID G2 certificate and the Developer ID Application identity." some
reset_case
run_case "a passing run's outputs, the signed disk image and the notary log" pass "Submission ${submission} was accepted." some check_outputs
reset_case
mutate_script="05-sign.sh"
mutate_expression='s|--options runtime --timestamp|--options runtime --deep --timestamp|'
run_case "a --deep among the app's codesign flags" pass "" some check_deep_seen
reset_case
run_case "the notary log upload step reads the log's directory" pass "" some check_upload_path

echo "-- refusals before any security call --"
for name in APPLE_APPLICATION_P12_BASE64 APPLE_P12_PASSWORD APPLE_NOTARY_KEY_P8 APPLE_NOTARY_TEAM_KEY_ID APPLE_NOTARY_ISSUER_ID APPLE_TEAM_ID; do
  reset_case
  case "$name" in
    APPLE_APPLICATION_P12_BASE64) s_application_p12="" ;;
    APPLE_P12_PASSWORD) s_password="" ;;
    APPLE_NOTARY_KEY_P8) s_p8="" ;;
    APPLE_NOTARY_TEAM_KEY_ID) s_key_id="" ;;
    APPLE_NOTARY_ISSUER_ID) s_issuer="" ;;
    APPLE_TEAM_ID) s_team="" ;;
  esac
  run_case "an empty ${name}" fail "these secrets or variables are empty: ${name}" none
done
reset_case
s_team="abc"
run_case "a team ID that is not a team ID" fail "APPLE_TEAM_ID is not a 10-character team ID" none
for bad in "1.2" "1.2.3-rc.1" "01.2.3" "v1.2.3" "" "1.2.3 "; do
  reset_case
  job_version="$bad"
  run_case "the version '${bad}'" fail "is not X.Y.Z" none
done
for bad in "" "not-a-hash" "${archive_sha256}0" "$(tr 'a-f' 'A-F' <<<"$archive_sha256")"; do
  reset_case
  job_app_sha256="$bad"
  run_case "the build's app_sha256 '${bad:0:12}'" fail "is not a SHA-256" none
done
for change in extra-file missing-dmg other-version; do
  reset_case
  fixture_change="$change"
  run_case "an artifact with ${change}" fail "the downloaded files are not exactly" none
done
reset_case
fixture_change=symlink
run_case "an app archive that is a symlink" fail "is not a regular file" none
reset_case
fixture_change=changed-archive
run_case "an app archive that differs from the app job's hash" fail "not the ${archive_sha256} that the app job output" none
for tool in security codesign openssl plutil shasum xcrun ditto hdiutil tar; do
  reset_case
  missing_tools="$tool"
  run_case "a missing ${tool}" fail "${tool} is missing" none
done
for tool in notarytool stapler; do
  reset_case
  scenario_lines="xcrun_missing=${tool}"
  run_case "xcrun cannot find ${tool}" fail "xcrun cannot find ${tool}" none
done

reset_case
mutate_script="02-keychain.sh"
mutate_expression='s/^g2_sha256="f/g2_sha256="0/'
run_case "an embedded intermediate whose SHA-256 differs from the pin (the pin changed)" fail "not the pinned" none
reset_case
mutate_script="02-keychain.sh"
mutate_expression='s/^g2_base64="MIIEPj/g2_base64="MIIEPk/'
run_case "an embedded intermediate whose SHA-256 differs from the pin (the certificate changed)" fail "not the pinned" none

# the secret and the pinned certificate decode with the openssl the app job measures.
# a bare base64 is not on the base PATH, so a script that calls one fails.
for decoded in DeveloperIDG2CA.cer application.p12; do
  reset_case
  mutate_script="02-keychain.sh"
  # shellcheck disable=SC2016 # the text the sed edit finds is literal, not an expansion.
  mutate_expression='/'"${decoded}"'"$/s|"$SYSTEM_BIN/openssl" enc -base64 -d -A|base64 --decode|'
  run_case "a script that decodes ${decoded%%.*} with a bare base64" fail "base64: command not found" some
done

echo "-- refusals after the keychain exists --"
reset_case
s_application_p12=$'\n'
run_case "an Application secret that decodes to nothing" fail "application.p12 is empty after decoding its secret" some
for scenario in "application_count=0:holds 0 Developer ID Application identities" "application_count=2:holds 2 Developer ID Application identities"; do
  reset_case
  scenario_lines="${scenario%%:*}"
  run_case "${scenario%%:*}" fail "${scenario#*:}" some
done
reset_case
scenario_lines="invalid=application"
run_case "an Application identity that is not valid in the keychain" fail "is not valid in this keychain" some
reset_case
scenario_lines=$'application_count=2\ninvalid=duplicate'
run_case "a valid Application identity with an invalid duplicate" fail "holds 2 Developer ID Application identities" some
reset_case
scenario_lines="application_team=ZZZZZ99999"
run_case "an Application certificate of another team" fail "Developer ID Application certificate names team 'ZZZZZ99999'" some
reset_case
scenario_lines="certificates=two"
run_case "a second Application certificate of the same name" fail "holds 2 certificates named '${application_name}', not exactly one" some
reset_case
scenario_lines="certificates=other"
run_case "an Application certificate that does not have the identity's hash" fail "does not have the SHA-1 hash ${application_identity} of the Developer ID Application identity" some
reset_case
scenario_lines="application_days=-5"
run_case "an expired Application certificate" fail "Application certificate expired on" some
reset_case
scenario_lines="application_days=30"
run_case "an Application certificate that expires within 90 days" pass "expires on Nov  3 12:00:00 2027 GMT, within 90 days" some check_warning
reset_case
scenario_lines="application_days=89"
run_case "an Application certificate that expires in 89 days" pass "within 90 days" some check_warning
reset_case
scenario_lines="application_days=91"
run_case "an Application certificate that expires in 91 days" pass "" some check_no_warning

echo "-- the app and its signature --"
reset_case
scenario_lines="layout=extra-entry"
run_case "an archive with more than Marshal.app" fail "not only Marshal.app" some
reset_case
scenario_lines="layout=extra-executable"
run_case "an app with a second executable" fail "Contents/MacOS holds" some
for nested in Frameworks PlugIns Helpers XPCServices Library; do
  reset_case
  scenario_lines="layout=${nested}"
  run_case "an app with Contents/${nested}" fail "the app holds Contents/${nested}, nested code" some
done
reset_case
scenario_lines="app_identifier=app.axross.other"
run_case "an app of another identifier" fail "the app's identifier is 'app.axross.other'" some
reset_case
scenario_lines="app_version=1.2.4"
run_case "an app of another version" fail "the app's version is '1.2.4', not ${version}" some
reset_case
scenario_lines="requirement=B"
run_case "a designated requirement in form B" pass "its designated requirement is form B" some
reset_case
run_case "a designated requirement in form A, its clauses in another order" pass "its designated requirement is form A" some
for requirement in other-team ad-hoc; do
  reset_case
  scenario_lines="requirement=${requirement}"
  run_case "a designated requirement that is ${requirement}" fail "is not the default one for ${identifier} and team ${team}" some
done
reset_case
scenario_lines="requirement=none"
run_case "no designated requirement" fail "codesign printed no designated requirement" some

echo "-- the disk image --"
reset_case
scenario_lines="hdiutil_failures=2"
run_case "hdiutil create that fails twice, then works" pass "trying again in 10 seconds" some check_two_retries
reset_case
scenario_lines="hdiutil_failures=3"
run_case "hdiutil create that fails three times" fail "hdiutil create failed 3 times" some check_not_signed

echo "-- notarization --"
reset_case
scenario_lines=$'notary_status=Invalid\nnotary_exit=1'
run_case "an Invalid result" fail "status 'Invalid', not Accepted" some check_log_kept
reset_case
scenario_lines=$'notary_status=In Progress\nnotary_exit=1'
run_case "a submission still in progress at the --timeout deadline" fail "status 'In Progress', not Accepted" some check_log_kept
reset_case
scenario_lines=$'notary_status=Invalid\nnotary_exit=0'
run_case "an Invalid result that exits 0" fail "status 'Invalid', not Accepted" some check_log_kept
reset_case
scenario_lines=$'notary_status=nostatus\nnotary_exit=0'
run_case "a result that exits 0 without a status" fail "status '', not Accepted" some check_log_kept
reset_case
scenario_lines=$'notary_status=none\nnotary_exit=1'
run_case "a submission that printed nothing" fail "printed no submission ID" some check_no_log
reset_case
scenario_lines=$'notary_status=garbage\nnotary_exit=0'
run_case "a submission that printed no JSON" fail "printed no submission ID" some check_no_log
reset_case
scenario_lines=$'notary_status=noid\nnotary_exit=0'
run_case "a result with a status and no submission ID" fail "printed no submission ID" some check_no_log
reset_case
scenario_lines=$'notary_status=Accepted\nnotary_exit=1'
run_case "an Accepted result with a non-zero exit" pass "although the status is Accepted" some check_log_kept
reset_case
scenario_lines="log_fails=1"
run_case "a notary log that cannot be fetched" fail "could not be fetched" some

echo "-- clean-up --"
# the number of calls a passing run makes.
reset_case
run_job "counting"
calls="$(cat "${record}.count")"
echo "a passing run makes ${calls} stand-in calls"
for ((call = 1; call <= calls; call++)); do
  reset_case
  scenario_lines="fail_at=${call}"
  run_job "failure at call ${call}"
  problem="$(check_clean_and_quiet)"
  injected="$(sed -n "${call}p" "$record" | cut -d' ' -f2)"
  call_line="$(sed -n "${call}p" "$record")"
  # a failed 90-day check is a warning, not a refusal, and hdiutil create is
  # tried again.
  if [[ "$injected" != cleanup && "$job_status" != fail && "$call_line" != *"-checkend 7776000" && "$call_line" != *" hdiutil create "* ]]; then
    problem="the job passed although call ${call} (${injected}) failed"
  fi
  if [[ -n "$problem" ]]; then
    failed_case "a failure injected at call ${call} ($(cut -d' ' -f2-4 <<<"$call_line"))" "$problem"
  fi
done
echo "ok   a failure injected at each of the ${calls} calls leaves nothing behind"
for step in check keychain identities unpack sign dmg notarize staple hash update-archive; do
  reset_case
  fail_after_step="$step"
  run_case "a failure at the end of the ${step} step" fail "the step ${step} is made to fail" some
done
reset_case
scenario_lines="delete_fails=1"
run_case "a keychain that security cannot delete" pass "security could not delete the keychain" some

# --- verify-macos's hash step --------------------------------------------------

node "${here}/extract-job-scripts.mjs" "$workflow" verify-macos "${work}/verify-scripts"
verify_steps="${work}/verify-scripts/steps.json"

# run_verify_hash <case name>: lays out the files the download steps would and runs
# the hash step with the environment its step declares and the stand-in shasum, the
# only tool it calls, behind SYSTEM_BIN. what verify_change names is the change
# made to the files; the output is left in out and the result in job_status.
run_verify_hash() {
  case_dir="${work}/case-verify-${1//[^a-zA-Z0-9]/-}"
  rm -rf "$case_dir"
  mkdir -p "${case_dir}/ws/unsigned" "${case_dir}/ws/signed" "${case_dir}/ws/update" "${case_dir}/bin"
  out="${case_dir}/out"
  record="${case_dir}/record"
  : >"$out"
  : >"$record"
  : >"${case_dir}/scenario"
  ln -s "${work}/standin" "${case_dir}/bin/shasum"
  printf '%s\n' "$archive_content" >"${case_dir}/ws/unsigned/${archive}"
  printf '%s\n' "$image_content" >"${case_dir}/ws/signed/${image}"
  printf '%s\n' "$update_content" >"${case_dir}/ws/update/${update_archive}"
  case "$verify_change" in
    "") ;;
    changed-archive) printf 'changed\n' >>"${case_dir}/ws/unsigned/${archive}" ;;
    changed-image) printf 'changed\n' >>"${case_dir}/ws/signed/${image}" ;;
    changed-update) printf 'changed\n' >>"${case_dir}/ws/update/${update_archive}" ;;
    *)
      echo "error: unknown verify change ${verify_change}" >&2
      exit 1
      ;;
  esac
  local env_args pair key resolved script
  env_args=(
    "PATH=${work}/base" "HOME=${case_dir}/home" "SYSTEM_BIN=${case_dir}/bin"
    "SCENARIO=${case_dir}/scenario" "RECORD=${record}" "OUT=${out}" "STANDIN_STEP=hash"
  )
  while IFS= read -r pair; do
    [[ -n "$pair" ]] || continue
    key="${pair%%=*}"
    resolved="$(resolve "${pair#*=}")"
    env_args+=("${key}=${resolved}")
  done < <(jq -r '.[] | select(.marker == "hash") | .env | to_entries[] | "\(.key)=\(.value)"' "$verify_steps")
  script="$(jq -r '.[] | select(.marker == "hash") | .script' "$verify_steps")"
  job_status=pass
  (cd "${case_dir}/ws" && env -i "${env_args[@]}" "${work}/base/bash" --noprofile --norc -eo pipefail "${work}/verify-scripts/${script}") >>"$out" 2>&1 || job_status=fail
}

# the stand-in hashed both files, each by its path in the job's workspace.
check_both_files_hashed() {
  local expected
  for expected in "shasum -a 256 unsigned/${archive}" "shasum -a 256 signed/${image}" "shasum -a 256 update/${update_archive}"; do
    grep -q -F -e "$expected" "$record" || {
      echo "the record has no call '${expected}'"
      return
    }
  done
}

# run_verify_case <name> <pass|fail> <text the output must hold> [<extra check function>]
run_verify_case() {
  local name="$1" want="$2" text="$3" extra="${4:-}" problem=""
  run_verify_hash "$name"
  if [[ "$job_status" != "$want" ]]; then
    problem="the step ended with ${job_status}, expected ${want}"
  elif [[ -n "$text" ]] && ! grep -q -F -e "$text" "$out"; then
    problem="the output does not hold '${text}'"
  elif [[ -n "$extra" ]]; then
    problem="$("$extra")"
  fi
  if [[ -n "$problem" ]]; then
    failed_case "$name" "$problem"
  else
    echo "ok   ${name}"
  fi
}

echo "-- verify-macos's hash step --"
markers="$(jq -r '[.[] | select(.kind == "run") | .marker] | join(" ")' "$verify_steps")"
if [[ "$markers" != "hash test" ]]; then
  failed_case "the run steps of verify-macos" "their markers are '${markers}', not 'hash test'"
else
  echo "ok   the run steps of verify-macos are the hash step and the test step"
fi
reset_case
run_verify_case "files that have the hashes of their jobs" pass "" check_both_files_hashed
reset_case
verify_change=changed-archive
run_verify_case "an app archive that differs from the app job's hash" fail "not the ${archive_sha256} that the app job output"
reset_case
verify_change=changed-image
run_verify_case "a disk image that differs from sign-macos's hash" fail "not the ${image_sha256} that sign-macos output"
reset_case
verify_change=changed-update
run_verify_case "an update archive that differs from sign-macos's hash" fail "not the ${update_sha256} that sign-macos output"

if [[ $failures -ne 0 ]]; then
  echo "${failures} sign-macos and verify-macos job case(s) failed." >&2
  exit 1
fi
echo "All sign-macos and verify-macos cases passed."
