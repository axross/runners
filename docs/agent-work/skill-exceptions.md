---
type: Policy
title: Skill gaps and adopted deviations
description: Identify the authority, scope, evidence and reassessment conditions for project-specific exceptions.
---

# Skill gaps and adopted deviations

## Deviations and Gaps

Two different things route here, and they resolve the same way. A **deviation**
is a collision: an installed capability requires one thing, this project
proposes or has adopted a bounded alternative. A **gap** is an installed capability being wrong,
outdated, or simply silent on a case that comes up here, or a capability the
library does not have at all. Either way the installed skill is left exactly as
it is, and the resolution is written down in this document.

That matters because an unrecorded deviation reads to the next agent, and to a
reviewer, as a plain violation of a MUST rule, and an unrecorded gap gets
rediscovered from scratch by whoever hits it next.

Agent Skill Management's
[Route the finding, not an immediate edit](../../.claude/skills/agent-skill-management/references/installed-rule-changes.md#route-the-finding-not-an-immediate-edit)
section states how to verify a suspected gap and what to do when its source
cannot be established. A real gap is resolved by one or both of two routes: an issue opened on
[`axross/skills`](https://github.com/axross/skills) when the gap generalizes
beyond this project, and a written note in the register below saying what the
capability states, what this project does instead, and how to handle the case
meanwhile. The human's go-ahead MUST be obtained before opening an upstream
issue or posting feedback on an existing one, since it is a public write beyond
this repository's delivery grant, and
the gap MUST be recorded locally in the meantime rather than leaving the finding
to depend on that issue landing.

A conflicting choice is only valid after human adoption under
[Agent Skill Management](../../.claude/skills/agent-skill-management/SKILL.md)'s
installed-rule change contract, whose
[Distinguish addition, exception, and proposal](../../.claude/skills/agent-skill-management/references/installed-rule-changes.md#distinguish-addition-exception-and-proposal)
section also covers an additive local convention and checking an exception
against the host's priority and tool restrictions. This project's register MUST retain that
contract's required exception and adoption evidence. For an entry adopted by
the maintainer's merge, GitHub records both the merge and the plan approval on
the tracking issue, as the [standing delivery grant](./delivery-grant.md#authorizing-delivery-operations) explains. The contract owns validity
and reassessment; this register owns their local record. The contract's
[Publish a third-party proposal only with permission](../../.claude/skills/agent-skill-management/references/installed-rule-changes.md#publish-a-third-party-proposal-only-with-permission)
section covers upstream publication, and its
[Route the finding, not an immediate edit](../../.claude/skills/agent-skill-management/references/installed-rule-changes.md#route-the-finding-not-an-immediate-edit)
section covers how the exposing task continues and what to report about a pending
upstream request.

## The Register

### Gap - the library has no Docker, shell, or GitHub Actions workflow skill

This repository's main artifacts are Dockerfiles, shell and PowerShell scripts,
and GitHub Actions workflows. `axross/skills` has no skill for any of them, so no
installed capability states how to write or review one. What governs them
instead:

- the pinned linters in [`mise.toml`](../../mise.toml), which enforce
  well-formedness (hadolint, shellcheck, PSScriptAnalyzer, actionlint);
- [Security](../security/index.md), which states the supply-chain and
  runner trust-boundary rules;
- the language lenses in [REVIEW.md](../../REVIEW.md), which the post-push
  reviewer applies;
- `application-security` and `code-maintainability` for the generic rules they
  already state.

A session that meets a question none of these answers takes it to the maintainer
rather than inventing a convention. **Upstream status:** not filed. The
maintainer has not yet given the go-ahead for an issue on `axross/skills`; the
completion report of any change that touches one of these surfaces names the gap
as pending.

### Gap - github-operation names no rewrite by the hosted write path

The project installation of `github-operation`, whose computed hash in
`skills-lock.json` is
`138a5a473adf9feafc7d4e6c20c1c7c372634bd0d2e0a46557f79aa43443a7e7`, has all six
of its files byte-identical to `axross/skills` at commit
`99e6407460d4e477a1a0690e40bee8f7079acbf2`, the upstream commit the lockfile
records for the refresh in #180: `SKILL.md`,
`references/body-integrity.md`, `references/channel-selection.md`,
`references/identity-and-targets.md`, `references/publication-and-recovery.md`,
and `scripts/decode-sanitized-read.mjs`. They were compared on 2026-11-27 (PST).
The upstream hash was not recomputed.

The skill requires reading back each write, comparing the exact stored fields
with the intended text, and reporting an unverified result when they cannot be
shown to match. The only write-side changes it names are `--attach`'s intended
ones, the rewrite of relative references and the appended attachments, which
Body Integrity accepts after such a write; it names none made by the hosted
write path. In Claude Code cloud sessions, the hosted write path was observed
wrapping long URLs in code spans, appending the comment footer, replacing a pull
request's attribution with that footer, and removing U+200B, so a write can be
stored differently from the text sent.

This project handles the case in the GitHub Write Fidelity in Claude Code Cloud
Sessions section of [Agent Sessions](./github-write-fidelity.md#github-write-fidelity-in-claude-code-cloud-sessions). An agent composes the
text in a local file, checks it by command before writing, and compares a stored
issue or pull request body with that file by command. It compares a comment by
command where the REST read is allowed, and otherwise checks it as MCP returns
it, a check whose result stays unverified. It corrects a difference only within
the recovery limits that section states. The installed skill is left as it is.

**Upstream status:** not filed. The maintainer has not yet given the go-ahead
for an issue on `axross/skills`, so the gap is pending and a completion report
names it.

### Gap - no skill says a comment-triggered review request carries only the trigger

When a hosted reviewer is started by a pull request comment, only the trigger
phrase reaches it as an instruction. The Claude CI workflow builds its prompt
from the pull request number and repository, never from the comment body, so
scope, focus or questions written into the request comment arrive only as data
the reviewer may read. No installed skill says so, and Code Review's scoping
assumes that the request that started a review reaches the reviewer as
instructions. The installed files concerned are:

- `.claude/skills/code-review/references/scoping.md`, in Reading Surrounding
  Context, which treats as data the comments "other than the request that started
  the review", in Default Scope, which
  keeps a review to the changed code "unless the request explicitly asks for a
  broader audit", and in When the Diff Is Empty or Unclear, which has the
  reviewer ask for a target when "no explicit target was supplied";
- `.claude/skills/loop-engineering/references/review-workflow.md`, in Post-Push
  Review Route, whose Claude Code override example has the driver post a
  dedicated comment with the trigger phrase and says nothing about what else
  such a comment can carry;
- `.claude/skills/loop-engineering/references/post-push-review.md`, in Start and
  Rounds and in Review Completion Evidence, which have the driver request and
  re-request rounds without saying whether the request can narrow or direct one.

`skills-lock.json` records both skills at `axross/skills` commit
`99e6407460d4e477a1a0690e40bee8f7079acbf2`: `code-review` with computed hash
`c1aaa35eea5a7655bc52735f61c2e2ea43067c72bb875e0bfaba1815a61fa495` and
`loop-engineering` with computed hash
`f3defaa572daf89829d686fde2b31370e6b4083c108c4070e5afa608d7b61a42`.

On 2026-11-29 (PST) the three installed files were byte-identical to `skills/`
in `axross/skills` at that commit and at its default branch head
`b59906a79a23b0c284e7ece761c0d54fd6ae4e6d`, which had not changed them.

This project handles the case in the Request rule of
[Request and verify the Claude CI review](./claude-ci-review.md#claude-ci-review-from-claude-code).
Only the trigger phrase acts on a round, and a run does not use comment text to
direct one. It relies on the reviewer's instructions to cover every changed file,
which [What a Claude CI round reads](./claude-ci-review.md#what-a-claude-ci-round-reads)
describes, and on the review gate when a round does not. The installed skills are
left as they are.

**Upstream status:** filed as
[axross/skills#787](https://github.com/axross/skills/issues/787) on 2026-11-29
(PST), after the maintainer approved its text; no existing issue covered it.

<a id="deviation---delivery-review-and-watching-share-one-confirmation"></a>

### Deviation - combined plan-gate confirmation

- **Status:** Active.
- **Installed rule:** `professional-behavior` › Asking the Human › Decisions in
  One Prompt, checked at 99e6407.
- **Counterexample:** the plan-gate confirmation puts plan approval, delivery of
  the draft pull request, the post-push review route, and watching in one
  prompt. The answer "neither" to the delivery question makes the route and
  watching inapplicable, so one answer changes what the others mean.
- **What this project does instead:** [`CLAUDE.md`](../../CLAUDE.md#confirming-delivery-at-the-plan-gate)'s
  plan-gate confirmation asks all four in one `AskUserQuestion` call of at most
  four questions.
- **Why:** the host conditions pull request creation and subagent spawning on
  the user's explicit request, and the plan-approval exchange is where the human
  is already answering. The maintainer approved combining them rather than
  asking again after approval. The entry is permanent because the confirmation
  travels with the canonical `CLAUDE.md`.
- **Scope:** the plan-gate confirmation only. Every other decision a run puts to
  the human follows the installed rule, in dependency order.
- **Adopted by:** the maintainer's merge of the pull request that carries this
  entry, under the same adoption rule as the standing delivery grant.
- **Reassess when:** the installed section changes, or `CLAUDE.md` changes the
  confirmation's questions.

### Deviation - the explicit request is asked again, not carried forward

- **Status:** Active.
- **Installed rule:** `loop-engineering` › Run State and Reporting › Scoped
  Operation Grants, checked at 99e6407; it keeps host permission prompts and
  tool usage conditions as boundaries, as does `loop-engineering` › Phase
  Progression › Injected Instructions and Gates.
- **Counterexample:** in each of three cases the installed rule carries the
  matching grant forward and asks only for an absent or expanded effect. The
  human confirmed delivery and the plan is then revised. A fresh session resumes
  the run with the confirmation recorded in run state. The human granted a
  subagent spawn needed before the plan gate, and the roles after the gate need
  the same kind of spawn.
- **What this project does instead:** where the host conditions pull request
  creation or a subagent spawn on the user's explicit request, the run asks it
  again in three cases: with every revised plan; once, before any further
  change, in a fresh session whose own conversation lacks the confirmation; and,
  for a subagent needed before the plan gate, once at that first need and again
  at the plan gate for the roles after it.
- **Why:** the host decides what counts as the user's explicit request, and it
  judges that in the current conversation, so a recorded answer cannot stand in
  for it. The installed section itself keeps that host boundary above any grant.
  An unobtained request leaves the gate it serves reported unmet.
- **Scope:** operations the host conditions on the user's explicit request, that
  is, opening the pull request and spawning a subagent. Every other effect a
  valid grant covers is carried forward as installed.
- **Adopted by:** the maintainer's merge of the pull request that carries this
  entry, under the same adoption rule as the standing delivery grant.
- **Reassess when:** the installed section changes, or the host changes what it
  accepts as the user's explicit request.

### Deviation - watching conditioned on the human's confirmation

- **Status:** Active.
- **Installed rule:** `loop-engineering` › Post-Push Review and Readiness ›
  Waiting Bound, checked at 99e6407, which requires using a subscription route
  when one exists.
- **Counterexample:** the human declines watching at the plan gate while the
  host's pull request activity subscription exists. The installed rule requires
  subscribing; this project does not.
- **What this project does instead:** the run subscribes only when watching was
  confirmed. When it was declined, each CI or review result becomes a human wait
  and nothing is scheduled in its place; `CLAUDE.md` states the rule and its
  narrow exception.
- **Why:** the maintainer's policy makes watching a question put to the human at
  the plan gate, as part of the explicit requests the run collects there.
- **Scope:** the pull request activity subscription. Once watching is confirmed,
  the installed waiting rule applies as installed, including its ban on a
  scheduled check-in beside a subscription.
- **Adopted by:** the maintainer's merge of the pull request that carries this
  entry, under the same adoption rule as the standing delivery grant.
- **Reassess when:** the installed section changes, or `CLAUDE.md` changes the
  watching question.

### Deviation - reviewer instances that cannot be closed or checked

- **Status:** Active.
- **Installed rule:** `loop-engineering` › Selecting Review Workflows › Review
  Session and Thread Cleanup, checked at 99e6407.
- **Counterexample:** the installed rule has the run retain each review child's
  checkable identity and close the child after its result is verified, with a
  concrete host-specific handoff when it cannot. Three cases leave the run no way
  to do either. A finished reviewer in a local session only has its row cleared
  from the task list, and the documentation does not say that makes it
  non-resumable. For a reviewer in a cloud session the documentation describes no
  step that ends it: archiving only removes the session from the list, and a
  reopened expired environment can resume the subagents it reports as
  resumable. A plan-review or pre-push reviewer posts nothing, so its identity is
  a label, and the host marks the agent id that could stand for it as not for
  user-facing text.
- **What this project does instead:** the run never messages or resumes a
  reviewer instance, and records each one by role, round, reviewed commit, end and
  closure status and, for a fallback post-push reviewer, the locator of its
  posted review. It reports each instance it cannot close as unclosed, naming it
  by that record, and still completes and may mark the pull request ready.
- **Why:** the documentation describes no step that closes a finished reviewer,
  so a handoff with a concrete step cannot be written. The agent id is marked as
  not for user-facing text, so it cannot serve as the identity the run records
  and reports; that marking is observed in the cloud host's Agent tool results,
  and the Claude Code documentation does not state it.
- **Scope:** reviewer subagents on Claude Code. The section's other limbs still
  apply: the run verifies the posted result, records the round, the locator and
  the closure status, and asks for cleanup permission where a permission boundary
  prevents closure.
- **Adopted by:** the maintainer's merge of the pull request that carries this
  entry, under the same adoption rule as the standing delivery grant.
- **Reassess when:** the host documents a step that closes a reviewer instance or
  a checkable identity for one, or the installed section changes.

### Deviation - the Claude Code review subagent's limits and closure

The maintainer retired this deviation when [pull request #178](https://github.com/axross/runners/pull/178)
made [Claude CI](./claude-ci-review.md#claude-ci-review-from-claude-code) the post-push review route for Claude Code. The
[`reviewer` subagent](./delegate.md#use-claude-code-subagents) serves the pre-push review.
The [previous register](https://github.com/axross/runners/blob/a070ff3488b3df526ef5083e77c908ecc383c49c/docs/operations/agent-skills.md#deviation---the-claude-code-review-subagents-limits-and-closure)
records the former exception, its adoption, and its limits.

### Deviation - the Claude CI review token is not bounded to read access

- **Status:** Active.
- **Rule:** `code-review`'s Running a Reviewer Safely in CI section, in
  `references/posted-review-policy.md`, the guideline on scoping the reviewer's
  credentials to the least privilege it needs and never granting write access to
  repository contents. This is the installed copy at `axross/skills` commit
  `99e6407460d4e477a1a0690e40bee8f7079acbf2`.
- **Counterexample:** the review job does not bound the token its `gh` uses. The
  action takes the installed Claude GitHub App's grant through an OpenID Connect
  exchange, so the job's `permissions:` block does not limit it, and that grant
  can include writing contents. Bounding it needs the job token passed through the
  action's `github_token` input, which changes the posting identity and needs
  pull request write scope.
- **Alternative behaviour:** no allowlist entry writes files or repository
  contents, and the `git` command is denied. Head files are read through a fixed
  read-only command, as the
  [Security](../security/workflow-permissions.md#the-review-job-reads-head-files-only-through-a-fixed-command)
  page records.
- **Rationale:** the posting identity and the review gate's admission depend on
  the App's bot, and switching the token is a separate decision.
- **Adoption evidence:** the maintainer's answers of 2026-11-27 (PST) in the run's
  question tool, recorded at
  [#182 comment 7230279897](https://github.com/axross/runners/issues/182#issuecomment-7230279897);
  the plan-approval record at
  [#182 comment 7230663882](https://github.com/axross/runners/issues/182#issuecomment-7230663882)
  and the revision-5 approval at
  [#182 comment 7230785663](https://github.com/axross/runners/issues/182#issuecomment-7230785663);
  and the merge of the change that carries this entry.
- **Scope:** the Claude CI review job.
- **Reassessment:** when the token, the allowlist, the review plugin's
  pre-approved tools, or the rule changes, or when
  [axross/skills#773](https://github.com/axross/skills/issues/773) resolves.
- **Upstream status:** no skill defect is claimed. axross/skills#773 evaluates
  moving that repository's own review workflow to the job token. It was reported
  open on 2026-11-27, and was not read from this run's session.

### Deviation - a breaking change releases a minor version, not a major

- **Status:** Active.
- **Rule:** `conventional-commits`' Breaking Changes section, the guideline that
  breaking changes MUST correlate to a SemVer **MAJOR** bump, and its SemVer
  Correlation section, the guideline that any `!` marker or `BREAKING CHANGE:`
  footer MUST be treated as MAJOR, with the table row that says the same. Checked
  at the installed revision `99e6407` that `skills-lock.json` records for
  `conventional-commits`; the upstream copy was not compared.
- **Counterexample:** `feat(image)!: add the GitHub CLI at a pinned release`
  (#213) carries the marker the skill treats as MAJOR. Under the project's release
  configuration it releases a minor. As of `1c380a7`, five commits since `v0.1.0`
  carry such a marker, and they make the next release `0.2.0`, not `1.0.0`.
- **Alternative behaviour:** a commit still carries `!` or `BREAKING CHANGE:` as the
  skill requires, so the breaking change stays marked and appears in the release
  notes. The release configuration, `release/.releaserc.json`, maps a
  breaking-marked commit to a minor through the commit-analyzer rule
  `{ "breaking": true, "release": "minor" }`. [Version Rules](../releases/versions.md#version-rules)
  states the mapping.
- **Rationale:** the maintainer's policy is that releases stay on `0.x`. On
  2026-12-01 (PST) the maintainer chose a release rule over a local analyzer plugin
  and over a title convention that avoids the markers, which no check enforces and
  which would drop breaking changes from the notes.
- **Adoption evidence:** adopted by the maintainer's merge of the pull request that
  carries this entry. The plan approval and the maintainer's choices are recorded at
  [#215](https://github.com/axross/runners/issues/215), the approval at
  [#215 comment 7318426942](https://github.com/axross/runners/issues/215#issuecomment-7318426942).
- **Scope:** the bump that the release configuration gives a breaking-marked
  commit. The skill's header, marker and footer rules apply as installed. This
  entry decides none of the table's other rows, and it does not record the
  patches that the table's last row lists as no release bump: commit-analyzer's
  default rules give `perf` and a Git-style revert a patch, and the
  configuration's `build(deps)` rule gives one too.
- **Reassessment:** when the skill's rule changes, when the rule leaves the release
  configuration, or when the project leaves `0.x`.
- **Upstream status:** no skill defect is claimed. The skill states the generic
  SemVer correlation, and this project departs from it on purpose.
