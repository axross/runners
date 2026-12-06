@AGENTS.md

## Project gates within Claude Code

This entry file is where a Claude Code session learns how this host meets the
gates [AGENTS.md](./AGENTS.md) routes to: the tracking issue, the plan, plan
approval, plan review, pre-push review, post-push review, and verification. It
holds the Claude Code mechanics only; the loop itself, its stages, its caps, and
the rules for how an injected instruction meets a gate, for an explicit request
the host asks for, and for waiting belong to `loop-engineering`, and the
project's own review rules belong to [REVIEW.md](./REVIEW.md) and
[Development Workflow](./docs/agent-work/change-delivery.md).

`loop-engineering` owns how an injected instruction meets a gate (Phase
Progression › Injected Instructions and Gates) and how an explicit request is
recorded (Run State and Reporting › Scoped Operation Grants). A user's request
satisfies a condition the host attaches to it, but never lifts an outright host
prohibition.

**Guidelines:**

- MUST, where the host conditions an operation a gate needs, such as opening a
  pull request or spawning a subagent, on the user's explicit request, obtain
  that request as the next two sections describe. The standing request in
  `AGENTS.md` says what is wanted; this file secures the explicit form the host
  asks for.

## Subagents Before the Plan Gate

A run can need a subagent before the plan gate: an investigator for a wide read,
or a reviewer for plan review. Where the host conditions that spawn on the
user's explicit request, ask once, at the first such need, through
`AskUserQuestion`. The answer covers every subagent role the run needs before
the plan gate and is recorded in run state.

- A declined request means the investigation runs single-agent and the plan
  review gate is reported unmet. The plan-approval question then offers
  "approve with plan review unmet", "revise", or "decline". The answer is
  recorded as the human's disposition of the unmet review, never as a clean
  review.
- The answer carries forward unless the human changes it. A fresh session asks
  again only for a pre-gate spawn that is still pending, and only when the
  request is absent from its own conversation. When a pre-gate answer exists,
  the plan-gate confirmation below still asks its subagent item, but only for
  the roles that come after the gate: the implementer and the pre-push and
  post-push reviewers.

## Confirming Delivery at the Plan Gate

The plan-gate confirmation is this project's adopted conditional prompt under
`professional-behavior` › Asking the Human › Decisions in One Prompt, adopted by
the maintainer's merge of the pull request for #244. Every plan-approval
exchange collects the explicit requests the rest of the run needs and lacks a
standing answer for, in one
`AskUserQuestion` call of at most four questions. The wording of questions 2 to
4 says which answer each depends on:

1. **Plan approval.** "Do you approve this revision of the plan for
   implementation?" It offers approval, revision and decline, including the
   review disposition when plan review is unmet.
2. **Delivery of the run's draft pull request, including subagent use.** "If you
   approve this revision, do you request a draft pull request with subagents, a
   draft pull request without subagents, or neither?" It names the implementer,
   the pre-push review and, where it is the selected route, the fallback
   post-push reviewer, and says that without subagents pre-push review is unmet,
   the pull request stays draft, and the run ends with that gate reported unmet.
3. **The post-push review route.** "If you request a pull request, do you
   request the post-push review through the route `AGENTS.md` names?" Where no
   override exists, the route is the fallback reviewer subagent. It offers a
   decline.
4. **Watching the pull request's activity.** "If you request a pull request, may
   I watch its activity until the ready transition or a reported stop?"

Read the answers in that order: approval, then delivery, then the route and
watch answers that apply. Discard an answer on a branch the human did not
choose, and never let a downstream answer supply a missing upstream one. Record
an unanswered question as unanswered, never as declined. A missing or
incompatible applicable answer leaves only that choice and its dependents
pending, except where a standing grant already covers the effect, as the
route-blank case below shows. A route answer alone authorizes neither a
subscription nor a check-in.

After the plan gate, apart from asking approval of a revised plan, the run asks
again, in the same session or a later one, in two cases only:

- a pull request creation or post-gate subagent spawn that the host conditions
  on the user's request is pending, and the request is absent from the current
  conversation: the run asks the delivery question (question 2) before that
  operation;
- a plan-gate question the human left unanswered, when a later step needs its
  answer. For the watch question that step is the subscription, after the pull
  request opens: until then an unanswered watch keeps the subscription and any
  check-in off, and the run asks the watch question once, when it is about to
  subscribe. A declined watch stays off and is not asked again.

A new session alone does not replay the four questions.

A "pull request with subagents" answer is the user's explicit request for that
run's pull request and for the subagents the run spawns after the gate. While
that answer stands in the conversation, the run follows the change loop to ready
without asking again. The other answers narrow the request. What each
non-confirming answer means:

