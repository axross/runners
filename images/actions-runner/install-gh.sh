#!/usr/bin/env bash
set -euo pipefail

gh_version=2.106.0
gh_amd64_sha256=d76d387b8fe7619b9b7bfdf40883fa2b38f6e80cf773a3f4b1fcd5e8070ab346
gh_arm64_sha256=8951c515bd53f48b5b98803441d88673651beac96cebbc07a04c3311867148e5

architecture="$(dpkg --print-architecture)"
case "$architecture" in
  amd64) gh_sha256="$gh_amd64_sha256" ;;
  arm64) gh_sha256="$gh_arm64_sha256" ;;
  *)
    echo "The GitHub CLI is pinned for amd64 and arm64 only, not $architecture." >&2
    exit 1
    ;;
esac

if [[ "$(dpkg-query --show --showformat='${db:Status-Status}' git 2>/dev/null)" != installed ]]; then
  echo "The git package is not installed, and the GitHub CLI package depends on it." >&2
  exit 1
fi

work_dir="$(mktemp -d)"
trap 'rm -rf -- "$work_dir"' EXIT
package="$work_dir/gh.deb"

curl --fail --silent --show-error --location \
  --proto '=https' --proto-redir '=https' --tlsv1.2 \
  --max-filesize 67108864 --max-time 600 --retry 3 \
  --output "$package" \
  "https://github.com/cli/cli/releases/download/v${gh_version}/gh_${gh_version}_linux_${architecture}.deb"
printf '%s  %s\n' "$gh_sha256" "$package" | sha256sum --check --strict

before="$work_dir/packages-before"
after="$work_dir/packages-after"
dpkg-query --show --showformat='${Package}\n' | sort > "$before"
dpkg -i "$package"
dpkg-query --show --showformat='${Package}\n' | sort > "$after"
changes="$(comm -3 "$before" "$after" | tr -d '\t')"
if [[ "$changes" != gh ]]; then
  echo "The install must add the gh package and nothing else; the package set changed by: ${changes//$'\n'/, }" >&2
  exit 1
fi

rm -f -- "$package" "${BASH_SOURCE[0]}"

reported="$(GH_CONFIG_DIR="$work_dir/gh-config" /usr/bin/gh --version)"
case "$reported" in
  "gh version $gh_version "*) ;;
  *)
    echo "/usr/bin/gh does not report version $gh_version: $reported" >&2
    exit 1
    ;;
esac
test "$(dpkg-query --show --showformat='${Version}' gh)" = "$gh_version"
test "$(dpkg-query --search /usr/bin/gh)" = 'gh: /usr/bin/gh'
