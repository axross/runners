@AGENTS.md

## Project gates within Claude Code

This entry file holds the Claude Code mechanics a session needs to meet the gates
[AGENTS.md](./AGENTS.md) routes to. The plan-gate confirmation, when a run asks
again, and this project's delivery rules are in
[Confirming Delivery at the Plan Gate in Claude Code](./docs/agent-work/host-permissions.md#confirming-delivery-at-the-plan-gate-in-claude-code).
The loop, its stages and its caps are in `loop-engineering`, and the review rules
are in [REVIEW.md](./REVIEW.md) and
[Development Workflow](./docs/agent-work/change-delivery.md).

How an injected instruction meets a gate is in
[Injected Instructions and Gates](./.claude/skills/loop-engineering/references/phase-progression.md#injected-instructions-and-gates),
and how an explicit request is recorded is in
[Scoped Operation Grants](./.claude/skills/loop-engineering/references/run-state-and-reporting.md#scoped-operation-grants).

Where a Claude Code session conditions opening a pull request or spawning a
subagent on the user's explicit request, that request must come from the current
conversation.

## Host Mechanics

- `AskUserQuestion` is the channel for every decision put to the human.
- A subagent has no `AskUserQuestion`.
  [Returning a Question You Cannot Ask](./.claude/skills/professional-behavior/references/asking-the-human.md#returning-a-question-you-cannot-ask)
  says what it returns.
- A post-push reviewer that the maintainer instructs is spawned with
  `isolation: worktree` on the spawn call itself.
  [Review Terms](./.claude/skills/loop-engineering/references/review-workflow.md#review-terms)
  states its other properties.
- Subagents run in the background. Their completion notification is how
  delegated work reports back, and the run resumes on it.

### Reviewer Instances

[Review Session and Thread Cleanup](./.claude/skills/loop-engineering/references/review-workflow.md#review-session-and-thread-cleanup)
owns what a run records and does for each review child. On this host:

- A close operation ends a reviewer instance so that it cannot be resumed, and
  keeps its history. A task row leaving the list or being dismissed from it
  changes only the list
  ([finished subagents](https://code.claude.com/docs/en/sub-agents#finished-subagents-in-the-panel-and-task-list),
  checked 2026-12-07). After a human's stop from `/tasks`, the host refuses the
  run's messages to the instance, and the human can resume it while its row is
  still in the subagent panel
  ([resume subagents](https://code.claude.com/docs/en/sub-agents#resume-subagents),
  checked 2026-12-07). Archiving a cloud session acts on the whole session and
  can be undone with Unarchive
  ([Claude Code on the web](https://code.claude.com/docs/en/claude-code-on-the-web#archive-sessions),
  checked 2026-12-07). None of these is a close operation. For `TaskStop`, see
  [Post-Push Review Route](./.claude/skills/loop-engineering/references/review-workflow.md#post-push-review-route).
- Once per run, the run reads the sub-agents documentation,
  `https://code.claude.com/docs/en/sub-agents#resume-subagents`, for an operation
  that closes a subagent, and records that locator with the check date. The
  cleanup section says what follows from the result, including when the
  documentation cannot be read or does not settle the question.
- The spawn description names the role and round, so an instance is identified by
  those. The agent id is a host handle that this host marks as not for
  user-facing text, and a task id is transient, so the run records neither and
  quotes neither to the human. The register records this departure as
  [the narrowed deviation](./docs/agent-work/skill-exceptions.md#deviation---reviewer-instances-are-recorded-without-the-agent-id).
  The fields to record are in the cleanup section and in
  [Semantic Run State](./.claude/skills/loop-engineering/references/run-state-and-reporting.md#semantic-run-state).
- At a stop, for an instance that is still running, the run inspects the pull
  request for a result it may already have posted, then stops the instance with
  `TaskStop`. The run does not wait on the
  human for this step, in any session type.

## Waiting on a Pull Request

[Waiting Bound](./.claude/skills/loop-engineering/references/post-push-review.md#waiting-bound)
owns the waiting rule: when a subscription is used and when it ends, and what the
run may schedule. [Waiting and Watching](./docs/agent-work/independent-review.md#waiting-and-watching)
holds this project's additions: the unsubscribe at a reported stop and the
handling of an instruction to keep watching. This section names the Claude Code
tools. The host provides two for a pull request's activity subscription:

- `mcp__claude-code-remote__subscribe_pr_activity` subscribes.
- `mcp__claude-code-remote__unsubscribe_pr_activity` unsubscribes.

These are the scheduling tools the waiting rule covers:
`mcp__claude-code-remote__send_later`, `mcp__claude-code-remote__create_trigger`,
`mcp__claude-code-remote__update_trigger`,
`mcp__claude-code-remote__fire_trigger`, `CronCreate`, `ScheduleWakeup`, and the
`/loop` skill. GitHub Actions scheduled workflows are unaffected, as Waiting and
Watching says.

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
