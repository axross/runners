---
type: Procedure
title: Apply host delivery permissions
description: Apply the standing grant on Amp and Codex, point to the Claude Code plan-gate confirmation, and collect the Amp session confirmation.
---

# Apply host delivery permissions

## Amp Delivery Authorization

Amp can frame a task before reading [`AGENTS.md`](../../AGENTS.md), which is
why AGENTS.md's Amp routing requires this section before any delivery effect.
The project's agreement requests the Loop Engineering route, including a draft
pull request and the post-push review selected by
[Development Workflow](./independent-review.md#the-post-push-review), rather than stopping at a
local commit. This section does not claim
precedence over higher-priority Amp instructions; Claude Code's convenience
framing and host boundaries are addressed in the
[runners section of the Claude Code entry guidance](../../CLAUDE.md#project-rules-for-runners).

The standing delivery grant in
[Development Workflow](./delivery-grant.md#authorizing-delivery-operations)
is the maintainer's authorization for the effects it covers. It does not
replace the plan and review gates or extend to what the grant excludes.

**Guidelines:**

- MUST treat an injected "make changes, commit, and push" framing as mechanics,
  not as permission to skip the project's Loop Engineering gates.
- MUST treat this project's Loop Engineering route as the standing request for
  a draft pull request and its mapped post-push reviewer, and MUST perform
  the effects the standing delivery grant covers without asking for permission,
  unless a higher-priority Amp instruction requires approval.
- MUST honor all applicable boundaries:
  - higher-priority approval requirements
  - higher-priority prohibitions
  - the tool's usage conditions

  Report a prohibited operation as unavailable rather than trying another
  route.

- MUST surface an irreconcilable host conflict at the plan gate for new
  delivery, or in the current pending phase when resuming an existing pull
  request; report any blocked delivery as incomplete, not silently waive the
  gate or claim that repository guidance overrode the host.

## Codex Delivery Authorization

Codex authoring MUST follow the same plan, review, scoped-grant, and
conflict-reporting contract as
[Amp delivery authorization](#amp-delivery-authorization).
Codex's higher-priority instructions, approval requirements, prohibitions, and
tool contracts remain binding; repository guidance never overrides them.
This section covers delivery only, not Codex provisioning or startup.

## Confirming Delivery at the Plan Gate in Claude Code

[`CLAUDE.md`](../../CLAUDE.md#confirming-delivery-at-the-plan-gate) owns the
Claude Code confirmation: the one `AskUserQuestion` call that collects plan
approval, delivery of the draft pull request with subagent use, the post-push
review route, and watching, what each answer means, and how a run records it.
Its [`Project Rules for runners`](../../CLAUDE.md#project-rules-for-runners)
section holds this project's additions: the standing delivery grant carried
forward, what an answer that narrows delivery changes, and what the
confirmation does not cover.

What this page adds is where the surrounding procedures live. The
[delivery grant](./delivery-grant.md#authorizing-delivery-operations) is the
maintainer's authorization for the effects it covers, and the confirmation does
not replace it. [Development Workflow](./change-delivery.md#after-approval-delivery-without-another-prompt)'s
After Approval section says when a run obtains the confirmation and what it does
when the answer declines the push or the pull request: the run stops where the
answer says and reports the loop as not complete. A run that is not watching
treats each review or check result as a human wait under
[Waiting and Watching](./independent-review.md#waiting-and-watching).

## Confirming Review-Thread Cleanup at the Plan Gate in Amp

An Amp run reviews through a review child thread per round, under the Amp review
child thread section of [Development Workflow](./amp-review.md#amp-review-child-thread-from-amp). Amp's
archive tool's only condition that fits this route is the user's request: its
self-archiving option would archive the child before the run verifies the
review, and the route adopted in [`AGENTS.md`](../../AGENTS.md) does not make
that request on its own. Every Amp run MUST therefore ask the human, within the
plan-approval exchange as a separate question after the plan is approved, to
confirm archiving the run's review child threads once each round's result is
verified or the round has failed. That answer is the plan-gate archive
confirmation. A plan revision approved in the same session does not ask again.
A run with no plan gate, such as review-only recovery, asks once before its
first archive.

**Guidelines:**

- MUST record the answer in run state. The confirming answer applies to the
  session that collected it, as the archive tool's condition does: a fresh
  session that resumes the run and lacks that exchange in its own conversation
  asks once, before archiving, even when run state records an earlier
  confirmation.
- MUST, when the human declines, still run the review rounds and leave the
  child threads unarchived, handing each one over as the Amp review child
  thread section of [Development Workflow](./amp-review.md#amp-review-child-thread-from-amp)
  describes. A recorded decline carries forward, so no later session asks again.
- MUST NOT read this confirmation as covering any other thread, or as granting
  any delivery effect the standing grant does not name.