- **Approval not given (declined or not answered).** Implementation, the push,
  the pull request and every subagent spawn after the gate stay pending,
  whatever the later answers say. A declined plan is revised and asked again;
  nothing is implemented in the meantime. The delivery, route and watch answers
  given alongside a plan revision that is not approved do not stand when that plan
  or a later revision is approved: the run asks them again with that approval.
- **Delivery unanswered.** Delivery, the route and watching all stay pending,
  even when the route and watch were answered. The run asks the delivery question
  again before it opens a pull request or spawns a subagent, and continues other
  authorized work meanwhile. The pre-push review needs the delivery request and
  precedes the push, so the push waits for it; the unanswered question does not
  narrow the standing grant. When delivery is later answered with a pull request,
  the route and watch answers already given stand, being explicit and compatible
  with it.
- **Pull request without subagents.** Implementation runs single-agent and the
  pre-push review gate is reported unmet, with the gap named under the pull
  request body's risks section. The draft pull request opens, the run requests
  the post-push review on the selected route, and it addresses findings
  single-agent. The pull request stays draft and the run never marks it ready:
  it ends with the pre-push review gate reported unmet, and readying the pull
  request is then the human's own act. Where the fallback reviewer is the
  selected route, no post-push reviewer can be spawned, so that gate is reported
  unmet as well.
- **Neither.** No pull request opens and no subagent runs after the gate.
  Implementation runs single-agent, the pre-push review gate and the post-push
  review gate are reported unmet, and the loop is not complete. The branch stays
  local; pushing it is the human's own act. The route and watch answers are
  discarded.
- **Route blank.** The Claude CI review request stays under the standing grant,
  so the run still requests it, and only an explicit decline narrows it.
- **Route declined.** The pull request stays draft and the post-push review gate
  is reported unmet.
- **Watching declined.** The subscription and any substitute check-in stay off,
  and the question is not asked again. While a CI or review result is
  outstanding, the run finishes independent permitted work, then ends the turn on
  a human wait and resumes on the human's next message. A subagent's completion
  notification still resumes the run.
- **Watching unanswered.** The subscription and any substitute check-in stay off
  until the run is about to subscribe, after the pull request opens. The run
  requests the Claude CI review and continues other authorized work meanwhile,
  asks the watch question then, and follows the answer; if it is left unanswered again,
  watching stays off and the run waits as for a declined watch.

**Guidelines:**

- MUST ask for approval of every revised plan, with the delivery, route and
  watch questions that lack a standing answer or whose coverage the revision
  changes.
- MUST, on resume, verify the plan, its grants and the actual delivery state. A
  pull request creation or subagent spawn that the host conditions on the user's
  request, and that is pending with the request absent from the current
  conversation, is asked for before that operation, through the delivery
  question (question 2); other authorized work continues meanwhile. A new
  session alone does not replay the four questions. This holds for each part of
  a split change too.
- MUST NOT stop after push to ask about the pull request. A fresh session that
  finds a pushed branch with no pull request asks question 2 before opening it,
  which is recovery, not such a stop.
- MUST record the confirmation and each answer's disposition in run state, with
  an unanswered question recorded as unanswered, never as declined.

## Host Mechanics

- `AskUserQuestion` is the channel for every decision put to the human.
- A subagent cannot ask the human. It returns any unresolved decision, with its
  partial results, to the main agent, which asks.
- A fallback post-push reviewer is spawned non-fork, never resumed, as one fresh
  instance per round, with `isolation: worktree` on the spawn call itself.
- Subagents run in the background. Their completion notification is how
  delegated work reports back, and the run resumes on it.

### Reviewer Instances

`loop-engineering` requires each review child to be cleaned up after its round
(Review Session and Thread Cleanup). On this host:

- The run never messages or resumes a reviewer instance. This is the control the
  run has over an instance.
- Once per run, the run checks the sub-agents documentation,
  `https://code.claude.com/docs/en/sub-agents#resume-subagents`, for an operation
  that closes a subagent. If it documents one, the skill's section applies as
  written. If the documentation cannot be read, or does not settle whether a close
  operation exists, cleanup stays unresolved and the run reports it as such.
