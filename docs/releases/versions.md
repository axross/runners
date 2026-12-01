---
type: Specification
title: Release version selection
description: Determine the version from tags and commits, with breaking changes kept on 0.x, including the fixed-source recovery release.
---

# Release version selection

## Version Rules

semantic-release reads each commit on main since the last `v*` tag with the
`conventionalcommits` preset. A pull request's squash-merge title becomes the
commit's subject and its description becomes the body. A commit's breaking marker
and the lowercase type in its title decide its mapping, and the highest mapping
among the commits wins:

- While the rule below is in place, a breaking-marked commit of any type releases a
  minor version, never a major, through the first rule in the `releaseRules` of
  [`release/.releaserc.json`](../../release/.releaserc.json). A commit is marked
  when its title has the form `type(scope)!: description` or `type!: description`,
  or when any line of its body or footers starts with `BREAKING CHANGE` or
  `BREAKING-CHANGE`, in any letter case, followed by a colon or a space. The line
  may begin with spaces, `*` or `|`, and a `>`-quoted line does not count. That
  includes a marker line in a squash-merge body or a dependency bump's body, and a
  marked `build(deps)!` title, which releases a minor where an unmarked one
  releases a patch. Release notes still list the change under their
  breaking-changes section.
- `feat` releases a minor version.
- `fix` and `perf` release a patch.
- A revert releases a patch only when its message starts with `Revert` and a space
  or with `revert:`, and carries Git's `This reverts commit <sha>.` line. When both a Git
  revert and the commit it reverts are unreleased, they cancel each other. A
  `revert:` title without that line releases nothing.
- `build(deps)` releases a patch, through the second rule in the same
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
mistitled squash merge, or a stray marker line in a body, releases the wrong bump
or none, so correct a title and read a body before merging. A stray marker now
raises a minor, which is less conspicuous than `1.0.0`: it lifts a `build(deps)`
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

Five breaking-marked commits follow `v0.1.0`: pull requests #93 (`2b2393e`), #94
(`1adf7cb`), #117 (`954d349`), #185 (`e35fa5e`) and #213 (`1c380a7`). Only a
`BREAKING CHANGE:` line in the squash-merge body of #185 marks that commit. With
the rule, they raise a minor, not a major.

Before the F0 recovery dispatch, the maintainer pushes `v0.1.1`, a bare tag with no
release, on `954d349`, as `v0.0.0` was pushed for the first release.
semantic-release takes the highest semver `v*` tag merged into main as the last
release, so it reads only the commits after `954d349`. They include the `feat`
commits #118 and #139, so the F0 recovery release is `0.2.0` from `0.1.1`, and
counting from `v0.1.0` gives `0.2.0` too. Nothing is released as `0.1.1`; the tag
only marks where counting starts, and what it still changes is the commit range.
Deleting it before the recovery release is published puts the commits from `v0.1.0`
through `954d349` back in the count and in the notes. Moving it past the `feat`
commits would lower the bump, or release nothing. Afterwards it no longer affects
the version, and it stays as the record of where counting started.

The recovery release's notes list only commits after `954d349`. None of them is in
the historical tree that release ships, `dc8e1eb`, and #93 and #94, which are in
that tree, do not appear. The notes describe app and later work, not the contents
of the command-line files.

The expected version is the last `v*` tag raised by the highest mapping among the
commits since it. While the rule is in place that is never a major. When a plan job
prints any other version, the maintainer cancels the run before approving
`sign-macos`, which is before any job pushes a tag, and decides then how to
proceed. A `1.0.0` or another major means the rule is missing from the
configuration, and a minor where a patch was expected means a breaking marker, such
as a stray line in a squash-merge body, raised it. A version input on the dispatch
is not in place. The rule changes no workflow, and a plan job still takes the
version from the commits.

`release/package.json` pins `conventional-changelog-conventionalcommits` to the
`9.x` line. `@semantic-release/release-notes-generator` renders notes with
`conventional-changelog-writer` 8, and a `10.x` preset needs writer 9: with it,
the notes step fails, the plan job fails, and nothing is released. CI never runs
semantic-release, so it would not catch that. `.github/dependabot.yml` therefore
ignores the preset's `10.x` and later; remove that rule once the notes generator
moves to writer 9.
