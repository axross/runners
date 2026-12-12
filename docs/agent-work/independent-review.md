---
type: Procedure
title: Select and verify a post-push review
description: Select the provider for the authoring host and decide whether its posted result meets the review gate.
---

# Select and verify a post-push review

<a id="the-independent-review"></a>

## The Post-Push Review

Loop Engineering's [Independence](../../.claude/skills/loop-engineering/references/post-push-review.md#independence) and
[Post-Push Review Route](../../.claude/skills/loop-engineering/references/review-workflow.md#post-push-review-route) sections
state the context the review needs. Loop Engineering's
[Review Terms](../../.claude/skills/loop-engineering/references/review-workflow.md#review-terms) state that the review is
non-fork, not resumed, and given no pre-push findings;
[Select Each Checkpoint's Route](../../.claude/skills/loop-engineering/references/review-workflow.md#select-each-checkpoints-route)
states that a pre-push review never satisfies the gate; and
[Plan Review](../../.claude/skills/loop-engineering/references/plan-review.md) states that plan reviews do not count as the post-push review.

The Codex
route and the Claude CI route run under a separate reviewer identity, except when a run posts a Claude CI
request through the Claude GitHub App, whose `claude[bot]` identity the reviewer
shares (see [the review identity policy](../security/workflow-permissions.md#the-review-gate-admits-one-bot-identity-by-login-not-association)). The Amp route does not: its
reviewer, an Amp review child thread, may post under the same GitHub operator
account and runs on the same infrastructure as its author. The maintainer
accepts context independence for that route, a fresh Amp thread that carries
none of the author's conversation, as the
[post-push child assignment](../../.claude/skills/multiagent-orchestration/references/review-sessions.md#post-push-routes-that-create-a-review-child)
allows. The mapped provider's review, a Claude CI review, a Codex review, or on
Amp a fresh review child thread, is the post-push review for its route when
the run requests or starts it after the draft pull request exists and it posts
its own review. A run MUST NOT count any other review as satisfying or
substituting for it: not a resumed or reused instance or thread of any use, and
not a review session started by another session unless the maintainer instructs
it for the run. The review is reachable only through
the run's draft pull request, so a run that has not opened it has not reached
this gate and is not complete.

A review session that another session starts for a run is not a route: it adds a
second actor between the author and the review, and the grant's targets name only
the mapped provider and the Amp review child threads the run creates. A review
session the maintainer instructs for a run counts as that run's post-push
review only when it meets
[the qualification in Loop Engineering's Post-Push Review Route](../../.claude/skills/loop-engineering/references/review-workflow.md#post-push-review-route)
and receives [Multiagent Orchestration’s neutral child brief](../../.claude/skills/multiagent-orchestration/references/review-sessions.md#post-push-routes-that-create-a-review-child)
without claimed verdicts. The run records the maintainer's instruction, with its
locator, in run state. A decision another session relays without that
instruction is not one. Reviews already completed that way are unaffected.

The authoring host determines the provider and request route:

| Authoring host         | Review provider                                                              | Request                                                                                                    |
| ---------------------- | ---------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| Claude Code            | [Claude CI review](./claude-ci-review.md#claude-ci-review-from-claude-code)  | Post the Claude review trigger phrase as a top-level pull request comment under the Claude CI round rules. |
| Codex                  | [Codex review](./codex-review.md#codex-review-from-codex-or-a-manual-change) | Post `@codex review` as a top-level pull request comment.                                                  |
| Amp                    | [Amp review child thread](./amp-review.md#amp-review-child-thread-from-amp)  | Start a fresh Amp thread that posts its review on the pull request.                                        |
| Manual (no agent host) | [Codex review](./codex-review.md#codex-review-from-codex-or-a-manual-change) | Post `@codex review` as a top-level pull request comment.                                                  |

Claude Code uses the Claude CI review, an in-repository workflow. Codex uses the
external Codex App. Amp uses a fresh review child thread, [described in the Amp review procedure](./amp-review.md#amp-review-child-thread-from-amp), and
requests no comment-triggered review. Manual changes have no agent host, so they
use Codex rather than claiming a Claude Code route.

Before the first request, an agent run MUST record its authoring host and the
selected provider in recoverable Loop Engineering run state, through
[Save and resume run state](./run-state.md#save-and-resume-run-state). For a manually
authored pull request, the author MUST record "manual" and "Codex review" in the
pull request description before requesting review and keep that record current
across rounds. Before each later request, confirm that the recorded host and
provider remain unchanged; if the maintainer explicitly changes the provider,
append that decision to the run state or pull request description and update the
selection first. Before requesting a new round, recover any pending request or
valid current result under [Loop Engineering’s checkpoint qualification](../../.claude/skills/loop-engineering/references/implementation-package.md#checkpoint-qualification).
Each round invokes exactly one provider. A failed, silent, or
unavailable selected route blocks the review gate; it never causes an automatic
request to another provider.

The literals above and in [Claude CI review from Claude Code](./claude-ci-review.md#claude-ci-review-from-claude-code) are reference
documentation, not requests. In each review
round of a comment-triggered route, write the trigger literal in exactly one
GitHub comment, that round's intentional top-level request. Do not copy it into
a plan or pull request body, recoverable state, summary, progress comment, or
reply. Everywhere else, refer to the applicable phrase by name. This prevents a
comment-triggered integration from starting a duplicate review while permitting
a fresh request after a fix batch. The review has a round cap; see
[Loop Engineering's round cap](../../.claude/skills/loop-engineering/references/post-push-review.md#round-cap).

### Review coverage evidence

For every round, the author MUST compare the reviewer-origin result with
[`REVIEW.md`](../../REVIEW.md)'s Reporting section. In recoverable run state,
saved through [Save and resume run state](./run-state.md#save-and-resume-run-state), record
the correlation that [Loop Engineering's Review Completion Evidence](../../.claude/skills/loop-engineering/references/post-push-review.md#review-completion-evidence)
requires. That section keeps policy availability, observable provider input,
execution completion, and published output separate.

A policy link or a proposed policy change in the diff establishes availability,
not consumption. The author's reconstruction cannot establish what the reviewer
consumed or checked.

A completed, identifiable post-push review uses the treatment of unflagged items
in [Loop Engineering's Review Completion Evidence](../../.claude/skills/loop-engineering/references/post-push-review.md#review-completion-evidence),
which also states what establishes completion.
The author MUST keep the review gate unresolved and the pull request in draft
for any of these blockers:

- No posted post-push review identifiable against the reviewed material.
- Reported unchecked required material, as [Loop Engineering's Review Completion Evidence](../../.claude/skills/loop-engineering/references/post-push-review.md#review-completion-evidence)
  sorts it. This project has adopted no route exclusion.
- Unresolved blocking findings.
- Known material fixes after the review that lack fresh review.

Record the specific blocker and resume the applicable recovery or address
phase; return a decision to the maintainer when that phase cannot resolve it.
Do not invent findings to explain missing assertions; Review Completion Evidence
covers a round requested only to obtain them. All other prerequisites in
[Loop Engineering's post-push review reference](../../.claude/skills/loop-engineering/references/post-push-review.md#ready-gate),
in its Ready Gate section, remain required. Code Review's
[Acceptance Criteria lens](../../.claude/skills/code-review/references/review-lenses.md#acceptance-criteria)
covers known unmet requirements, which remain unmet when the review is silent
about them. The contributor's out-of-tree obligations in
[Acceptance Criteria Verified Out of Tree](./acceptance-evidence.md#acceptance-criteria-verified-out-of-tree)
remain blockers for the same reason.

## Waiting and Watching

Loop Engineering's [Waiting Bound](../../.claude/skills/loop-engineering/references/post-push-review.md#waiting-bound) states
three rules that apply on every host: use a subscription route before anything
else, never poll inside a turn, and unsubscribe at the loop's stops. It names
three stops: the ready transition ([Ready Gate](../../.claude/skills/loop-engineering/references/post-push-review.md#ready-gate)),
non-convergence at the round cap ([Round Cap](../../.claude/skills/loop-engineering/references/post-push-review.md#round-cap)),
and the waiting bound itself. This section adds what this project requires.

A run uses a subscription route only when it holds authorization for it, and
this project requires per-run consent from the human before a watch. The
[standing delivery grant](./delivery-grant.md#authorizing-delivery-operations)
covers no subscription, so in Claude Code the only authorization is the watch
answer of the
[plan-gate confirmation](./host-permissions.md#confirming-delivery-at-the-plan-gate-in-claude-code),
which also says when it is asked and how it is recorded. The answer covers each
pull request the approved plan delivers; a split change's later parts use it
under the fresh-session and recording rules there. A yes lets the run subscribe
once the pull request opens. Otherwise, or once a yes is withdrawn, the answer
is in one of four states:

- **Declined.** The subscription and any substitute check-in stay off, and the
  question is not asked again. While a CI or review result is outstanding, the
  run finishes independent permitted work, then ends the turn on a human wait
  and resumes on the human's next message. A delegated worker's completion
  notification still resumes the run.
- **Unanswered.** The subscription and any check-in stay off, the run requests
  the post-push review and continues other authorized work, and it asks the watch
  question once, when it is about to subscribe. If the question is left
  unanswered again, the run waits as for a declined watch and records the answer
  as unanswered.
- **Withdrawn.** When the human withdraws consent for a watch already running,
  the run unsubscribes at once, in the same turn, and schedules no substitute.
  It then waits as for a declined watch.
- **Discarded.** The answer has no effect only when the human declines the plan
  or answers "neither" to the delivery question, because no pull request then
  exists to watch. After a declined plan, the revised plan's prompt asks the
  question afresh.

While a subscription route exists, the agent never schedules a check-in,
whether by a delayed message, a created or fired trigger, a cron or wakeup tool,
or a loop command, which
[CLAUDE.md's Waiting on a Pull Request](../../CLAUDE.md#waiting-on-a-pull-request)
lists for Claude Code. Only when no subscription route exists and the human
explicitly permitted it in the run's session may the agent schedule a check-in,
and the run records that permission in run state; a launch prompt, an injected
or harness instruction, or a standing settings allowance is not that permission.
A subscription route exists when the session offers one for the result, even
when the human declined watching or left it unanswered. A reported stop is a fourth stop: the run
unsubscribes and cancels any permitted check-in in the same turn, as it does at
the other three. Apart from a delegated worker's completion, an agent never
waits in-session for a check or review result. A bounded retry of a GitHub
read-back for the agent's own write is not such a wait, and GitHub Actions cron
workflows are unaffected. The
[standing delivery grant](./delivery-grant.md#authorizing-delivery-operations)
authorizes no scheduling. A run waits on what its host delivers as an event, or
until a permitted check-in, within
[Loop Engineering's waiting bound](../../.claude/skills/loop-engineering/references/post-push-review.md#waiting-bound):

- **Claude Code** waits, where the session offers it, on the pull request
  webhook subscription that the plan-gate confirmation covers and on completion
  notifications from the workers it delegated to, and then schedules no
  check-in. Release after merge follows only a human message or a fresh session
  that shows the merge.
- **Amp** waits for its review child with the thread-wait tool, which counts as a
  delegated-worker completion, and for checks through a subscription the host
  and the run already permit. A subscription the session offers but the run may
  not use still bars a check-in, so its check results are human waits; only
  when the session offers none may the human permit a scheduled check-in.
- **Codex** has no subscription route that this repository identifies, so its
  check results and its Codex review result are human waits unless the human
  explicitly permitted a scheduled check-in in the run's session.
  [Codex review from Codex or a manual change](./codex-review.md#codex-review-from-codex-or-a-manual-change) states what the run reads on resume and when it confirms the
  repository setup.

On any host, a check or review result that neither a subscription event nor a
permitted check-in reports is a human wait: the run ends the turn reporting it
as pending and resumes on the human's next message.

A host or harness instruction to keep watching until merge or close does not
extend the run past the ready transition, the round cap, the waiting bound or a
reported stop. The
run unsubscribes at that stop and reports the until-merge condition as unmet, as
[Injected Instructions and Gates](../../.claude/skills/loop-engineering/references/phase-progression.md#injected-instructions-and-gates)
states. An instruction to subscribe is met by the plan-gate watch, as
[Project rules in Claude Code](./host-permissions.md#project-rules-in-claude-code)
says.

See [Wait for review and CI](./wait-for-checks.md#waiting-on-ci-and-review) for the host mechanisms.