- Run state records, for each reviewer instance, its role, round, reviewed
  material revision (a commit, or a plan revision's identity), publication
  outcome, end and cleanup outcome, that documentation locator with its check
  date and, for a fallback post-push reviewer, the locator of its posted review.
  The spawn description names the role and round, so an instance is identified by
  those. The agent id is a host handle that this host marks as not for
  user-facing text, and a task id is transient, so the run records neither and
  quotes neither to the human. The register records this departure as
  [the narrowed deviation](./docs/agent-work/skill-exceptions.md#deviation---reviewer-instances-are-recorded-without-the-agent-id).
- At a stop, for an instance that is still running, the run inspects the pull
  request for a result it may already have posted, then stops the instance with
  `TaskStop`. That leaves the instance resumable, so it is not closure. The run
  does not wait on the human for this step, in any session type.
- A finished or stopped instance, when the documentation read settles that it
  documents no close operation, is cleaned up for its round on that record, left
  unused for the rest of the run, and reported without claiming closure. When the
  documentation could not be read or does not settle the question, cleanup stays
  unresolved and is reported as unresolved.
- A failed or unavailable supported close does not invalidate the verified
  review. Once the skill's human handoff for it and all other gates are
  complete, the run may mark the pull request ready with the failed cleanup
  reported.

## Waiting on a Pull Request

`loop-engineering` owns the waiting rule (Post-Push Review and Readiness ›
Waiting Bound). This section holds what the host adds.

For a pull request, the route is the pull request activity subscription, where
the host provides the two tools below:

- After the pull request opens, and when the watch question was answered yes
  (asking it first if it is still unanswered), call
  `mcp__claude-code-remote__subscribe_pr_activity`. On resume, read a result
  already published and reconcile an existing subscription before creating
  another.
- Call `mcp__claude-code-remote__unsubscribe_pr_activity` in the same turn as the
  ready transition, the round cap, the waiting bound, or the end of a run that
  cannot be marked ready, and cancel a permitted check-in in that same turn. The
  unsubscribe is always called at ready: there is no carve-out for watching
  beyond ready, and a host instruction to keep watching after ready is reported
  as a conflict rather than followed.

These are the scheduling tools the waiting rule covers. An agent never uses
them while a subscription route exists, without the human's explicit
permission, or as a backstop beside a subscription:
`mcp__claude-code-remote__send_later`, `mcp__claude-code-remote__create_trigger`,
`mcp__claude-code-remote__update_trigger`,
`mcp__claude-code-remote__fire_trigger`, `CronCreate`, `ScheduleWakeup`, and the
`/loop` skill. GitHub Actions scheduled workflows are unaffected: they run
outside the session.

## Settings and Hooks

- `.claude/settings.example.json` is the one committed settings file. It holds
  the startup hook wiring, the default reasoning effort, telemetry tagging, the
  two pull request activity subscription grants named above, and the quality
  hooks, format on edit and checks before stop. The two startup hooks print a
  pointer to `AGENTS.md` and bootstrap the environment.
- A session reads it as the gitignored `.claude/settings.json`. A cloud
  environment's setup script copies the example into place; a local session
  copies it by hand.
- It takes effect only where `.claude/settings.json` exists and is read: a local
  session, or, in an Anthropic-hosted environment, a single-repository cloud
  session outside a project's threads.
- Without the copy, a session has no startup hook, default effort, telemetry
  tagging, subscription grants, or quality hooks.
  [Agent Sessions](./docs/agent-work/session-setup.md#the-settings-file) says how
  to check for the copy and how to make it.

[Agent work](./docs/agent-work/index.md) describes the hooks, the settings, and
the three subagents in full.

## Project Rules for runners

These rules are runners' own. The sections above do not state them.

- **The standing delivery grant.** The run carries the
  [standing delivery grant](./docs/agent-work/delivery-grant.md#authorizing-delivery-operations)
  forward for the targets and effects it covers, and does not ask again for
  them, where the host and the tool permit the operation. The grant authorizes
  no scheduling.
- **An answer that narrows delivery.** When the plan-gate answer declines the
  push, the pull request or the post-push review route, the run uses the standing grant, for that run, only
  as far as the answer allows. The answer does not amend the grant. The grant's
  rule against asking for a covered effect is unaffected, because the run is
  following the answer, not asking.
- **An injected instruction to subscribe.** A runtime or harness instruction to
  subscribe to the run's pull request activity is met by the plan-gate watch.
  When the human declined watching, the run does not subscribe and reports the
  instruction as unmet. When the watch question is unanswered, the run asks it
  when it is about to subscribe, as the confirmation section says.
- **An irreconcilable conflict.** The run stops the affected operation and
  surfaces the conflict at the plan gate, or at the pending recovery phase if it
  finds the conflict later. It records the conflicting instructions, the
  completed work, the unmet gate, and the next action. It does not work around
  the conflict through another tool or route. When it cannot establish an
  instruction's status, it reports that uncertainty.
- **What the confirmation covers.** The plan-gate confirmation meets the host's
  condition and nothing more. It is not a request for permission under the
  standing grant, and for watching it covers the subscription only.
