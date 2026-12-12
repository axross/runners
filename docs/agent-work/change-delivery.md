---
type: Procedure
title: Deliver a project change
description: Take an approved change through verification, review, handoff and issue closure.
---

# Deliver a project change

## The Change Loop

For every code or documentation change, load both workflow skills before
planning, assigning work or editing. [Loop Engineering](../../.claude/skills/loop-engineering/SKILL.md)
selects the plan, pre-push and post-push review routes and governs approval,
phase transitions, review evidence and recovery. For a delegated assignment,
use [Multiagent Orchestration](../../.claude/skills/multiagent-orchestration/SKILL.md)
to qualify the actor, brief it and verify its return under the
[host's assignment procedure](./delegate.md#subagents). For a hosted review,
the driver uses the [mapped trigger and the service's posted result](./independent-review.md#the-post-push-review)
without starting a review child. A change request requires both skills without
a slash command.

The plan lives in the body of a tracking issue, written with
`product-requirement-document-authoring` and marked with the `<!-- ai-agent -->`
comment marker. In a Claude Code cloud session, the body is composed, checked,
and read back under [the GitHub write-fidelity procedure](./github-write-fidelity.md#github-write-fidelity-in-claude-code-cloud-sessions), because the hosted write path
can change a stored body. Obtain independent
[plan review](../../.claude/skills/loop-engineering/references/plan-review.md)
of research conclusions and design options before relying on them, and of the
current plan before ordinary human approval. Implementation follows approval. If review remains unmet, hand back the actual output and
review gap without dependent work. No change is called done on the author's
own assessment rather than a separate reviewer's. A runtime harness that
frames the task as "just make the changes, commit, and push" constrains
mechanics only; it never lifts these gates.

This project's **delivery grant** is a standing operation
grant: the maintainer's authorization, issued in
[Authorizing delivery operations](./delivery-grant.md#authorizing-delivery-operations), for named
external delivery effects. It is separate from plan approval but held by every
run, so an agent never asks permission for a covered effect. A host's own
condition on such an effect is a separate boundary, which the grant's guidelines
address.

Commit messages and pull request titles follow `conventional-commits`. The pull
request body follows
[`.github/pull_request_template.md`](../../.github/pull_request_template.md),
carries the plan's acceptance criteria in an **Acceptance criteria** section
(a part of a split change carries its own), and links the tracking issue with a
closing keyword, except that a part of a split change before its last refers to
the issue with `Part of #N` under
[the split-change rules](#a-change-delivered-in-several-pull-requests). The closing keyword closes the issue if the maintainer later merges the
pull request; it does not authorize that merge. In a Claude Code cloud session, the body also follows [the GitHub write-fidelity procedure](./github-write-fidelity.md#github-write-fidelity-in-claude-code-cloud-sessions).

If an existing pull request has no tracking issue and needs fixes:

1. Create the tracking issue.
2. Link it in the existing pull request body with a closing keyword, or, for a
   part of a split change before its last, with `Part of #N` under
   [the split-change rules](#a-change-delivered-in-several-pull-requests).
3. Publish the plan in the issue body.
4. Obtain qualifying review of the current plan, then ordinary human approval.
5. Confirm that the head follows the naming rule in [Branches and Merging](./branches.md#branches-and-merging)
   before pushing fixes to that same pull request under the standing delivery
   grant. If the head no longer complies, follow that section's recovery stop.

Steps 1 to 3 are covered effects of the
[standing delivery grant](./delivery-grant.md#authorizing-delivery-operations) and are performed
without asking; step 4 is the plan gate. Requesting review without making
fixes does not itself require an implementation plan.

### After Approval: Delivery Without Another Prompt

Once the current plan has qualifying review and ordinary approval and the
implementation is complete, a run MUST carry the change through
its pull request and review without another prompt. On a host that conditions
pull request creation or a subagent spawn on the user's explicit request, the
run MUST obtain that request at the plan gate. [Confirming Delivery at the Plan
Gate in Claude Code](./host-permissions.md#confirming-delivery-at-the-plan-gate-in-claude-code)
owns when a run asks again, for a revised plan and for a fresh session. Use the
host's plan-gate procedure for Claude Code delivery or [Amp review-thread cleanup](./host-permissions.md#confirming-review-thread-cleanup-at-the-plan-gate-in-amp).
When the plan-gate answer declines the push or the pull request, the run stops
where the answer says, reports the actual review statuses and the loop as
not complete, and takes the steps below only as far as the answer allows.
The run MUST, in order:

1. verify locally with the commands in [Testing](../conventions/testing.md).
   Complete qualifying pre-push review before the first push, or follow
   [the exception for an unavailable pre-push review](#deliver-a-draft-when-pre-push-review-is-unavailable).
   Push the working branch only when the applicable conditions are met;
2. open the draft pull request from the template, linking the tracking issue
   with a closing keyword, or, for a part of a split change before its last,
   with `Part of #N` under
   [the split-change rules](#a-change-delivered-in-several-pull-requests);
3. start watching the pull request's activity, where the host offers it and
   the run holds the authorization and consent that
   [Waiting and Watching](./independent-review.md#waiting-and-watching)
   requires;
4. request review from [the provider assigned to the authoring host](./independent-review.md#the-post-push-review), address its findings, and request a fresh review after each fix batch,
   up to the four-round cap;
5. move the pull request to ready only when a qualifying, completed posted
   post-push review covers the current change, its findings have converged,
   and the remaining [ready conditions](./independent-review.md#review-coverage-evidence)
   hold. Requesting review is not completion. The
   [authorized-draft exception](#deliver-a-draft-when-pre-push-review-is-unavailable)
   still applies. Merging stays with the maintainer.

Agent-created ownership requirements are stated in the Project Overview section
of [AGENTS.md](../../AGENTS.md).

The run MUST stop watching at each stop that [Waiting and Watching](./independent-review.md#waiting-and-watching) names, with no exception.

After approval, the run MUST NOT ask again for confirmation to deliver the
pull request or request review, except where
[Confirming Delivery at the Plan Gate in Claude Code](./host-permissions.md#confirming-delivery-at-the-plan-gate-in-claude-code)
allows asking again. It waits on a human only for:

- approval of a plan revision;
- a product, architecture, or finding-disposition decision that Loop
  Engineering requires the maintainer to make;
- each review or check result that [Waiting and Watching](./independent-review.md#waiting-and-watching) makes a human wait;
- a plan-gate question that [Asking again](./host-permissions.md#asking-again)
  has the run ask again, such as a fresh session's delivery question before it
  opens the pull request or spawns a post-gate subagent, or an unanswered watch
  question when it is about to subscribe;
- on Amp, the plan-gate archive confirmation, when the current session has not
  collected it and no recorded answer declined it.

The review cap reached without convergence is a blocker. The run MUST record it
in run state, report it, and keep the pull request draft.

At each phase or completion report, including a stopped or refused path, the
driver MUST use [Phase Reporting](../../.claude/skills/loop-engineering/references/phase-reporting.md)
to identify the status and evidence of all three reviews. In the completion
report, classify each delegated role’s [model and effort](../../.claude/skills/multiagent-orchestration/references/role-reporting.md#model-and-effort-certainty)
independently, using the evidence available for that assignment.

A successful delivery run ends at ready. A reported stop names the unmet gate
and the remaining work; it is not a completed loop.

<a id="deliver-a-draft-when-advisory-pre-flight-is-unavailable"></a>

### Deliver a draft when pre-push review is unavailable

Pre-push review is required before the first push. Without qualifying
completion evidence, the gate remains unmet. This project permits limited
draft delivery when current implementation pre-push review qualification finds
no eligible reader or unavailable required review material. This exception
preserves access to post-push review without inventing a pre-push reviewer. [Loop Engineering's pre-push review](../../.claude/skills/loop-engineering/references/pre-push-review.md#checkpoint-qualification)
states how the driver records the qualification and gap, discloses it in
delivery, keeps delivery draft, requires separate publication authorization, and
keeps post-push review required and unmet.
Publication MUST have its own valid operation grant; this policy grants none.

This exception covers unavailability only. It MUST NOT bypass plan review
or outstanding findings from a pre-push review that ran. It MUST NOT
waive any other approval, verification, evidence, or readiness requirement.

If a missing or refused Claude Code `reviewer` subagent leaves no qualifying
reader at a checkpoint, this exception covers pre-push review only. Unmet
plan review takes [Loop Engineering's non-complete human handoff](../../.claude/skills/loop-engineering/references/plan-review.md). The post-push
review is [the Claude CI review](./claude-ci-review.md#claude-ci-review-from-claude-code), which no subagent serves, so the `reviewer`'s
absence does not affect that gate. Under this exception, the run discloses
the unavailable pre-push review in the draft pull request's risks. The pull
request stays draft; only the maintainer can mark it ready.

## Tracking Issue Completion

A tracking issue is complete when:

- Its accepted scope is fulfilled.
- Required verification and acceptance evidence are complete.
- Its code or document changes, if any, are integrated into the default branch.

A merge does not waive outstanding acceptance obligations.

After the maintainer reports integration, the agent MUST verify its tracking
scope and close completed tracking issues and the execution-plan issues
explicitly linked to them under [the standing delivery grant](./delivery-grant.md#authorizing-delivery-operations), without
another confirmation. The maintainer's control of pull request merging does not
assign routine issue closure to the maintainer. New plans MUST use the
completion conditions rather than add a human-only closing step merely because
merging belongs to the maintainer.

Pull request closing keywords complete linked issues when the pull request
reaches the default branch. A slice merged into an intermediate branch still
needs its changes integrated into the default branch. For a change delivered in
several pull requests, its tracking issue can be completed only after every part
of its scope is complete, whether each slice reaches the default branch directly
or through another pull request; the parts of a split change reach it only
directly, under [the split-change rules](#a-change-delivered-in-several-pull-requests).
A broader parent with remaining work stays
open. An execution-plan issue left open after its completed scope reaches the
default branch can be closed manually under the same completion condition.

Ready ends activity watching. A later integration report calls for a bounded
check of the tracking scope and its integration, rather than persistent
post-ready monitoring or a restart of delivery. Closing an otherwise complete
issue requires neither a fresh code review nor completion of optional CI.
Manual closure records the same accepted work state as an automatic closing
keyword and uses the standing delivery grant. An actual human instruction to
keep an issue open still applies.

Issue state records the accepted work state, rather than an assumption about
who performs closure. Use Loop Engineering's recovery practice to assess a new
process assumption before another state write. A narrative correction belongs
in an append-only comment. A genuinely incorrect closure or a human-requested
hold can still justify reopening under the applicable authority.

### A change delivered in several pull requests

A **split change** is one change planned as several pull requests, its
**parts**, under one tracking issue, whether the installed
[`software-development` pull request size guideline](../../.claude/skills/software-development/references/pull-request-size.md)
calls for the split or the maintainer chose it. The guideline owns the size
target, its exceptions and the decision on a change that is not split. The
[plan gate](#the-change-loop), the change loop (`loop-engineering`) and
[acceptance evidence](./acceptance-evidence.md#acceptance-criteria-verified-out-of-tree)
keep their own rules. These rules extend the completion paragraph in
[Tracking Issue Completion](#tracking-issue-completion), and close its route
through another pull request for a split change: a part never reaches the
default branch through another part's branch.

- The approved plan lists the parts in order and the acceptance criteria each
  part carries. A change to the list is a plan revision.
- The parts merge into the default branch one at a time, in that order, none
  stacked on another. The run opens each part against the default branch only
  after the previous part merged, and takes it through the full change loop to
  ready.
- The run for the next part starts from a maintainer message or a fresh session
  that shows the previous part merged, consistently with
  [Waiting and Watching](./independent-review.md#waiting-and-watching), which
  has Claude Code act on a merge only from a human message or a fresh session.
  No run subscribes to, or schedules a check for, that merge.
- The run delivering each part follows the
  [plan-gate confirmation's rule on asking again](./host-permissions.md#asking-again).
- Each part's description carries only that part's acceptance criteria and
  accounts for the plan's other criteria as carried by another part, as
  acceptance evidence's accounting for criteria not projected into the body
  requires. A criterion designated out of tree that another part owns is
  accounted for the same way.
- Every part before the last refers to the tracking issue without a closing
  keyword (`Part of #N`), and the last part closes it.

## Working Without an Agent

Working without an agent does not lower the bar: branch, implement, run the
[check commands](../conventions/testing.md#check-commands), open a pull request following the
template, and obtain review before merge. Agents likewise MUST use a branch
outside the default branch, preserve pushed history, and leave merging to the
human.

## What Catches a Loop Stopped Mid-Flight

The loop's own rules live in a skill and in [`AGENTS.md`](../../AGENTS.md), both
of which are read _inside_ the session, which is exactly where a run that has
already skipped the loop is doing its reasoning. Nothing here holds the loop
from outside the session; what follows is narrower than that.

The [Claude Code `Stop` hook](./quality-hooks.md#the-claude-code-quality-hooks) and [Amp turn-end hook](./quality-hooks.md#amp-quality-hooks) test the checkout, not how far the loop
got. The Claude Code hook also prints a reminder when pushed commits are ahead of
the default branch, which is where a run stopped between the push and the draft
pull request stands. The reminder is a message to the human; whether the agent
receives it is unverified, and it runs only where the check hook is wired in the
settings copy a session reads. Amp's hook has no such reminder, so on Amp a run
stopped between the push and the draft pull request is caught by nothing inside
the session. The plan-gate rule against stopping after push is a rule the run
follows, not a mechanism that enforces it, and the maintainer seeing a pushed
branch with no pull request is the last backstop.
