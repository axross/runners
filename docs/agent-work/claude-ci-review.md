---
type: Procedure
title: Request and verify the Claude CI review
description: Request one Claude CI review round and verify its workflow, reviewer output and head commit.
---

<a id="request-the-alternative-claude-ci-review"></a>

# Request and verify the Claude CI review

<a id="claude-review-from-claude-code"></a>

<a id="alternative-claude-ci-review"></a>

## Claude CI review from Claude Code

Check [the selected provider](./independent-review.md#the-post-push-review), [the standing grant](./delivery-grant.md#authorizing-delivery-operations) and the run's recorded [plan-gate confirmation](./host-permissions.md#confirming-delivery-at-the-plan-gate-in-claude-code) before posting a review trigger, confirming that the confirmation did not decline the pull request. The grant covers requesting this review, and the confirmation does not ask about it, so the run posts the trigger without asking.

A human declines the review by an explicit instruction. That instruction narrows the standing grant for that run, as [any narrower human instruction](../../.claude/skills/loop-engineering/references/run-state-and-reporting.md#scoped-operation-grants) does. The run records it in run state as a scoped limit, keeps the pull request draft and reports the post-push review gate as unmet.

The Claude CI review is the in-repository reviewer in
[`claude-review.yaml`](../../.github/workflows/claude-review.yaml), which runs on
a GitHub-hosted runner and applies [`REVIEW.md`](../../REVIEW.md) through its
system prompt. It is inert until a one-time operator setup is done, and its
silence is indistinguishable from a clean review: it needs the
[Claude GitHub App](https://github.com/apps/claude) installed and a
`CLAUDE_CODE_OAUTH_TOKEN` repository secret, both added by the maintainer. Past that setup, its
author-association gate answers repository owners, members, and collaborators,
plus the change loop's own bot identity (`claude[bot]`), and only when that
comment carries no Markdown heading anywhere in it. That heading test normally
does not exclude the reviewer's own summary, which opens with a tally line, so the
guard against the summary re-triggering it is that the reviewer never writes the
trigger phrase into a summary or comment, per [REVIEW.md](../../REVIEW.md). The action also rejects any run a bot identity starts
unless that identity is named in its own `allowed_bots` input, which
`claude-review.yaml` does for `claude[bot]`. See
[Security](../security/workflow-permissions.md#the-review-gate-admits-one-bot-identity-by-login-not-association)
for the rationale. A request from any other author, a missing operator setup,
and an unnamed bot all end without findings.

Each round follows these rules:

- **Request.** The round's request is the Claude review trigger phrase,
  `@claude review`, written in exactly one top-level pull request comment for
  that round and nowhere else. When `claude[bot]` posts it, the comment carries
  no Markdown heading and nowhere the sequence of two number signs and a space,
  because the workflow's `!contains(body, '## ')` gate skips a bot comment that
  contains it.
  Only the trigger phrase acts on a round. The workflow's prompt is fixed and is
  [never built from the comment body](../security/workflow-permissions.md#the-review-gate-admits-one-bot-identity-by-login-not-association),
  so scope, focus or questions written into the request comment never reach the
  reviewer as instructions. The reviewer can read the comment only as data,
  through `gh pr view`. A run does not use comment text to direct a round: a
  re-request uses the same trigger, and naming files in the comment covers
  nothing. The run relies on the round's coverage of every changed file, below,
  and on the gate when a round does not cover one.
- **No overlap.** The workflow's concurrency group cancels an in-flight review
  when a new request arrives on the same pull request. A run MUST NOT post a new
  request while its previous round is pending.
- **Reviewer.** The reviewer is always `claude[bot]`. It shares an identity with
  the requester only when `claude[bot]` posted the request.
- **Result.** A round's result is a `claude[bot]` comment posted after the
  request that contains the tally line [REVIEW.md](../../REVIEW.md) requires,
  together with any `claude[bot]` inline findings. The summary names neither
  commit nor round, so the tally comment and the inline findings are tied to the
  round by the Head and timing rule, below.
- **Failed rounds.** A cancelled, failed, or unfinished workflow run, a run the
  workflow's gate skipped, and inline findings with no tally summary are failed
  rounds. A workflow run without a conclusion is pending until the waiting bound
  has passed since the request, which is the job's `timeout-minutes` in
  `claude-review.yaml` plus [Loop Engineering's margin](../../.claude/skills/loop-engineering/references/post-push-review.md#waiting-bound); after that it is
  unfinished. A workflow run that concluded as a success does not by itself show
  that a review was posted.
- **Detection.** On each wake or resume, read the workflow run the request
  comment triggered and the comments posted after the request, then classify the
  round from both. That run is the `issue_comment` run created at or just after
  the request comment's timestamp, not the latest run in the repository. Runs
  that other comments start, including the reviewer's tally comment, are not the
  round's run and are ignored.
- **Gate.** A failed, silent, or unavailable round blocks the review gate, and
  no other provider substitutes for it. A request that gets no review MUST lead
  the run to confirm the operator setup and, where `claude[bot]` posted the
  request, that its identity is named in `allowed_bots`. Do not read the absence
  as approval.
- **Head and timing.** A round covers the pull request head that was current
  when its request was posted, which the run records with the round. Its inline
  findings MUST carry that head, or a head pushed while the round was pending, as
  their `original_commit_id`. A summary-only result is tied to its round by being
  posted after the round's request and before any later request. This project
  accepts a completion race for this route: a head move while a round is pending
  does not invalidate that round. A later change needs a new request only where
  Loop Engineering's
  [Start and Rounds](../../.claude/skills/loop-engineering/references/post-push-review.md#start-and-rounds),
  [Mergeability and Conflict Remediation](../../.claude/skills/loop-engineering/references/post-push-review.md#mergeability-and-conflict-remediation),
  or [Ready Gate](../../.claude/skills/loop-engineering/references/post-push-review.md#ready-gate) requires a fresh
  post-push round for it, whether it was pushed while a round was pending or
  after, and no earlier round is claimed to cover it.
- **Cap.** Every request counts against the four-round cap, including a failed
  round. After a failed round, the run may post a new request once the cause is
  addressed, and that request counts toward the cap.

Outside the installed skill copies, the
phrase `@claude review` is spelled in three places: the condition in
[`claude-review.yaml`](../../.github/workflows/claude-review.yaml), this page,
and the Claude Code override bullet in [`AGENTS.md`](../../AGENTS.md). The
reviewer loads `AGENTS.md` from the base checkout, which is why
[REVIEW.md](../../REVIEW.md) keeps its rule that the reviewer never writes the
phrase into a summary or comment.

## What a Claude CI round reads

A round reads four things:

- the pull request's title, description, comments and head commit, through
  `gh pr view`;
- the pull request's diff, through `gh pr diff`;
- the default branch's checkout, which shows files as they were before the
  pull request;
- head files, through [`read-head.sh`](../../.github/scripts/read-head.sh), which the
  workflow installs root-owned, where no tool the reviewer may run can change it. It
  prints one file, a line range, or a directory listing at the head commit the
  reviewer names. The
  [Security](../security/workflow-permissions.md#the-review-job-reads-head-files-only-through-a-fixed-command)
  page says how it is protected and where that protection stops.

There is no head-wide search, so a question across the whole head stays a long
scan of single reads or an unchecked item. The workflow runs from the default
branch, so a pull request that changes it does not change its own round.

The round runs at effort `high`, which `claude_args` sets with `--effort high`.
Without it the model's own default applies, which is `medium` for the model the
logs show. The workflow sets no `CLAUDE_CODE_EFFORT_LEVEL` at any level, because
that variable outranks the flag, and the guard fails if one appears. The logs
echo the configured `claude_args`, but not the arguments the action passes on
to the CLI or the level the CLI resolved, so a round's turns, duration and
summary are the only evidence of its effect. Whether the level and the read
procedure below make a round read every changed file is tracked on the
follow-up issue [#258](https://github.com/axross/runners/issues/258) while it is
open. An agent run that requests the first qualifying round posts its evidence
there, as that issue says.

The reviewer's instructions require it to cover the whole change before it posts.
It lists the changed files with `gh pr diff <number> --name-only`. For each
listed path that exists at the head, it runs the head reader once, with the head
commit SHA and that path as one quoted argument, before it writes a finding
about the change. It may issue several such reads in the same step, each call
taking one path, with no loop or chained command; these reads are not the
background work the prompt forbids. It never takes such a file's content from
`gh pr diff` alone. A file the diff shows as deleted has no head content, so its
removed lines in the diff are its coverage. The exception is a file the diff
marks as binary, a lockfile named `Cargo.lock`, `package-lock.json`,
`aube-lock.yaml` or `mise.lock`, and the generated
`app/notices/THIRD-PARTY-NOTICES-*.txt` files: the file's hunks in the diff are
enough. Such a file is covered, not unchecked.
`check:notices` checks the notices against `app/Cargo.lock`, and `check:app-lock`
checks that `app/Cargo.lock` and `cli/Cargo.lock` agree; for the other lockfiles
the hunks carry the whole change.

A round's report of unchecked scope sorts under
[Review Completion Evidence](../../.claude/skills/loop-engineering/references/post-push-review.md#review-completion-evidence)
as follows:

- **A head file.** Reachable when the command can read it, so a report that
  names one as unchecked is a finding about the round, not a limit of the route.
  So is a report, however worded, that a changed file or part of one that the
  command could return was left unread: the instructions ask the reviewer to say
  so as a failure of the review, and the gate treats it as it treats a returnable
  file named as unchecked, with one re-request and then a blocker. A path with a
  character outside ASCII letters, digits, `.`, `_`, `-` and `/`, or over 1,024
  characters, is refused, and a fork pull request's head may not be served; both
  are unreachable through this route, and the reviewer reports them as
  unchecked. A deleted file is not a head file, because the diff shows it.
- **An earlier round's threads.** Outside required scope, unless the assignment
  asks the reviewer to read them.
- **Material outside the repository.** Unreachable, unless a plan designates an
  out-of-tree check for it.
