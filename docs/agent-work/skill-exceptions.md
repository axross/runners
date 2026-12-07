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
to depend on that issue landing. This project deletes an entry that is resolved
or retired from the register rather than keeping it with a Resolved status; its
history stays in git.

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
`52488ce63ff4276138139c35e12d4f1bf29e5603bb215cbe53bca698233f0d1b`, reports `OK`
from `check-installed-copies.mjs` against `axross/skills` at commit
`c786fa25fd9ca72de714d62ca95748cba4687b0b`, the upstream commit the lockfile
records for the refresh in #244. The check ran on 2026-12-05 (PST). The
installed skill holds six files: `SKILL.md`, `references/body-integrity.md`,
`references/channel-selection.md`, `references/identity-and-targets.md`,
`references/publication-and-recovery.md`, and `scripts/decode-sanitized-read.mjs`.

The skill requires reading back each write, comparing the exact stored fields
with the intended text, and reporting an unverified result when they cannot be
shown to match. The only write-side changes it names are `--attach`'s intended
ones, the rewrite of relative references and the appended attachments, which
Body Integrity still accepts after such a write at `c786fa2`; it names none made
by the hosted write path. In Claude Code cloud sessions, the hosted write path was observed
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
`c786fa25fd9ca72de714d62ca95748cba4687b0b`: `code-review` with computed hash
`dbba60802dab11212eff369614788fa6d7c4c9de8bf9194aa6d23909b8294026` and
`loop-engineering` with computed hash
`af022cf10d980fce9cc21aef88230c5f83b06a7b466e11aa3486c86d383c916d`.

On 2026-12-05 (PST) `check-installed-copies.mjs` reported `OK` for both skills
against that commit, and the passages cited above were still in place and still
said nothing about what a request comment can carry.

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

<a id="deviation---reviewer-instances-that-cannot-be-closed-or-checked"></a>

### Deviation - reviewer instances are recorded without the agent id

- **Status:** Active.
- **Installed rule:** `loop-engineering` › Selecting Review Workflows › Review
  Session and Thread Cleanup, checked at `c786fa2`, the guideline that the run
  records each created child's checkable identity and distinguishes a durable
  identity from a transient worker handle.
- **Counterexample:** a reviewer subagent's durable handle on Claude Code is its
  agent id, and the host marks that id as not for user-facing text. Recording it in
  run state and quoting it in a report to the human would use it as the identity
  the host says is not for that use. A plan-review or pre-push reviewer posts
  nothing, so no posted-result locator can stand for it either.
- **What this project does instead:** [`CLAUDE.md`](../../CLAUDE.md#reviewer-instances)
  identifies a reviewer instance by the role and round that its spawn description
  names. It records neither the agent id nor the transient task id, and quotes
  neither to the human. The guideline's other fields, the publication outcome and
  the cleanup outcome, stay as the skill states them, and the reviewed material
  revision and the end come from
  [Semantic Run State](../../.claude/skills/loop-engineering/references/run-state-and-reporting.md#semantic-run-state)
  rather than from that guideline.
- **Why:** the marking is observed in the cloud host's Agent tool results. The
  Claude Code sub-agents documentation does not state it, and presents the id as
  available to the user. The maintainer chose on 2026-12-05 (PST) to keep the
  departure for this one limb.
- **Scope:** the checkable-identity limb for reviewer subagents on Claude Code.
  Every other limb of the section applies as written, including the verified
  publication, the cleanup outcome and the rule that a finished instance with no
  documented close operation is never messaged or resumed and is not claimed
  closed. The once-per-run check of the sub-agents documentation for a close
  operation is this project's addition in
  [`CLAUDE.md`](../../CLAUDE.md#reviewer-instances), not a rule of the skill's
  section.
- **Adoption evidence:** the maintainer's decision of 2026-12-05 (PST), at the
  questions of the run for [#244](https://github.com/axross/runners/issues/244),
  recorded at
  [#244 comment 7447508589](https://github.com/axross/runners/issues/244#issuecomment-7447508589);
  the plan approval, recorded at
  [#244 comment 7447690801](https://github.com/axross/runners/issues/244#issuecomment-7447690801);
  the maintainer's merge of the pull request for #244, which adopts the entry;
  the approval of the plan of [#249](https://github.com/axross/runners/issues/249),
  recorded at
  [#249 comment 7476138061](https://github.com/axross/runners/issues/249#issuecomment-7476138061);
  and the maintainer's merge of the pull request for #249, which adopts the
  amended entry.
- **Reassess when:** the host stops marking the agent id as not for user-facing
  text, or documents a checkable identity for a reviewer instance that the run may
  quote, or the installed section changes.
- **Upstream status:** no skill defect is claimed.

### Deviation - the Claude CI review token is not bounded to read access

- **Status:** Active.
- **Rule:** `code-review`'s Running a Reviewer Safely in CI section, in
  `references/posted-review-policy.md`, the guideline on scoping the reviewer's
  credentials to the least privilege it needs and never granting write access to
  repository contents. This is the installed copy at `axross/skills` commit
  `c786fa25fd9ca72de714d62ca95748cba4687b0b`, where the guideline is unchanged
  and `check-installed-copies.mjs` reported `OK` on 2026-12-05 (PST).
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
  the maintainer's merge of the pull request for #182, which adopted the original
  entry; and, for this update, the maintainer's decision of 2026-12-05 (PST), at the questions of the run for
  [#244](https://github.com/axross/runners/issues/244), to keep this deviation and
  leave the workflow unchanged, recorded at
  [#244 comment 7447508589](https://github.com/axross/runners/issues/244#issuecomment-7447508589),
  with the plan approval recorded at
  [#244 comment 7447690801](https://github.com/axross/runners/issues/244#issuecomment-7447690801),
  and adopted by the maintainer's merge of the pull request for #244.
- **Scope:** the Claude CI review job.
- **Reassessment:** when the token, the allowlist, the review plugin's
  pre-approved tools, or the rule changes, or when the library's job-token trial
  qualifies or [axross/skills#773](https://github.com/axross/skills/issues/773)
  resolves.
- **Upstream status:** no skill defect is claimed. The library's own register
  records its move to the job token for that repository's review workflow as a
  trial, active pending qualification, with axross/skills#773 held open until the
  trial is confirmed, in
  [its register](https://github.com/axross/skills/blob/c786fa25fd9ca72de714d62ca95748cba4687b0b/docs/operations/agent-skills.md).
  The issue itself was not read for this refresh, because the session's GitHub
  access returns HTTP 403 for `axross/skills`.

### Deviation - a breaking change releases a minor version, not a major

- **Status:** Active.
- **Rule:** `conventional-commits`' Body and Footers reference
  (`references/body-and-footers.md`), Breaking Changes section, the guideline
  that either breaking marker, the header `!` or the `BREAKING CHANGE:` footer,
  MUST be treated as MAJOR for every type. Checked at the installed revision
  `c786fa2` that `skills-lock.json` records for `conventional-commits`, where
  `check-installed-copies.mjs` reported `OK` on 2026-12-05 (PST).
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
  entry decides no other commit's release effect, and it does not record the
  patches that commit-analyzer's default rules give `perf` and a Git-style revert,
  or that the configuration's `build(deps)` rule gives.
- **Reassessment:** when the skill's rule changes, when the rule leaves the release
  configuration, or when the project leaves `0.x`.
- **Upstream status:** no skill defect is claimed. The skill treats a
  breaking marker as MAJOR in general, and this project departs from it on
  purpose.
