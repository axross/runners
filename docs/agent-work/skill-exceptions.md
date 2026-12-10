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
as pending. The library at `661af6a` lists no skill for any of them (checked
2026-12-07 PST).

### Gap - github-operation names no rewrite by the hosted write path

The project installation of `github-operation`, whose computed hash in
`skills-lock.json` is
`9176f6686676246940caba27389fd94a7648a16e79c7e5c1e0bcf49ca8a91b84`, reports `OK`
from `check-installed-copies.mjs` against `axross/skills` at commit
`661af6a305457302c44f40e363387d99d9c2b228`, the upstream commit the lockfile
records for the refresh in #260. The check ran on 2026-12-07 (PST). The
installed skill holds six files: `SKILL.md`, `references/body-integrity.md`,
`references/channel-selection.md`, `references/identity-and-targets.md`,
`references/publication-and-recovery.md`, and `scripts/decode-sanitized-read.mjs`.

The skill requires reading back each write, comparing the exact stored fields
with the intended text, and reporting an unverified result when they cannot be
shown to match. The only write-side changes it names are `--attach`'s intended
ones, the rewrite of relative references and the appended attachments, which
Body Integrity still accepts after such a write at `661af6a`; it names none made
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

### Deviation - the Claude CI review token is not bounded to read access

