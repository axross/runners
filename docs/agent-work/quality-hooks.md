---
type: Specification
title: Agent quality hooks
description: Determine what Amp and Claude Code check after edits and at turn end, including failure and skip conditions.
---

# Agent quality hooks

## Amp Quality Hooks

Amp loads [`.amp/plugins/quality-hooks.ts`](../../.amp/plugins/quality-hooks.ts)
as a project plugin. Its `tool.result` handler reacts only to successful tool
results for project-owned Markdown, JSON, YAML, TypeScript, JavaScript, and Rust
files reported by Amp's file-modification helper, and runs `mise run format` once
for the event, which formats the Rust files with the pinned `rustfmt`. Every
command it runs has `~/.cargo/bin` on its `PATH` beside mise's directory. The repair is best effort: a failure is recorded in the plugin log
without replacing the tool's original result.

On a successfully completed turn, the plugin's `agent.end` handler runs
`mise run lint` when changes are uncommitted or committed ahead of the available
upstream, falling back to the default remote branch resolved through `origin/HEAD`
when the current branch has no upstream, and to `origin/main` with a logged
notice when that does not resolve either. A failure starts one follow-up turn with
the tail of the lint output. A marker in that follow-up prevents the same failure
from starting an unbounded sequence of turns. Unlike [Claude Code's blocking `Stop` hook](#the-claude-code-quality-hooks), Amp's public completion result cannot reject completion
directly; the guarded follow-up gives the agent one opportunity to repair the
failure. Error and cancelled turns, and completed turns without pending changes,
do not run this check. The Amp hook runs `lint` where the Claude Code hook runs
`check`, so a link, documentation, or skills-lock failure surfaces in Amp at
`mise run check` and in CI rather than at turn end.

All quality commands share one in-process queue so concurrent lifecycle events
cannot inspect or mutate the same workspace at the same time. The plugin is an
Amp runtime entry point only: it neither reads nor invokes `.claude/` hooks. A
smoke test, [`.amp/tests/quality-hooks.test.ts`](../../.amp/tests/quality-hooks.test.ts),
runs under `mise run check:amp` with Node's built-in test runner, using stubs for
Amp's plugin API and for the command runner. Node 24 strips the plugin's
type-only import of `@ampcode/plugin`, so the package need not be installed. The
test does not show that Amp loads the plugin or calls its handlers; reload
plugins from Amp's command palette or restart Amp after changing it, and confirm
the hook runs before relying on it.

## The Claude Code Quality Hooks

Format-on-edit and check-before-stop live in
[`.claude/settings.example.json`](../../.claude/settings.example.json), beside
the SessionStart commands. They run wherever the checkout holds the copy that
Claude Code reads; [The Settings File](./session-setup.md#the-settings-file)
says where that is and how to make the copy. A session without the copy runs
neither.

The `permissions.allow` entries in the same example cover only
`mcp__claude-code-remote__subscribe_pr_activity` and
`mcp__claude-code-remote__unsubscribe_pr_activity`. They spare a permission
prompt when a Claude Code Remote session subscribes to its own pull request
under the [plan-gate confirmation](./host-permissions.md#confirming-delivery-at-the-plan-gate-in-claude-code) and unsubscribes at the
end of the watch. Claude Code's [permission precedence](https://code.claude.com/docs/en/permissions)
applies. The entries establish neither tool availability, human adoption, nor a
scoped operation grant. The example allows no scheduling tool.
[Waiting on CI and Review](./wait-for-checks.md#waiting-on-ci-and-review) describes the subscription.
[Waiting and Watching](./independent-review.md#waiting-and-watching) governs when a check-in is allowed.

A blocking `Stop` check is expensive in a way a `PostToolUse` repair is not: it
fires only after the agent believes the task is finished, so a failure there
costs a full main turn before the agent can stop again. Whether a check belongs
at `Stop` or earlier therefore turns on whether it needs an authoring decision or
is purely mechanical:

- **Formatting** is mechanical.
  [`format.sh`](../../.claude/hooks/format.sh) runs `prettier --write` on a
  Markdown, JSON, YAML, TypeScript, or JavaScript file the moment it is written
  through `Edit`, `Write`, or `MultiEdit`, and runs `cargo fmt` from `cli/` for a
  Rust file, so the `rustfmt` that `cli/rust-toolchain.toml` pins formats it. The
  Rust branch never starts a toolchain download: with no pinned toolchain it does
  nothing, and `format:check` at `Stop` catches the file. A file changed another way, such as a
  Bash heredoc or `sed -i`, is not reached and is caught by `format:check` at
  `Stop` and in CI.
- **Lint, link, documentation, and skills-lock findings** need a decision:
  which link to fix, which word to choose, which quoting to apply.
  [`check.sh`](../../.claude/hooks/check.sh) runs `mise run check` on `Stop` for
  a session that has uncommitted changes or commits ahead of its upstream, falling
  back, when there is no usable upstream, to the default branch the reminder
  resolves: `origin/HEAD`, then `origin/main`, then `origin/master`. When none
  of those resolves, it cannot tell what changed, so it runs the check.
  It blocks completion with the tail of the output when the check fails.

The hook decides from the checkout's Git state, not from what the session edited,
and it does not fetch refs. After a push that sets the upstream, the checkout is
clean and nothing is ahead of it, so the hook skips the check. The hook prints a
non-blocking reminder, through `systemMessage`, whenever it skips the check, the
check passes, or `mise` is absent, but only when the current branch is not the
default branch, has an upstream, has at least one commit beyond the default
branch, and has no unpushed commit. It prints none after a failing check. The hook cannot
query GitHub for an open pull request, so the reminder is conditional: it says
the change loop is incomplete if no pull request with a post-push review exists.
Claude Code shows the message to the human; whether the agent receives it is
unverified. The What Catches a Loop Stopped Mid-Flight section of
[Development Workflow](./change-delivery.md#what-catches-a-loop-stopped-mid-flight) states what that leaves
uncovered. [`check-hook.test.mjs`](../../.claude/tests/check-hook.test.mjs) runs
under `mise run check:claude` against a stand-in `mise`. It covers the reminder
after a skipped check, after a passing check, with `mise` absent, and with no
`origin/HEAD` where the default branch falls back to `origin/main` or
`origin/master`. It covers change detection on a clean branch with no upstream
and no `origin/HEAD`: the check does not run when nothing is beyond
`origin/master`, and it runs when no default branch resolves. It also covers the
cases where the hook prints no reminder: the default branch, a branch with no
upstream, a branch with no commits beyond the default branch, a branch with an
unpushed commit, a failing check, and no resolvable default branch.
