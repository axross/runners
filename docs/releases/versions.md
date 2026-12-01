---
type: Specification
title: Release version selection
description: Determine the version from tags and commits, how a breaking change keeps releases on 0.x, and the fixed-source recovery release.
---

# Release version selection

## Version Rules

semantic-release reads each commit on main since the last `v*` tag with the
`conventionalcommits` preset. This repository squash-merges with the branch's
commit messages as the default body (`COMMIT_MESSAGES`). For a branch of several
commits, the squash commit's title is the pull request's title, and its body
lists each branch commit's message, with its title after an asterisk and a space. For
a one-commit branch, they are that commit's own title and body. The pull request's
description is not part of the commit, and the maintainer can edit the title and
body in the merge dialog. Merge commits and rebase merges are enabled too, and with
either one each branch commit lands on main and counts on its own. A commit's breaking marker and the type in its title
decide its mapping, and the highest mapping among the commits wins. The mappings
below match types written in lowercase. commit-analyzer's default rules also
release an all-uppercase `FEAT` title as a minor and `FIX` as a patch, and any
other spelling, such as `Feat` or `PERF`, releases nothing unless the commit is
breaking-marked:

- A breaking-marked commit of any type releases a minor version, never a major,
  while the `releaseRules` of
  [`release/.releaserc.json`](../../release/.releaserc.json) carry the rule
  `{ "breaking": true, "release": "minor" }`. A commit is marked
  when its title has the form `type(scope)!: description` or `type!: description`,
  or when any line of its body or footers starts with `BREAKING CHANGE` or
  `BREAKING-CHANGE`, in any letter case, followed by a colon or a space. The line
  may begin with spaces, `*` or `|`, and a `>`-quoted line does not count. Only
  the squash commit's own title counts as a title: a branch commit's `!` title,
  listed in the body after an asterisk, does not mark it, but a marker line in a branch
  commit's message does. That includes a marker line in a dependency bump's body,
  and a marked `build(deps)!` title, which releases a minor where an unmarked one
  releases a patch. Release notes still list the change under their
  breaking-changes section.
- `feat` releases a minor version.
- `fix` and `perf` release a patch.
- A revert releases a patch only when its message starts with `Revert` and a space
  or with `revert:`, and carries Git's `This reverts commit <sha>.` line, each
  matched in any letter case. A revert cancels the commit it reverts only when both
  are unreleased and the title it quotes and the hash it names match that commit
  exactly. A squash-merged revert's title ends with its own pull request number
  after the closing quote, which breaks that match, so on main a revert and the
  commit it reverts each keep their own mapping. A `revert:` title without that line
  releases nothing.
- `build(deps)` releases a patch, through the `build(deps)` rule in the same
  `releaseRules`. That is the subject Dependabot writes for the runner image, the
  CLI's crates and the toolchain, so such a bump raises the release version.
  During CLI recovery, the fixed historical program excludes main's dependency
  updates. Release notes list the bump under Dependencies through the notes
  generator's `presetConfig.types` in the same file. Dependabot's entry for the
  app's crates writes the same subject, so until the release carries the app, a
  bump of a crate only the app links releases a patch that changes nothing in the
  released `marshal`.
- Every other unmarked commit releases nothing. That includes `build(deps-dev)`,
  since dev-dependencies are not in the binary, though such a bump can still
  change a crate the binary shares in `Cargo.lock`; the CLI has no
  dev-dependencies today. It also includes Dependabot's `ci(deps)` action bumps
  and its `chore(deps-dev)` bumps of `release/`.

The repository has one version, so a `feat` or `fix` of any scope, such as
`feat(host)`, raises the CLI's version. No check enforces titles or bodies, and a
mistitled squash merge, or a stray marker line in a branch commit's message,
releases the wrong bump or none, so correct the title and read the branch's
commit messages before merging. While the rule is in place, a stray marker raises
a minor, which is less conspicuous than `1.0.0`: it lifts a `build(deps)`
patch, and a commit of a type that releases nothing, to a minor. Releases are
never prereleases, and nothing is committed back to main: the version lives in the
tag and the release.

