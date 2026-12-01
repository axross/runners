---
type: Procedure
title: Update the GitHub Actions runner
description: Update the runner version, digest and image together and drain running jobs before rollout.
---

# Update the GitHub Actions runner

## Bumping the Runner

Dependabot's `docker` entry proposes a new runner base for
[`images/actions-runner/Dockerfile`](../../images/actions-runner/Dockerfile), and
its pull request stays red until five edits are made by hand on its branch, which
the tests in `cli/src/image/contract.rs` and `cli/src/image/runner.rs` ask for by
name:

1. Add the new version's entry to `RUNNER_RELEASES` in `cli/src/image/runner.rs`,
   with its release date from the
   [actions/runner releases](https://github.com/actions/runner/releases) page,
   never recalled.
2. In the same entry, record the SHA-256 of
   `actions-runner-osx-arm64-<version>.tar.gz`, copied from that release's notes,
   never recalled. It is the digest the macOS golden VM's build checks the
   downloaded archive against.
3. Set `DECLARED_RUNNER_VERSION` in the same file to the new version.
4. Set the `com.github.axross.runners.runner-version` and
   `com.github.axross.runners.runner-released` labels in the Dockerfile to the new
   version and that date.
5. Set the `FROM` line and the two labels of
   [`cli/tests/build-definition/Dockerfile`](../../cli/tests/build-definition/Dockerfile)
   to the same base and values.

Nothing else needs an edit for the version: the tests that depend on the declared
runner version and date read them from the two Dockerfiles.

Earlier entries of `RUNNER_RELEASES` stay. A golden macOS VM built with an earlier
runner looks up that runner's age in the record (`cli/src/image/macos_golden.rs`).
Without its entry the VM's runner age is unknown and its runner age warnings stop, and
removing an entry fails tests.

A bump made by hand, with no Dependabot pull request, also sets the `FROM` line of
[`images/actions-runner/Dockerfile`](../../images/actions-runner/Dockerfile) itself, to
the new tag and that tag's multi-architecture index digest, which
[The base pin](../../images/actions-runner/README.md#the-base-pin) shows how to take.
Item 5 then gives the build test definition the same reference.

A bump made by hand gives its pull request a `build(deps): …` title and its bump
commit an unmarked `build(deps)` header, and no commit on the branch carries a
breaking marker, a `!` in its header or a `BREAKING CHANGE` line. That releases a
patch however the pull request is merged. A squash merge counts the pull request's
title and any `BREAKING CHANGE` line in a branch commit's message, but not a `!` in a
branch commit's header. A merge commit or a rebase merge counts each branch commit on
its own, `!` headers included. The highest release among them wins, as
[Version Rules](./versions.md#version-rules) describes. An unmarked `build(deps)`
releases a patch; a breaking marker on a commit of any type, or a `feat` commit, would
release a minor.

Before the bump merges, check that the new runner still prints the two lines the
update drain reads, `Listening for Jobs` and `Running job:`, in the same form: search
for both strings in the new release's source on the
[actions/runner](https://github.com/actions/runner) repository, at its tag. A runner
that drops or rewords `Running job:` but keeps `Listening for Jobs` makes a drain
stop busy runners mid-job, as [CLI](../marshal-cli/agent-lifecycle.md#the-update-drain) describes; if either
line changed, change the line marks in `cli/src/runtime/job_marks.rs` in the same
pull request.

A runner bump changes no part of the run contract, so the contract version stays.
When the new runner changes something the run contract relies on, such as a path or
the user it runs as, [REVIEW.md](../../REVIEW.md) asks for the contract version to
be raised, as [CLI](../marshal-cli/runner-images.md#the-image-contract) describes. The `docker` group id
is one such thing: the Dockerfile fails the build when a new base gives the group
an id other than `DOCKER_GROUP_ID`, which the golden VM's `docker` group has. A bump
that changes it moves every place below together, and raises the Linux golden VM
version, `GOLDEN_VM_VERSION`, and the contract version. The macOS golden VM has no
`docker` group, so `GOLDEN_MACOS_VM_VERSION` stays.

A test reads these places, and fails when one is left behind:

- `DOCKER_GROUP_ID` in `cli/src/golden/pins.rs`.
- The group check's `docker:x:<id>:*` pattern in
  [`images/actions-runner/Dockerfile`](../../images/actions-runner/Dockerfile) and in
  [`images/actions-runner/tests/smoke-test.sh`](../../images/actions-runner/tests/smoke-test.sh).
- The id in the expected `marshal-install-docker` call of the golden Docker install
  step's test, in `cli/src/golden/steps.rs`.

A test also reads these two pairs, but it fails only when one half of a pair moves
without the other. No test fails when a pair is left unraised, so raise both by hand:

- `GOLDEN_VM_VERSION` in `cli/src/runtime/tart/names.rs`, and the value that
  `the_golden_vm_name_records_the_versions_and_the_build_second` in
  `cli/tests/tart_client.rs` asserts for it.
- The `com.github.axross.runners.contract` label in both Dockerfiles, and a new row
  in `APPROVED_CONTRACTS` in `cli/src/image/contract.rs`. The run contract's arguments
  do not change with the id, so the new row repeats the fingerprint of the row before
  it, as the test failure prints it.

No test reads these places, so check each by hand:

- The Dockerfile's comment above the Docker client install and the failure message of
  its group check, which state the id.
- [CLI](../marshal-cli/tart-backend.md#golden-vm-provisioning) and
  [Security](../security/vm-isolation.md#the-vm-local-docker-socket), which state
  the id.
- The contract history in
  [CLI](../marshal-cli/runner-images.md#the-image-contract), which gains a paragraph
  for the new contract.
- [The Golden VM Contract](../runner-hosts/linux-vm.md#the-golden-vm-contract), which
  states the Linux golden VM version and the contract version.
- [Building the Runner Image](../runner-hosts/windows-image.md#building-the-runner-image)
  and [the image README](../../images/actions-runner/README.md#docker-client), which
  state the contract version.

During temporary CLI recovery, runner bumps on main do not enter the fixed
historical program input. Dispatching a recovery release does not deliver those
bumps to a CLI host. The Temporary CLI Recovery section of
[Security](../security/release-authority.md#temporary-cli-recovery) governs that bounded route, and
[CLI Recovery](../runner-recovery/index.md) owns its operator procedure.
Keep the pull request's `build(deps)` title when merging: it releases a patch,
as [Version Rules](./versions.md#version-rules) describes. After app publication
is restored, the maintainer dispatches a release and each host updates the app
with the procedure in
[CLI](../marshal-cli/install-on-windows.md#installing-updating-and-rolling-back).
