#!/usr/bin/env bash
set -euo pipefail

installer="$(cd "$(dirname "$0")/.." && pwd)/install-gh.sh"
version="$(sed -n 's/^gh_version=//p' "$installer")"
test -n "$version"

work_dir="$(mktemp -d)"
trap 'rm -rf -- "$work_dir"' EXIT
mkdir -p "$work_dir/bin" "$work_dir/accepting-bin"

# stand-ins for the tools the installer calls; each records what it was asked
# and takes its behavior from the STAND_IN_* variables of the case.
cat > "$work_dir/bin/dpkg" <<'DPKG'
#!/usr/bin/env bash
set -euo pipefail
case "$1" in
  --print-architecture) echo "$STAND_IN_ARCHITECTURE" ;;
  -i)
    echo "dpkg $*" >> "$STAND_IN_LOG/calls"
    { echo gh; [[ -z "${STAND_IN_EXTRA_PACKAGE:-}" ]] || echo "$STAND_IN_EXTRA_PACKAGE"; } >> "$STAND_IN_PACKAGES"
    ;;
  *) echo "unexpected dpkg call: $*" >&2; exit 99 ;;
esac
DPKG
cat > "$work_dir/bin/dpkg-query" <<'DPKG_QUERY'
#!/usr/bin/env bash
set -euo pipefail
case "$*" in
  '--show --showformat=${db:Status-Status} git')
    if [[ -z "${STAND_IN_NO_GIT:-}" ]]; then printf installed; else exit 1; fi
    ;;
  '--show --showformat=${Package}\n') cat "$STAND_IN_PACKAGES" ;;
  *) echo "unexpected dpkg-query call: $*" >&2; exit 99 ;;
esac
DPKG_QUERY
cat > "$work_dir/bin/curl" <<'CURL'
#!/usr/bin/env bash
set -euo pipefail
output=
previous=
: > "$STAND_IN_LOG/curl"
for argument in "$@"; do
  if [[ "$previous" == --output ]]; then
    output="$argument"
    argument='<package>'
  fi
  printf '%s\n' "$argument" >> "$STAND_IN_LOG/curl"
  previous="$argument"
done
[[ "$STAND_IN_CURL" != fail ]] || exit 22
printf '%s\n' "$STAND_IN_PAYLOAD" > "$output"
CURL
chmod +x "$work_dir/bin/"*

export STAND_IN_PAYLOAD='stand-in package payload'
payload_sha256="$(printf '%s\n' "$STAND_IN_PAYLOAD" | sha256sum | cut -d' ' -f1)"

# runs a copy of the installer, which deletes itself on success, and leaves its
# status in $status and its output in $work_dir/output. Given an architecture,
# the copy's pinned hash for that architecture is the stand-in payload's, so the
# real sha256sum accepts the payload there and nowhere else.
run_installer() {
  rm -rf -- "$work_dir/case"
  mkdir -p "$work_dir/case/log"
  cp "$installer" "$work_dir/case/install-gh.sh"
  if [[ -n "${1:-}" ]]; then
    sed -i "s/^gh_${1}_sha256=.*/gh_${1}_sha256=$payload_sha256/" "$work_dir/case/install-gh.sh"
    grep -qx "gh_${1}_sha256=$payload_sha256" "$work_dir/case/install-gh.sh"
  fi
  printf 'git\nsudo\n' > "$work_dir/case/packages"
  status=0
  STAND_IN_LOG="$work_dir/case/log" STAND_IN_PACKAGES="$work_dir/case/packages" \
    PATH="$work_dir/bin:$PATH" bash "$work_dir/case/install-gh.sh" > "$work_dir/output" 2>&1 || status=$?
}

refused() {
  if [[ "$status" -eq 0 ]]; then
    echo "The installer succeeded: $1" >&2
    exit 1
  fi
  test ! -e "$work_dir/case/log/calls"
}

for architecture in amd64 arm64; do
  export STAND_IN_ARCHITECTURE="$architecture" STAND_IN_CURL=payload
  unset STAND_IN_NO_GIT STAND_IN_EXTRA_PACKAGE
  run_installer
  refused "a download that does not match the pinned hash was accepted on $architecture."
  grep -F FAILED "$work_dir/output"
  printf '%s\n' \
    --fail --silent --show-error --location \
    --proto '=https' --proto-redir '=https' --tlsv1.2 \
    --max-filesize 67108864 --max-time 600 --retry 3 \
    --output '<package>' \
    "https://github.com/cli/cli/releases/download/v${version}/gh_${version}_linux_${architecture}.deb" \
    > "$work_dir/expected-curl"
  diff "$work_dir/expected-curl" "$work_dir/case/log/curl"
done

export STAND_IN_ARCHITECTURE=amd64 STAND_IN_CURL=fail
run_installer
refused "a failed download was accepted."

export STAND_IN_ARCHITECTURE=armhf STAND_IN_CURL=payload
run_installer
refused "an unsupported architecture was accepted."
grep -F armhf "$work_dir/output"
test ! -e "$work_dir/case/log/curl"

export STAND_IN_ARCHITECTURE=amd64 STAND_IN_NO_GIT=1
run_installer
refused "a missing git was accepted."
grep -F git "$work_dir/output"
test ! -e "$work_dir/case/log/curl"
unset STAND_IN_NO_GIT

# a copy whose pinned hash for one architecture is the payload's accepts the
# payload on that architecture, so the package-set check is the one that stops
# the extra package, and refuses it on the other, so a swapped mapping of
# architecture to pinned hash fails here.
export STAND_IN_EXTRA_PACKAGE=libextra
for pinned in amd64 arm64; do
  for architecture in amd64 arm64; do
    export STAND_IN_ARCHITECTURE="$architecture"
    run_installer "$pinned"
    if [[ "$pinned" == "$architecture" ]]; then
      if [[ "$status" -eq 0 ]]; then
        echo "The installer succeeded although it added a package other than gh." >&2
        exit 1
      fi
      grep -F 'dpkg -i' "$work_dir/case/log/calls"
      grep -F libextra "$work_dir/output"
    else
      refused "a package matching only the $pinned hash was accepted on $architecture."
      grep -F FAILED "$work_dir/output"
    fi
  done
done

echo "GitHub CLI install refusal and download checks passed."
