---
type: Procedure
title: Assign investigations, implementation and review
description: Qualify the actor and assignment for the host, route evidence to it and record an unavailable role.
---

# Assign investigations, implementation and review

## Subagents

Role selection depends on the actual host and assignment.
[Loop Engineering](../../.claude/skills/loop-engineering/SKILL.md) defines the
loop driver and owns checkpoint qualification, handoff and result contracts.
This repository checks in subagent definitions for Claude Code only: no
`.codex/` role definitions exist, and the Amp configuration is the
[quality-hooks plugin](./quality-hooks.md#amp-quality-hooks), which defines no roles. A Codex or Amp session qualifies whatever
its host exposes under
[Multiagent Orchestration's delegation contract](../../.claude/skills/multiagent-orchestration/references/subagent-delegation.md)
and records an unavailable role as below.

### Use Claude Code subagents

[`.claude/agents/`](../../.claude/agents/) holds this repository's three Claude
Code definitions, and it is the only home for any of them: an agent definition
is not a skill, so the skills CLI never carries it, and it never appears in
`skills-lock.json`. Their frontmatter configures Claude Code, not Amp.

`implementer.md` is the implementation-capable actor `loop-engineering`
delegates Code and Verify to. It pins `model: sonnet`, because a worker
inheriting the session's model runs at the main actor's cost and defeats the
point of delegating. Local results return to the parent; publication is not
delegated merely by choosing this actor. It states its delivery boundary, that
commits stay local and pushing and publishing belong to whoever asked, in its
own prose rather than by withdrawing a tool.

`reviewer.md` is the reader for the plan and pre-push reviews. It denies
exactly two things, editing and spawning, which are the Edit, Write, and
NotebookEdit tools and the Agent tool, and nothing else. Widening that deny-list
is the tempting mistake and MUST be resisted: judging a change means confirming
what was asked and not only what was written, which reaches the issue, the
plan's artifacts, and the documentation behind a factual claim. A reviewer that
cannot reach one of those does not fail to start; it returns a report short by
exactly those checks, and an under-equipped review reads exactly like a clean
one. The denial covers editing tools and nested spawning, not every possible
shell write. Without an assignment that names the instance as a round's
post-push review and carries the pull request, the round number, the head
commit, and the author's checkout path, it returns its report privately and
posts nothing; with one, its prose permits one COMMENT-type review. No standing
route issues that assignment on this project, because the post-push review on
every host is the route `AGENTS.md` names. Only a review session the maintainer
instructs for the run could, as
[the post-push review](./independent-review.md#the-post-push-review) states, so
an instance used for the pre-push review is never the post-push review.

The limits on a `reviewer` instance, whether it serves plan review or the
pre-push review, are of two kinds. Its definition declares, and Claude Code
documents enforcing, one set: the Edit, Write, NotebookEdit, and Agent denial.
No review round here has confirmed that enforcement yet. Every other limit is
instruction-only:

- no shell write to the repository and no commit;
- no push and no merge;
- no approve or request-changes verdict;
- no GitHub write;
- no starting or messaging of other actors through a route other than the Agent
  tool, such as a session-starting or messaging tool;
- no posting unless the assignment names the instance as a round's post-push
  review and carries the pull request, the round number, the head commit, and
  the author's checkout path, the condition the definition's posting permission
  carries; the host does not enforce that the condition holds.

The definition leaves GitHub write tools and session-starting and messaging tools
undenied, because a deny-list naming some connectors' tools would not cover the
others and the reader still needs the shell and the tracker to read the change.
The accepted exposures follow from that:

- An instance holds the session's GitHub write access and every tool other than
  the four its definition denies, so the instruction-only limits bind only as far
  as the assignment and the definition instruct.
- An instance raises permission prompts in the authoring session, where an answer
  that lasts for the session also applies to the authoring conversation, and
  where a "don't ask again" answer for a Bash command, a web fetch domain, or web
  search is saved to the repository's `.claude/settings.local.json` and applies to
  later sessions and their subagents anywhere in this repository, as Claude
  Code's [permissions documentation](https://code.claude.com/docs/en/permissions)
  states.

`investigator.md` is the reader for a payload the main actor needs only one
conclusion from: a log, a long thread, a wide search across files or history, a
file tree. It returns a conclusion and a locator precise enough to go back to the
source, never the payload itself. Like the reviewer, it denies editing and
spawning, and it decides nothing the material does not itself settle, sending an
unresolved judgment call back to whoever asked. It is not required for an exact
local lookup or when the host prohibits that delegation purpose.

Each of these exists to keep some context out of the main actor's own: the
implementer so it does not inherit the planning phase's accumulated context, the
reviewer so it does not inherit the implementer's reasoning state, and the
investigator so a large payload never enters the main actor's context at all.
All three run Sonnet. The implementer and the investigator declare
`effort: high` and the reviewer declares `effort: xhigh`. The investigator runs
at `high` rather than a lower level because its output is a judgment the main
actor cannot check without re-reading the payload it delegated away; the
maintainer approved that default in the plan for
[issue #1](https://github.com/axross/runners/issues/1). Each level is reported
as declared, not measured. A declaration alone does not verify
what a worker ran; report declared settings separately from evidence of it under
[Loop Engineering's Model and Effort Certainty contract](../../.claude/skills/loop-engineering/references/run-state-and-reporting.md).

[Multiagent Orchestration's delegation contract](../../.claude/skills/multiagent-orchestration/references/subagent-delegation.md) states how a
configured actor qualifies and when delegating to it is the default. Parent
implementation is valid only when delegation is unavailable or disallowed.
Loop Engineering's [Phase Progression](../../.claude/skills/loop-engineering/SKILL.md#phase-progression),
[Execute and Verify](../../.claude/skills/loop-engineering/references/phase-progression.md#execute-and-verify),
and [Independence](../../.claude/skills/loop-engineering/references/post-push-review.md#independence)
sections state that neither parent implementation nor an unavailable role, such
as one whose definition was deleted, weakens a gate, verification and the
post-push review included.
Without the implementer, the loop delegates to a generic agent or runs
single-agent. If no qualifying reviewer is available at the pre-push checkpoint,
the review gate remains unmet rather than being skipped or satisfied by the
main actor. [Loop Engineering](../../.claude/skills/loop-engineering/SKILL.md)
never makes the driver its own reviewer.
Without the investigator, the main actor reads the payload itself.

[Loop Engineering's pre-push review contract](../../.claude/skills/loop-engineering/references/pre-push-review.md#checkpoint-qualification)
states when the review applies, what a qualifying reader needs, and what to
record when none qualifies. Its
[Finding Ledger](../../.claude/skills/loop-engineering/references/pre-push-review.md#finding-ledger) and
[Round Cap](../../.claude/skills/loop-engineering/references/pre-push-review.md#round-cap) sections state how the reader's
findings and the round limits are handled.
[The draft-delivery exception](./change-delivery.md#deliver-a-draft-when-pre-push-review-is-unavailable)
states what delivery the no-qualifying-reader outcome permits.

Loop Engineering's [Material Fidelity](../../.claude/skills/loop-engineering/references/implementation-package.md#material-fidelity)
section covers what the judging actor reads itself. Route large material wanted
only for one conclusion to the investigator when its invocation is permitted;
otherwise read it directly. When only part of a payload is needed at exact
fidelity, narrow the read at the tool call rather than asking an intermediary
to summarize it.

An investigator assignment MUST name a bounded target that may widen when the
answer requires it, one question answerable as an enumeration or yes/no, and the
required answer shape; the
[Delegation Matrix](../../.claude/skills/multiagent-orchestration/references/subagent-delegation.md#delegation-matrix) states what a
reader returns. Include a quotation only when the conclusion needs exact
wording. Do not ask for a source
dump, a full summary, further-investigation proposals, or exploration outside
what the question requires. The reader MUST read as much as settling the answer
takes. Callers MUST NOT impose arbitrary read budgets, token caps, or tool-call
caps; unresolved material is reported, not guessed at to fit a budget.

A routine update, exact locator or ordinary review finding can return without
another review. Before handing back a substantive investigation conclusion,
plan, option set or comparable requested non-code deliverable, or using it
for dependent work, obtain qualifying independent review of the current output under
[Professional Behavior's Reviewing Deliverables](../../.claude/skills/professional-behavior/references/reviewing-deliverables.md).
The handoff's substance, not the name of the role, determines whether the
review applies.

### Record an unavailable role

Report role or tool unavailability and its evidence using
[Loop Engineering's assignment result contract](../../.claude/skills/loop-engineering/references/implementation-package.md).
For an active change loop, also use its
[recoverable run-state contract](../../.claude/skills/loop-engineering/references/run-state-and-reporting.md).
Distinguish these cases:

- The host cannot discover or invoke the definition.
- The host's tool is absent or ineligible for the assignment.
- The host refuses the spawn.
- No role matches the assignment.
- Assignment material is missing.

[Multiagent Orchestration's delegation contract](../../.claude/skills/multiagent-orchestration/references/subagent-delegation.md) and
[assignment contracts](../../.claude/skills/loop-engineering/references/implementation-package.md) state how a generic worker
qualifies and what the caller does otherwise. On Claude Code, a missing or
refused `reviewer` does not determine the qualification of a later checkpoint.
If no qualifying reader remains at the pre-push checkpoint, apply
[the draft-delivery exception](./change-delivery.md#deliver-a-draft-when-pre-push-review-is-unavailable)
under its separate publication conditions. The
[Claude CI review](./claude-ci-review.md#claude-ci-review-from-claude-code) proceeds independently. A CLI
agent or persistent thread MUST NOT be used to bypass a missing role or a
prohibited purpose. For unavailable research, plan, or design review, the driver
MUST use
[Loop Engineering's non-complete human handoff](../../.claude/skills/loop-engineering/references/plan-review.md).
Multiagent Orchestration's [Integration Boundary](../../.claude/skills/multiagent-orchestration/references/coordination-and-recovery.md#integration-boundary) covers
delivery responsibility, and the post-push review follows
[the host mapping for post-push review](./independent-review.md#the-post-push-review).