The maintainer decided on 2026-11-20 to keep releases on `0.x`, and on 2026-12-01
to do it with the breaking-to-minor rule, recorded in
[#215](https://github.com/axross/runners/issues/215). The rule does not look at the
current major version, so while it is in the configuration no commit releases a
major, after `1.0.0` too. Removing it is what lets a breaking-marked commit
release a major again. The removal does not itself release `1.0.0`, which needs a
breaking-marked commit in the unreleased range. Whether and when the project
leaves `0.x` is the maintainer's decision, not made here.

As of `1c380a7`, five breaking-marked commits follow `v0.1.0`: pull requests #93
(`2b2393e`), #94 (`1adf7cb`), #117 (`954d349`), #185 (`e35fa5e`) and #213
(`1c380a7`). Only a `BREAKING CHANGE:` line in the squash-merge body of #185 marks
that commit. With the rule, they raise a minor, not a major.

Before the F0 recovery dispatch, the maintainer pushes `v0.1.1`, a bare tag with no
release, on `954d349`, as `v0.0.0` was pushed for the first release.
semantic-release takes the highest semver `v*` tag merged into main as the last
release, so it reads only the commits after `954d349`. They include the `feat`
commits #118 and #139, so while the rule is in place the F0 recovery release is
`0.2.0` from `0.1.1`, and counting from `v0.1.0` gives `0.2.0` too. Without the
rule, #185 and #213, which follow `954d349`, would make it `1.0.0`. Nothing is
released as `0.1.1`; the tag only marks where counting starts, and what it still
changes is the commit range. Deleting it before the recovery release is published
puts the commits from `v0.1.0` through `954d349` back in the count and in the
notes. While the rule is in place, the version stays `0.2.0` after such a deletion,
or after a move to any commit before `1c380a7`, so the read-back of the tag before
the dispatch shows the change, and the plan's version does not. Moving it past every
commit that releases a minor, the last being #213 at `1c380a7`, would lower the
bump, or release nothing. Afterwards it no longer affects the version, and it stays as the record of where
counting started.

The recovery release's notes list only commits after `954d349`. None of them is in
the historical tree that release ships, `dc8e1eb`, and #93 and #94, which are in
that tree, do not appear. The notes describe app and later work, not the contents
of the command-line files.

The expected version is the last `v*` tag raised by the highest mapping among the
commits since it. While the rule is in place that is never a major. When a plan job
prints any other version, the maintainer cancels the run before approving
`sign-macos`, which is before any job pushes a tag, and decides then how to
proceed. A `1.0.0` or another major can mean that the rule is missing from the
configuration or that a tooling bump changed how it matches. A minor where a patch
was expected can mean that a breaking marker, such as a stray line in a branch
commit's message, raised it, or that a `feat` went unnoticed. Any unexpected
version can also come from a `v*` tag that was moved, deleted or added. A version
input on the dispatch is not in place. The rule changes no workflow, and a plan
job still takes the version from the commits.

No pull request check runs the rule. A bump of semantic-release,
`@semantic-release/commit-analyzer`, `conventional-changelog-conventionalcommits`
or `conventional-commits-parser` can change how a breaking marker is matched. The
check that runs on every dispatch is the comparison above, before `sign-macos` is
approved. To check such a bump before dispatching, install the bumped `release/`
in a scratch copy with `npm ci --ignore-scripts`, and call commit-analyzer's
`analyzeCommits` with the commit-analyzer options in `release/.releaserc.json`, one
commit at a time. `feat(x)!: a`, a `fix: a` whose body has a `BREAKING CHANGE: b`
line, and `build(deps)!: a` must each give `minor`, `fix: a` must give `patch`, and
`docs: a` nothing. Then analyze the commits since the last release tag, newest
first, and compare the result with the expected version. The
[verification evidence on #215](https://github.com/axross/runners/issues/215#issuecomment-7319467045) shows such calls and their results
under the current pins.

`release/package.json` pins `conventional-changelog-conventionalcommits` to the
`9.x` line. `@semantic-release/release-notes-generator` renders notes with
`conventional-changelog-writer` 8, and a `10.x` preset needs writer 9: with it,
the notes step fails, the plan job fails, and nothing is released. CI never runs
semantic-release, so it would not catch that. `.github/dependabot.yml` therefore
ignores the preset's `10.x` and later; remove that rule once the notes generator
moves to writer 9.
