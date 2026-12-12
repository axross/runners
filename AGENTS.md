# AGENTS.md

## Project Overview

- **runners** holds generic GitHub Actions self-hosted runner images, the
  `marshal-cli` library under `cli/` that runs them, and Marshal, the app under
  `app/` that runs that library's resident agent; the WSL 2 host configuration
  for Claude Code Remote Control and Amp runner agent hosts is still planned. It
  is being extracted from the runner setup of a private application repository,
  in steps. [README.md](./README.md) introduces the project and its current
  status, and [Development Setup](./docs/operations/development-setup.md) owns
  setup. [Directory Structure](./docs/conventions/directory-structure.md) owns
  the layout and the technologies, including the toolchain and the format and
  lint tools.
- [Testing](./docs/conventions/testing.md) is the authoritative record of this
  project's check commands. It is not a skill, so skill discovery never
  surfaces it on its own.
- This project's own conventions, operational procedures, and product
  specifications live under [docs/](./docs/index.md) — see
  [Routing a Change](#routing-a-change). Skill discovery never surfaces those
  either. [The engineering index](./docs/index.md) groups them by subject, and
  [the placement convention](./docs/conventions/documentation.md#choose-the-owning-subject)
  says where to put a new or moved claim.
- **Every skill under `.claude/skills/` is installed, not written here.** They
  come from a shared skills library and are copied in with the skills CLI;
  [`skills-lock.json`](./skills-lock.json) records what is installed. A
  hand-edit to one is discarded by the next install; see
  [Agent Skills](./docs/agent-work/skill-installation.md) for the library, how
  the skills are refreshed, and how a wrong or missing rule is routed.
- This repository is public, so its GitHub Actions CI and review jobs run on
  GitHub-hosted runners only, never on a self-hosted one.
- This project's fixed agent-comment marker is `<!-- ai-agent -->`. The marker
  `<!-- agent -->` is retired: it is still recognized in history and never
  written.
  [GitHub Operation](./.claude/skills/github-operation/references/identity-and-targets.md#attribute-comments-without-inventing-a-bot)
  owns how an agent comment is marked and recognized.
- This repository's default branch is `main`, which agents never push to
  ([Delivery Defaults](./.claude/skills/loop-engineering/references/phase-progression.md#delivery-defaults)).
  Work on a branch named `issue-<N>-…` or `noissue-…` under
  [Branches and Merging](./docs/agent-work/branches.md#branches-and-merging) as
  adopted on the default branch, not an unmerged amendment, and leave merging to
  the maintainer, `@axross`.
- Repository artifacts — code, code comments, commit messages, issues, pull requests, reviews, and documentation — are written in English; the conversation with the human follows the language of the human's latest message.
- Each issue and pull request a run creates in this repository includes the
  authenticated operator in its assignees, unless the human explicitly specifies
  different ownership or no assignment. The run verifies that ownership
  immediately after creation and again before marking a pull request ready or
  reporting delivery complete; pending or unknown required ownership leaves
  delivery incomplete. [GitHub Operation](./.claude/skills/github-operation/SKILL.md)
  states how to assign and read back.

## Routing a Change

[docs/index.md](./docs/index.md) says which document holds what; this table
names the specific document for a kind of change this project already
distinguishes, so a session does not have to open the index for one of these.

| Kind of change                                                          | Document                                                                                                                                 |
| ----------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| A project run-script command                                            | [README.md](./README.md)                                                                                                                 |
| Choosing or running a check                                             | [docs/conventions/testing.md](./docs/conventions/testing.md)                                                                             |
| The change loop or branch governance                                    | [docs/agent-work/change-delivery.md](./docs/agent-work/change-delivery.md), [docs/agent-work/branches.md](./docs/agent-work/branches.md) |
| Where a run's state is stored, or how a run resumes                     | [docs/agent-work/run-state.md](./docs/agent-work/run-state.md)                                                                           |
| Installing or refreshing a skill                                        | [docs/agent-work/skill-installation.md](./docs/agent-work/skill-installation.md)                                                         |
| How an agent session starts, its hooks, its subagents, or its telemetry | [docs/agent-work/index.md](./docs/agent-work/index.md)                                                                                   |
| Adding, renaming, or correcting a document under `docs/`                | [docs/conventions/documentation.md](./docs/conventions/documentation.md)                                                                 |
| Where a file goes, or what a technology is                              | [docs/conventions/directory-structure.md](./docs/conventions/directory-structure.md)                                                     |
| A trust boundary, a secret, or the dependency surface                   | [docs/security/index.md](./docs/security/index.md)                                                                                       |
| The `marshal-cli` library or its resident agent                         | [docs/marshal-cli/index.md](./docs/marshal-cli/index.md)                                                                                 |
| The Marshal app                                                         | [docs/marshal/index.md](./docs/marshal/index.md)                                                                                         |
| A runner host                                                           | [docs/runner-hosts/index.md](./docs/runner-hosts/index.md)                                                                               |
| A release                                                               | [docs/releases/index.md](./docs/releases/index.md)                                                                                       |

## Response Approach

For a code or documentation change, enter the intended runners checkout and read
its scoped AGENTS.md before planning, delegating, or editing, including when the
request names a skill or asks to continue an issue. For launch examples, see
[Agent Sessions](./docs/agent-work/session-setup.md#starting-codex-in-the-intended-checkout).

Load capabilities by task instead of applying every change gate to read-only
work:

- MUST load [Professional Behavior](./.claude/skills/professional-behavior/SKILL.md) first in every session, including read-only questions and investigations.
- MUST load [Software Development](./.claude/skills/software-development/SKILL.md) when a task touches the project.
- MUST load [Code Maintainability](./.claude/skills/code-maintainability/SKILL.md) before a comment or a doc-comment is written or kept, rather than relying on the skill's own trigger words to fire for a session that is only writing a comment.
- For code or documentation changes, MUST load [Loop Engineering](./.claude/skills/loop-engineering/SKILL.md) and [Multiagent Orchestration](./.claude/skills/multiagent-orchestration/SKILL.md) before planning, assigning work or editing. Loop Engineering selects the checkpoints and review routes. Multiagent Orchestration qualifies and briefs the actors at those checkpoints. Standalone read-only work follows the host’s actor and read routing.
- MUST read [Development Workflow](./docs/agent-work/change-delivery.md) for project changes or tracking issue management, including integration reports.
- MUST load each matching skill's body, not act from its discovery description alone. Domain skills govern their subject, not host tool selection.
- MUST read [README.md](./README.md) and the relevant command guide it links before running project commands. Software Development owns the procedure when a command is undocumented.
- MUST read [docs/index.md](./docs/index.md) when a task depends on project terminology, behavior, conventions, or past decisions, then follow only the relevant routes.
- MUST put a decision the maintainer owns — such as scope, product behavior, an architecture choice, a finding disposition, an additional review round, or a plan approval — to the maintainer through its host's dedicated question mechanism whenever the session exposes an eligible one, however the session was started.
- MUST read [Asking the Maintainer](./docs/agent-work/maintainer-decisions.md#asking-the-maintainer) when a session holds a maintainer decision, was launched by another session, or launches one.

[Development Workflow](./docs/agent-work/change-delivery.md) owns the gates.
This agreement is the maintainer's standing request that every change run
deliver through its required verification and the
[post-push review selected for its host](./docs/agent-work/independent-review.md),
then reach ready or a reported stop naming an unmet gate, without a further
prompt.

This agreement is also the maintainer's standing request that each change run delegate
investigation, implementation, and the plan and pre-push reviews as
[Multiagent Orchestration's delegation matrix](./.claude/skills/multiagent-orchestration/references/subagent-delegation.md#delegation-matrix)
sets out. Qualify the assignment under [Agent sessions](./docs/agent-work/delegate.md#subagents)
and the current host’s tool conditions. Where the host requires an explicit
request, obtain it as the host's entry file states. The matrix grants no authorization. A run records a role that
is unavailable or refused. For post-push review, use the host route below.

## Host and delivery routing

Choose guidance from the actual session and the changed surface:

- **Claude Code:** [CLAUDE.md](./CLAUDE.md) is the entry file for how this host
  meets the project's gates, and [Agent work](./docs/agent-work/index.md)
  covers startup, hooks, and the subagents.
- **Amp:** follow the runtime's current tool contracts. Before any delivery
  effect, and whenever a task arrives framed as "make changes, commit, and
  push", MUST follow
  [Amp delivery authorization](./docs/agent-work/host-permissions.md#amp-delivery-authorization).
  Consult [Agent sessions](./docs/agent-work/quality-hooks.md#amp-quality-hooks)
  for the quality-hooks plugin,
  [the plan-gate confirmation for archiving review child threads](./docs/agent-work/host-permissions.md#confirming-review-thread-cleanup-at-the-plan-gate-in-amp),
  and
  [its environment provisioning](./docs/agent-work/session-setup.md#amp-environment-provisioning)
  for the `.agents/setup` script.
- **Codex, and changes made without an agent:** follow the runtime's current
  tool contracts. Before any delivery effect, and whenever a task arrives framed
  as "make changes, commit, and push", MUST follow
  [Codex delivery authorization](./docs/agent-work/host-permissions.md#codex-delivery-authorization).
- **GitHub:** load [GitHub Operation](./.claude/skills/github-operation/SKILL.md)
  for every read and write, and [Development Workflow](./docs/agent-work/change-delivery.md)
  for this repository's
  [review choices](./docs/agent-work/independent-review.md#the-post-push-review),
  [branch governance](./docs/agent-work/branches.md#branches-and-merging), and
  [delivery grant](./docs/agent-work/delivery-grant.md#authorizing-delivery-operations).
- **Post-push review override, Claude Code sessions:** use the review trigger
  phrase `@claude review`, posted as one top-level comment on the pull request,
  for the post-push review. The workflow matches the phrase anywhere in a body,
  so write it nowhere else. See
  [The Post-Push Review](./docs/agent-work/independent-review.md#the-post-push-review).
- **Post-push review override, Codex sessions, and changes made without an
  agent:** use the Codex review for the post-push review. See
  [The Post-Push Review](./docs/agent-work/independent-review.md#the-post-push-review).
- **Post-push review override, Amp sessions:** start a fresh Amp review child
  thread for each round and ask it to review the pull request and publish its
  review directly there. See
  [The Post-Push Review](./docs/agent-work/independent-review.md#the-post-push-review).

## Code Review Rules

MUST read and apply [REVIEW.md](./REVIEW.md) as this repository's review policy,
and load [Code Review](./.claude/skills/code-review/SKILL.md) for the review
methodology. [Loop Engineering](./.claude/skills/loop-engineering/SKILL.md)
defines plan review, pre-push review, and post-push review;
[Development Workflow](./docs/agent-work/change-delivery.md) and
[The Post-Push Review](./docs/agent-work/independent-review.md#the-post-push-review)
state this repository's choices for them.

Changes to the review or CI infrastructure, runner images and host scripts,
secret handling, the dependency or supply-chain surface (including pinned
actions and tool versions), anything that changes what a self-hosted runner can
reach, and large refactors SHOULD also receive a human reviewer, in addition to
the post-push review, not a lighter path.

Consult [The Post-Push Review](./docs/agent-work/independent-review.md#the-post-push-review)
for provider invocation and completion evidence; routing alone does not
establish provider consumption or review completion. An unavailable selected
route leaves the post-push review gate unmet rather than authorizing a
substitute.

## Skill maintenance

The installed copies come from [`axross/skills`](https://github.com/axross/skills)
and [`skills-lock.json`](./skills-lock.json) selects them.
[Agent Skill Management](./.claude/skills/agent-skill-management/SKILL.md) owns
the rule against hand-editing an installed skill and the routing of a rule that
is wrong, outdated, or missing; [the register](./docs/agent-work/skill-exceptions.md)
holds this repository's departures from the skills. For refreshes, inventory
changes, loading diagnostics, or an upstream gap, follow
[Agent Skills](./docs/agent-work/skill-installation.md), which owns the layout
of skill source, installed copies, and active loading. For content or metadata
work, also load
[Agent Skill Authoring](./.claude/skills/agent-skill-authoring/SKILL.md).
