#!/bin/bash

# no -e: a failing check is reported through the exit code below, and a tool
# that is missing must not abort the hook.
set -uo pipefail

PROJECT_DIR="${CLAUDE_PROJECT_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"
cd "$PROJECT_DIR" || exit 0

export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"

# resolve the default branch instead of assuming a name, so the reminder below
# works on a repository whose default is not `main`.
default_branch() {
  git symbolic-ref --quiet --short refs/remotes/origin/HEAD 2>/dev/null && return 0
  for candidate in origin/main origin/master; do
    if git rev-parse --verify -q "$candidate" >/dev/null; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

# non-blocking change-loop reminder: stopping with pushed commits ahead of the
# default branch means a change-loop run is in flight, including when the tree
# is clean and fully pushed — the push-then-stop state the `changed` gate
# below would otherwise skip. the hook cannot query GitHub for an open pull
# request, so it reminds conditionally instead of blocking, via a systemMessage.
change_in_flight() {
  local branch base upstream
  branch="$(git rev-parse --abbrev-ref HEAD 2>/dev/null || true)"
  base="$(default_branch)" || return 1
  [ -n "$branch" ] && [ "$branch" != "${base#origin/}" ] || return 1
  upstream="$(git rev-parse --abbrev-ref --symbolic-full-name '@{upstream}' 2>/dev/null || true)"
  [ -n "$upstream" ] || return 1
  # commits exist beyond the default branch, and every one of them is pushed.
  [ -n "$(git rev-list "$base"..HEAD -n 1 2>/dev/null)" ] || return 1
  [ -z "$(git rev-list "$upstream"..HEAD -n 1 2>/dev/null)" ] || return 1
  return 0
}

emit_reminder_and_exit() {
  if change_in_flight; then
    printf '%s\n' '{"systemMessage": "Reminder: pushed commits are ahead of the default branch on this branch. If no pull request with a post-push review exists for them, the change loop is incomplete — do not report this work as done."}'
  fi
  exit 0
}

command -v mise >/dev/null 2>&1 || emit_reminder_and_exit
eval "$(mise activate bash)"

changed() {
  if [ -n "$(git status --porcelain 2>/dev/null)" ]; then
    return 0
  fi
  # --verify --quiet keeps a stale upstream from printing the literal '@{upstream}'.
  local baseline
  baseline="$(git rev-parse --verify --quiet --abbrev-ref --symbolic-full-name '@{upstream}' 2>/dev/null || true)"
  [ -n "$baseline" ] || baseline="$(git symbolic-ref --short refs/remotes/origin/HEAD 2>/dev/null || true)"
  [ -n "$baseline" ] || baseline="origin/main"
  # no baseline resolves: run the check rather than skip it.
  git rev-parse --verify --quiet "$baseline^{commit}" >/dev/null || return 0
  if [ -n "$(git diff --name-only "$baseline...HEAD" 2>/dev/null)" ]; then
    return 0
  fi
  return 1
}

changed || emit_reminder_and_exit

OUTPUT="$(mktemp)"
if ! mise run check >"$OUTPUT" 2>&1; then
  {
    echo "Pre-completion checks failed (mise run check)."
    echo "Fix the errors below before completing the task:"
    echo
    tail -n 100 "$OUTPUT"
  } >&2
  rm -f "$OUTPUT"
  exit 2
fi

rm -f "$OUTPUT"
emit_reminder_and_exit