- **Status:** Active.
- **Rule:** `code-review`'s Running a Reviewer Safely in CI section, in
  `references/posted-review-policy.md`, the guideline on scoping the reviewer's
  credentials to the least privilege it needs and never granting write access to
  repository contents. This is the installed copy at `axross/skills` commit
  `661af6a305457302c44f40e363387d99d9c2b228`, where the guideline is unchanged
  and `check-installed-copies.mjs` reported `OK` on 2026-12-07 (PST).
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
- **Rationale:** the App token posts the Claude CI review summaries as
  `claude[bot]`, as the
  [first](https://github.com/axross/runners/pull/262#issuecomment-7494098080) and
  the [second](https://github.com/axross/runners/pull/262#issuecomment-7494241992)
  review summary on PR #262 show, and
  [REVIEW.md](../../REVIEW.md#reporting) describes the workflow's loop guard for
  that identity: it admits the reviewer's own `claude[bot]` comments unless they
  carry a Markdown heading, so a summary that quotes the trigger phrase can
  start another review. A different token changes the posting identity: the
  library's review documentation expects `github-actions[bot]` with the Actions
  token
  ([`docs/operations/code-review.md` at `661af6a`](https://github.com/axross/skills/blob/661af6a305457302c44f40e363387d99d9c2b228/docs/operations/code-review.md#L74-L75)),
  so switching it is a separate decision. `axross/skills` moved its own review
  workflow to the Actions job token, with `contents: read` kept and
  `pull-requests: write` in place of `id-token: write`, as a least-privilege
  hardening trial
  ([`a10c315`](https://github.com/axross/skills/commit/a10c315f8db70b6c051bef7d4ee5754e7065d759),
  axross/skills#840), an ancestor of the installed `661af6a`. Its
  [register entry for that trial](https://github.com/axross/skills/blob/661af6a305457302c44f40e363387d99d9c2b228/docs/operations/agent-skills.md#deviation--claude-app-token-and-the-actions-token-trial)
  reads "Active pending qualification" and says to resolve the exception "after
  both paths and their authors are confirmed on the merged route", meaning the
  summary and the inline comment. The library's entry reads so at `661af6a`
  and was unchanged at the library tip `46d954f`, checked on 2026-12-08 (PST).
  The [direct assignment for #296](https://github.com/axross/runners/issues/296)
  removes the marketplace command and its additional tool approvals. The App
  grant still permits the same contents access. The workflow retains the token
  exchange, declared tool list and posting identity. An actual review is needed
  to verify which identity publishes each kind of comment.
- **Adoption evidence:** the maintainer's answers of 2026-11-27 (PST) in the run's
  question tool, recorded at
  [#182 comment 7230279897](https://github.com/axross/runners/issues/182#issuecomment-7230279897);
  the plan-approval record at
  [#182 comment 7230663882](https://github.com/axross/runners/issues/182#issuecomment-7230663882)
  and the revision-5 approval at
  [#182 comment 7230785663](https://github.com/axross/runners/issues/182#issuecomment-7230785663);
  the maintainer's merge of the pull request for #182, which adopted the original
  entry; and, for the #244 update, the maintainer's decision of 2026-12-05 (PST), at the questions of the run for
  [#244](https://github.com/axross/runners/issues/244), to keep this deviation and
  leave the workflow unchanged, recorded at
  [#244 comment 7447508589](https://github.com/axross/runners/issues/244#issuecomment-7447508589),
  with the plan approval recorded at
  [#244 comment 7447690801](https://github.com/axross/runners/issues/244#issuecomment-7447690801),
  and adopted by the maintainer's merge of the pull request for #244; and, for the
  revision of the grounds, the maintainer's decision and plan approval of
  2026-12-08 (PST), to keep the App token and revise this entry's wording only,
  recorded at
  [#261 comment 7536777482](https://github.com/axross/runners/issues/261#issuecomment-7536777482),
  and adopted by the maintainer's merge of the pull request for #261.
- **Scope:** the Claude CI review job.
- **Reassessment:** when the token, the allowlist, any additional tool
  approvals, or the rule changes, or when the library's entry "Deviation —
  Claude App token and the Actions token trial" in its
  `docs/operations/agent-skills.md` changes status: resolved, a blocker or an
  App-token fallback recorded, in the entry or where the entry says to record
  it, or removed or renamed. At each skills refresh, read that entry at the
  refresh's target commit, not at the pinned link in the Rationale, and read
  where it says to record a blocker.
  - Switching to the job token (`github_token`, with `pull-requests: write` in
    place of `id-token: write`, as the trial does) would touch the job
    permissions and the action's `github_token` input in
    [`claude-review.yaml`](../../.github/workflows/claude-review.yaml); the
    allowed inputs of its guard,
    [`check-review-workflow.mjs`](../../.github/scripts/check-review-workflow.mjs),
    and its head-reader test,
    [`test-read-head.sh`](../../.github/scripts/tests/test-read-head.sh); the
    [Security](../security/workflow-permissions.md) page on workflow permissions;
    the [Claude CI review runbook](./claude-ci-review.md) and the pages that name
    `claude[bot]` as the reviewer, such as
    [Independent Review](./independent-review.md); the effect list of the
    [standing delivery grant](./delivery-grant.md#authorizing-delivery-operations);
    and a re-read of the loop guard in [REVIEW.md](../../REVIEW.md).
- **Upstream status:** no skill defect is claimed. The library's own register
  records its move to the job token as a trial in the entry linked in the
  Rationale, which is the source for the trial's status.

### Deviation - a failed Claude CI inline publication gets a failure notice

- **Status:** Active when the default branch contains the direct assignment.
- **Rule:** Code Review's [Reporting Shape and Summary Scope](../../.claude/skills/code-review/references/posted-review-policy.md#reporting-shape),
  at installed revision `661af6a305457302c44f40e363387d99d9c2b228`, require an
  opening tally and reserve summary descriptions for findings without a diff
  anchor.
- **Counterexample:** the action can acknowledge an anchored Important as
  buffered without returning a published comment. A tally alone would leave
  the requester without the finding or evidence of delivery.
- **Alternative behaviour:** when inline delivery is unconfirmed, the reviewer
  uses its existing top-level comment permission to publish the affected
  finding in a failure notice, as specified in the
  [Claude CI publication policy](../../REVIEW.md#claude-ci-publication-failures).
  A successful round uses the ordinary tally.
- **Rationale:** the notice gives the requester the finding while keeping the
  round incomplete until a fresh review meets the delivery requirements.
- **Adoption evidence:** the maintainer's merge of
  [PR #297](https://github.com/axross/runners/pull/297) is the adoption event.
  The approved [#296 plan](https://github.com/axross/runners/issues/296),
  revision
  `988b3e82fdebe64428b8fd42f402a732e4a705c57920604a8a809326635f8b08`,
  specifies the failure notice.
- **Scope:** Claude CI review rounds with unconfirmed inline delivery.
- **Reassessment:** revisit when the action's inline delivery contract, the
  shared reporting rule or the Claude CI posting arrangement changes.
- **Upstream status:** this exception applies to this repository's Claude CI
  publication procedure. No upstream change is requested.

### Deviation - a breaking change releases a minor version, not a major

- **Status:** Active.
- **Rule:** `conventional-commits`' Body and Footers reference
  (`references/body-and-footers.md`), Breaking Changes section, the guideline
  that either breaking marker, the header `!` or the `BREAKING CHANGE:` footer,
  MUST be treated as MAJOR for every type. Checked at the installed revision
  `661af6a` that `skills-lock.json` records for `conventional-commits`, where
  `check-installed-copies.mjs` reported `OK` on 2026-12-07 (PST).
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
