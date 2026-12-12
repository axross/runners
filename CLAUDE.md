@AGENTS.md

## Project gates within Claude Code

This entry file holds the Claude Code mechanics a session needs to meet the gates
[AGENTS.md](./AGENTS.md) routes to. The plan-gate confirmation, when a run asks
again, and this project's delivery rules are in
[Confirming Delivery at the Plan Gate in Claude Code](./docs/agent-work/host-permissions.md#confirming-delivery-at-the-plan-gate-in-claude-code).
Before planning, assigning work or editing a change, load
[Loop Engineering](./.claude/skills/loop-engineering/SKILL.md) for the checkpoints and
[Multiagent Orchestration](./.claude/skills/multiagent-orchestration/SKILL.md) for assignments. The review rules are in [REVIEW.md](./REVIEW.md) and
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
  Use the [post-push child brief](./.claude/skills/multiagent-orchestration/references/review-sessions.md#post-push-routes-that-create-a-review-child) for that assignment.
  The usual [Claude CI route](./docs/agent-work/claude-ci-review.md#claude-ci-review-from-claude-code) uses the workflow’s posted review.
- Subagents run in the background. Their completion notification is how
  delegated work reports back, and the run resumes on it.

### Reviewer Instances

The run follows
[Review Session and Thread Cleanup](./.claude/skills/multiagent-orchestration/references/review-sessions.md#review-session-and-thread-cleanup).
On this host, the section's rule for a child that has only completed or stopped
applies, because the host documents no operation that ends, closes or archives
an individual subagent. The rest of this section records how:

- **The dated premise.** As of 2026-12-07,
  [the subagent documentation](https://code.claude.com/docs/en/sub-agents#resume-subagents)
  describes no operation that ends, closes or archives an individual subagent
  spawned through the Agent tool. The page mentions `shutdown_request` only as a
  team-protocol message that requires agent teams, and a reviewer is not a
  teammate.
  - A finished subagent remains resumable. One stopped with `TaskStop` is
    resumable once its stopped run has exited.
  - `x` in `/tasks` stops a running subagent. That is a user stop, and Claude's
    messages to it are refused. On a subagent that is not running, `x` only
    dismisses its row. The documentation describes neither as ending the
    instance.
  - Archiving a cloud session acts on the whole session and can be undone with
    Unarchive
    ([Claude Code on the web](https://code.claude.com/docs/en/claude-code-on-the-web#archive-sessions),
    checked 2026-12-07).
  - Stopping or dismissing an instance is therefore not closing it.
- **When the rule is applied.** The run re-reads that locator. If the page now
  documents a close operation, the run follows the installed close and handoff
  rules. If the page is unreadable, the section's rule for uncertain capability
  applies.
- **Recording.** The spawn description names the role and round. Run state
  records each review attempt by role, round and reviewed commit, as a label
  only, alongside what that section requires recording.
- **No identifier recorded.** Run state is posted where anyone who can read the
  repository can read it, so no handle goes in it. In cloud sessions the host's
  Agent tool results also mark the agent id as not for user-facing text. In every
  session type the run records neither the agent id nor a task id and quotes
  neither to the human.
- **At a stop.** For an instance that is still running, the run inspects the pull
  request for a result it may already have posted, then stops the instance with
  the non-waiting `TaskStop`, without waiting on the human, in any session type.
  `TaskStop` applies only to a handle that this session's spawn returned.

The rest of that section applies as installed.

## Waiting on a Pull Request

[Waiting Bound](./.claude/skills/loop-engineering/references/post-push-review.md#waiting-bound)
owns the waiting rule: when a subscription is used and when it ends, and what the
run may schedule. [Waiting and Watching](./docs/agent-work/independent-review.md#waiting-and-watching)
holds this project's additions: the per-run consent and the states of a watch
answer that is not a yes, the unsubscribe at a reported stop and the handling of
an instruction to keep watching. This section names the Claude Code tools. The host provides two for a
pull request's activity subscription:

- `mcp__claude-code-remote__subscribe_pr_activity` subscribes, only once the
  human has consented to the watch for this run, and after the run reconciles any
  subscription that run state already records, so that it creates no second one.
- `mcp__claude-code-remote__unsubscribe_pr_activity` unsubscribes, and the run
  calls it at once when the human withdraws consent.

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
