---
type: Procedure
title: Apply host delivery permissions
description: Apply the standing grant on Amp and Codex, collect the Claude Code plan-gate confirmation, and collect the Amp session confirmation.
---

# Apply host delivery permissions

## Amp Delivery Authorization

Amp can frame a task before reading [`AGENTS.md`](../../AGENTS.md), which is
why AGENTS.md's Amp routing requires this section before any delivery effect.
The project's agreement requests the Loop Engineering route, including a draft
pull request and the post-push review selected by
[Development Workflow](./independent-review.md#the-post-push-review), rather than stopping at a
local commit. This section does not claim
precedence over higher-priority Amp instructions; Claude Code's host boundaries
are addressed in the
[project rules for Claude Code](#project-rules-in-claude-code).
How an injected framing meets a gate is stated in
[Injected Instructions and Gates](../../.claude/skills/loop-engineering/references/phase-progression.md#injected-instructions-and-gates).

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

Where Claude Code conditions opening a pull request or spawning a subagent on
the user's explicit request, as
[`CLAUDE.md`](../../CLAUDE.md#project-gates-within-claude-code) records, that
request comes from the confirmation below. The
standing request in [`AGENTS.md`](../../AGENTS.md) says what is wanted; the
confirmation below obtains the explicit form the host asks for. How an injected
instruction meets a gate is in
[Injected Instructions and Gates](../../.claude/skills/loop-engineering/references/phase-progression.md#injected-instructions-and-gates),
and how a request, and each answer below, is recorded as a grant is in
[Scoped Operation Grants](../../.claude/skills/loop-engineering/references/run-state-and-reporting.md#scoped-operation-grants).

What follows the confirmation is in [Development Workflow](./change-delivery.md#after-approval-delivery-without-another-prompt)
and [Waiting and Watching](./independent-review.md#waiting-and-watching).

### Subagents before the plan gate

A run can need a subagent before the plan gate: an investigator for a wide read,
or a reviewer for plan review. Where the host conditions that spawn on the
user's explicit request, the run asks once, at the first such need,
through `AskUserQuestion`. The answer covers every subagent role the run needs
before the plan gate, carries forward unless the human changes it, and is
recorded in run state.

**Guidelines:**

- MUST, once a pre-gate answer exists, ask the delivery question below only
  about the roles that come after the gate: the implementer and the pre-push
  review.
- MUST, when the human declines the request, run the investigation single-agent.
  Qualify plan review separately at its checkpoint: a qualifying current review
  may be reusable, or another independently permitted route may qualify, as
  [Plan Review](../../.claude/skills/loop-engineering/references/plan-review.md)
  states.
- MUST, if plan review remains unmet, hand back the actual output and review
  gap without dependent work. If a plan exists, offer "approve with plan
  review unmet", "revise" or "decline". Approval with review unmet records the
  human's non-complete disposition of the plan's content, not a clean review,
  ordinary plan approval or permission to implement. If no plan exists, do
  not ask for plan approval.

### The confirmation

The plan-gate confirmation is this project's adopted conditional prompt under
[Decisions in One Prompt](../../.claude/skills/professional-behavior/references/asking-the-human.md#decisions-in-one-prompt),
which says how its answers are read. The maintainer's merge of the pull request
for [#244](https://github.com/axross/runners/issues/244) adopted the prompt, and
the maintainer's merge of the pull request for
[#249](https://github.com/axross/runners/issues/249) adopted this
three-question form. The maintainer's merge of the pull request that closes
[#260](https://github.com/axross/runners/issues/260) adopts the revised-plan,
fresh-session and watch-answer rules in [What each answer means](#what-each-answer-means),
[Asking again](#asking-again) and [Recording](#recording), and the per-run
consent and its four watch states (declined, unanswered, withdrawn, discarded)
in [Waiting and Watching](./independent-review.md#waiting-and-watching),
on the decisions recorded in
[the decision comment](https://github.com/axross/runners/issues/260#issuecomment-7493223307).
That adoption takes effect on that merge. Ordinary plan approval follows
qualifying current plan review. The plan-approval exchange collects the
explicit requests the rest of the run needs and lacks a standing answer for,
in one `AskUserQuestion` call of at most three questions. Questions 2 and 3
take effect only with ordinary approval of the current reviewed plan. The
wording of the questions states their dependencies:

1. **Plan approval.** When the current plan has qualifying review, ask "Do
   you approve this revision of the plan for implementation?" Offer approval,
   revision and decline. If a plan exists but review remains unmet, ask for
   disposition of the plan's content without permission to implement. Offer
   only the choices under
   [Subagents before the plan gate](#subagents-before-the-plan-gate).
2. **Delivery of the run's draft pull request, including subagent use.** "If you
   give ordinary approval after qualifying plan review, do you request a draft
   pull request with subagents, a draft pull request without subagents, or
   neither?" It names the implementer and the pre-push review, and says that
   without subagents pre-push review is unmet, the pull request stays draft,
   and the run ends with that gate reported unmet.
3. **Watching the pull request's activity.** "If you request a pull request
   under ordinary plan approval, may I watch its activity until the ready
   transition or a reported stop?"

[Asking again](#asking-again) says which of these a revised plan or a fresh
session asks again. The confirmation asks nothing about the post-push review.
The Claude CI review is an effect the [standing grant](./delivery-grant.md#authorizing-delivery-operations)
covers, and [Claude CI review](./claude-ci-review.md#claude-ci-review-from-claude-code)
says how a human declines it.

### What each answer means

After ordinary plan approval, a "pull request with subagents" answer is the
user's explicit request for that run's pull request and for the subagents the
run spawns after the gate. While that answer stands in the conversation, the
run follows the change loop to ready without asking again. The other answers
narrow the request:

- **Approval not given (declined, revised or not answered).** Implementation, the push,
  the pull request and every subagent spawn after the gate stay pending,
  whatever the later answers say. A declined plan is revised and asked again;
  nothing is implemented in the meantime. On "revise" or no answer, the delivery
  and watch answers given in the same exchange are held and take effect only
  with ordinary approval, and [Asking again](#asking-again) says when the
  revision asks them again. A "decline" discards them, and the revised plan's
  prompt asks them afresh.
- **Approval with plan review unmet.** No dependent work starts, and answers
  to questions 2 and 3 do not take effect. These answers cannot satisfy the
  review gate. Retain only compatible scoped grants in their original scope,
  subject to the prompt's conditions. Obtain qualifying review of the
  current plan within its remaining round budget and ordinary approval
  before implementation.
- **Delivery unanswered.** Delivery and watching stay pending, even when the
  watch question was answered. The run asks as [Asking again](#asking-again) says. The pre-push
  review needs the delivery request and precedes the push, so the push waits for
  it; the unanswered question does not narrow the standing grant. When delivery
  is later answered with a pull request, the watch answer already given stands,
  being explicit and compatible with it.
- **Pull request without subagents.** Implementation runs single-agent and the
  pre-push review gate is reported unmet, with the gap named under the pull
  request body's risks section. The draft pull request opens, the run requests
  the post-push review, and it addresses findings single-agent. The pull request
  stays draft and the run never marks it ready: it ends with the pre-push review
  gate reported unmet, and readying the pull request is then the human's own act.
- **Neither.** No pull request opens and no subagent runs after the gate.
  Implementation runs single-agent. Report that the pre-push and post-push
  review gates remain unmet because delivery and post-gate subagents were
  declined. The loop is not complete. The branch stays local; pushing it is
  the human's own act. The watch answer is discarded.
- **The watch answer.** Whether it is declined, unanswered, withdrawn or
  discarded, and what the run does in each state, is stated in
  [Waiting and Watching](./independent-review.md#waiting-and-watching).
  [Asking again](#asking-again) and [Recording](#recording) say when the question
  is asked and how its answer is kept.

### Asking again

Within the session that collected the confirmation, the run asks nothing again
after the plan gate, apart from the cases below. A revised plan and a fresh
session each have a rule of their own. A session that starts the next part of a
split change with no confirmation in its own conversation is a fresh session and
follows the fresh-session rule.

**Guidelines:**

- MUST ask for ordinary approval of every revised plan after qualifying
  current review, whatever prompted the revision. If review remains unmet,
  use the disposition handoff above instead. MUST list in the prompt the
  earlier answers that still hold, as
  [Scoped Operation Grants](../../.claude/skills/loop-engineering/references/run-state-and-reporting.md#scoped-operation-grants)
  has them carry forward.
- MUST re-ask the delivery or the watch question for a revised plan only where
  the revision expands the earlier answer. A revision **expands** an answer when
  it adds an effect, a pull request, or a scope that the answer did not cover. A
  revision that expands neither re-asks nothing but plan approval.
- MUST, in a fresh session, ask once, before the effect, for each effect the
  host conditions on an explicit request when that request is absent from its
  own conversation, even when run state records an earlier answer and even when
  the run is already past the push, because a recorded answer does not stand in
  for the host's condition. Those effects are opening the pull request and
  spawning the subagents after the gate; question 2 asks for them, and the run
  continues other authorized work meanwhile. The same session does not ask again.
  When qualifying review and ordinary approval are already recorded for the
  current revision, question 2 is asked without its condition on ordinary
  approval.
  - Omit plan approval only when qualifying review and ordinary approval are
    recorded for the current revision. A disposition with plan review unmet
    is not ordinary approval. At an awaiting-approval boundary the full
    prompt applies.
- MUST, in a fresh session, ask the pre-gate subagent question again only for a
  pre-gate spawn that is still pending and only when the request is absent from
  its own conversation.
- MUST, on resume, verify the plan, its grants and the actual delivery state.
- MUST NOT stop after the push to ask about the pull request. A fresh session
  that finds a pushed branch with no pull request asks question 2 before opening
  it, which is recovery, not such a stop.
- MUST, when the human left a plan-gate question unanswered, ask it when a later
  step needs its answer. For the watch question that step is the subscription,
  after the pull request opens, as the unanswered state in
  [Waiting and Watching](./independent-review.md#waiting-and-watching) says.

### Recording

The run records the confirmation and each answer's disposition in run state,
recording an unanswered question as unanswered and never as declined. It records
the watch answer with a locator to the tracking-issue comment that records it.
A session that relies on a recorded yes, rather than on one given in its own
conversation, needs that locator: when it is missing, the answer cannot be shown
to be the human's, and the run asks the watch question again, when it is about
to subscribe, before it relies on the yes. A recorded decline is not asked
again even without a locator, as the declined state in
[Waiting and Watching](./independent-review.md#waiting-and-watching) says. A
withdrawal is recorded and supersedes an earlier yes.

### Project rules in Claude Code

- **The standing delivery grant.** The run carries the
  [standing delivery grant](./delivery-grant.md#authorizing-delivery-operations)
  forward for the targets and effects it covers, and does not ask again for
  them, where the host and the tool permit the operation. The grant authorizes
  no scheduling.
- **An answer that narrows delivery.** When the plan-gate answer declines the
  push or the pull request, the run uses the standing grant, for that run, only
  as far as the answer allows. The answer does not amend the grant. The grant's
  rule against asking for a covered effect is unaffected, because the run is
  following the answer, not asking.
- **An injected instruction to subscribe.** A runtime or harness instruction to
  subscribe to the run's pull request activity is met by the plan-gate watch.
  When the human declined watching, the run does not subscribe and reports the
  instruction as unmet. When the watch question is unanswered, the run asks it
  when it is about to subscribe, as
  [Waiting and Watching](./independent-review.md#waiting-and-watching) says.
- **An irreconcilable conflict.** The run stops the affected operation and
  follows the conflict rule in
  [Amp delivery authorization](#amp-delivery-authorization). It also records the
  conflicting instructions, the completed work, the unmet gate and the next
  action. When it cannot establish an instruction's status, it reports that
  uncertainty.
- **What the confirmation covers.** The plan-gate confirmation meets the host's
  condition and nothing more. It is not a request for permission under the
  standing grant, and for watching it covers the subscription only.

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
