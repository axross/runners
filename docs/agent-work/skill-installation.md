---
type: Procedure
title: Install and refresh project skills
description: Reinstall the locked skill set, deliver a refresh that brings document changes in two parts, handle a rename and verify source agreement and host selection.
---

# Install and refresh project skills

Every skill under `.claude/skills/` is **installed**, not written here. All of
them come from the shared [axross/skills](https://github.com/axross/skills)
library and are copied in with the
[vercel-labs/skills](https://github.com/vercel-labs/skills) CLI.
[`skills-lock.json`](../../skills-lock.json) records the installed set, each copy's
content hash, and the upstream commit used for that installation. The manual
refresh below takes the latest upstream revision. Nothing updates installed
skills automatically. This project owns no skill of its
own; its conventions and operating procedures are the documents under
[`docs/`](../index.md). Two costs come with that choice. Refreshing needs Node and
network access, because `npx --yes skills@1.9.1` fetches from the library over the network;
reading the installed guidance uses the local Markdown files. Bundled validators may have their own tool dependencies. And the library is not this project's own: a
rule that turns out wrong, outdated, or silent on a case here cannot be fixed by
editing the installed copy, because the next install discards the edit while it
poses as a rule the library agrees with. See
[Deviations and Gaps](./skill-exceptions.md#deviations-and-gaps) for how that is handled instead.

The installed set is exactly the keys of `skills-lock.json`; that file, not this
document, is the inventory. The runtime is Claude Code (`--agent claude-code`); Amp reads the same
`.claude/skills/` directory.

## Install and Refresh

```bash
# refresh exactly the skills this project already manages
npx --yes skills@1.9.1 add axross/skills --agent claude-code --yes --copy \
  $(node -p "Object.keys(require('./skills-lock.json').skills).map(s => '--skill ' + s).join(' ')")
```

**Do not use `--skill '*'` here.** Against an external source it installs the
library's _entire_ catalogue, not the subset in `skills-lock.json`. The command
above derives the list from the lockfile instead, so it stays correct as the set
changes.

Every command here pins the CLI version of the last refresh, currently 1.9.1;
bump it together in every command, the inline mention above, this paragraph's own
"currently 1.9.1" and
[the glossary's Installed Skill entry](../glossary.md), never to
`latest`. The pin
fixes the CLI, not the library: the refresh still takes the latest library
revision of each selected skill.

Adopting a new skill means naming it explicitly, and `--skill` takes exactly one
skill per flag: repeat the flag (`--skill a --skill b`) rather than passing a
comma-separated list. Agent Skill Management's
[Distributable Skills: Install and Refresh](../../.claude/skills/agent-skill-management/SKILL.md#distributable-skills-install-and-refresh)
covers a comma-separated value, and its
[The Lockfile](../../.claude/skills/agent-skill-management/references/refresh-and-drift.md#the-lockfile)
covers a CLI that fails to resolve; the first also covers how the installed
directories are generated and committed, and the second how the lockfile is
regenerated and committed.

Agent Skill Management's
[Route the finding, not an immediate edit](../../.claude/skills/agent-skill-management/references/installed-rule-changes.md#route-the-finding-not-an-immediate-edit)
section treats each installed copy as generated.

A change to a
skill goes upstream to the library as an issue or pull request there. A skill
MUST NOT be added to `.claude/skills/` while it is absent from
`skills-lock.json`: the lockfile describes the directory's entire contents, and
that correspondence is what makes drift detectable at all.

### Checking for Drift

Two checks cover two different failures:

- `mise run check:skills` runs in CI and locally. It fails when
  `skills-lock.json` and `.claude/skills/` list different skills. It cannot see a
  hand-edit inside an installed copy.
- The installed `agent-skill-management` skill ships the check that can. From a
  clone of the library, run it with the library's `skills/` directory as the
  source root:

  ```bash
  node .claude/skills/agent-skill-management/scripts/check-installed-copies.mjs \
    <path-to-axross-skills-clone>/skills .claude/skills
  ```

  Every skill named in `skills-lock.json` MUST report `OK`. The command also
  reports `DRIFT ... no installed copy` for each library skill this project has
  not adopted; that is expected, because the project installs a subset, and it is
  not a fault. It needs a checkout of the library, so it is run by hand when
  refreshing or diagnosing, not in CI.

Installing a skill does not prove a host loaded it. In Claude Code, confirm the
selected source and new content in a **fresh** session with `/context` and a
skill load; the session that changed the tree read its skills at startup, and a
subagent spawned from it does not substitute for a fresh host session. In Amp,
record the intended source revision and a distinguishing passage from each
changed skill before running `reload_skills`. Then load those skills and compare
their returned source and body with the expected passages from this refresh.
A matching installed directory or discovery entry alone proves neither active
loading nor compliance. Report unavailable source, reload, or body evidence as
unavailable rather than substituting a shell inventory for active loading.

### Delivering a Skill Refresh

A refresh that brings document changes is delivered as a
[split change](./change-delivery.md#a-change-delivered-in-several-pull-requests)
under one tracking issue, so that the post-push review covers the documents. A
pull request that holds the generated copies, often about a hundred files, and
the document edits together gives the round that many files to read. The split
keeps the documents from competing with the copies for it.

- **The first part** carries the installed copies under `.claude/skills/`,
  `skills-lock.json`, and only the edits that keep the merge checks passing, such
  as a link or a `mise.toml` task path to a renamed skill file. Its description
  names the following part and its scope, because that part is opened after this
  one merges and does not exist yet.
- **The following part** carries the other document changes, such as prose and
  retiring or re-pinning an adopted
  [exception](./skill-exceptions.md#the-register).
- **A refresh with no other document change** is a single pull request.
- **The window between the parts** is accepted. Until the following part merges,
  the register's pins may be stale, and an exception that the refresh settles
  stays in force.

[Which Surface Invalidates Which Document](../conventions/documentation.md#which-surface-invalidates-which-document)
says "the same change" for a skill refresh; for one that is split, that is the
split change.

### When Upstream Renames a Skill

The refresh command above breaks on a rename rather than absorbing it: the
lockfile still holds the old name, so the `--skill` list it derives asks the
library for a name that no longer resolves, and the run fails on that one name
instead of refreshing anything. Run the install once by hand in that case, naming
every surviving skill plus the new name explicitly:

```bash
npx --yes skills@1.9.1 add axross/skills --agent claude-code --yes --copy \
  --skill <surviving-skill> --skill <surviving-skill> --skill <new-name>
```

Remove the stale skill with
`npx --yes skills@1.9.1 remove <old-name> --agent claude-code --yes` rather than
deleting its directory by hand; the CLI is what rewrites `skills-lock.json`.
After the removal, check that `.claude/skills/<old-name>` and its entry in
`skills-lock.json` are gone, even when the CLI reports success. If either
persists, resolve the path and the owner of whatever still reads it first, as
Agent Skill Management's
[Uninstall for one consumer](../../.claude/skills/agent-skill-management/references/uninstall-or-retire.md#uninstall-for-one-consumer)
says, and report the cleanup incomplete only if residue remains after following
that guidance. Never edit the lockfile by hand. The rename is not finished at the
lockfile: every repository-side reference to the old name is carried in the same
change, which is the split change when the refresh is
[delivered in parts](#delivering-a-skill-refresh). A reference that a merge check
resolves, such as a link to a skill file or a task in `mise.toml` that runs a
skill's own scripts by path, goes in the first part, which would otherwise fail
`check:links` or the task. The prose that names the old skill goes in the
following part.

## Discovery Metadata

Every installed skill front-loads its trigger in `description`, which is the one
field every host reads. `user-invocable` is a Claude Code frontmatter extension,
and its companion `when_to_use` is deliberately absent from the installed skills:
`when_to_use` is not part of the Agent Skills specification, so a trigger placed
only there would be invisible on another host. A skill whose trigger has to be
findable MUST carry it in `description` rather than in a host-specific field.
