# Code review policy

Apply this file when reviewing changes, not when implementing them. It is this
repository's highest-priority review-only policy and complements the
[Code Review](./.claude/skills/code-review/SKILL.md) methodology. Where
posted-report instructions differ, this file governs. The Claude CI review in
[claude-review.yaml](./.github/workflows/claude-review.yaml) directs the reviewer to this default-branch policy
through its system prompt, the assignment of the Amp review child thread names
it, and [AGENTS.md](./AGENTS.md) instructs reviewers to read and apply it.
Check the reviewer-origin result against this policy.
[Post-push review](./docs/agent-work/independent-review.md) owns provider
invocation and completion evidence, and Loop Engineering's
[Review Completion Evidence](./.claude/skills/loop-engineering/references/post-push-review.md#review-completion-evidence)
states what availability and unobserved provider input establish. Code Review's
[Posted and CI Reviews](./.claude/skills/code-review/SKILL.md#posted-and-ci-reviews)
section owns the default posted-review rules.

Code Review's
[Mandatory Checks](./.claude/skills/code-review/references/posted-review-policy.md#mandatory-checks)
section governs how strictly a posted review runs. In a pull request review,
review the acceptance criteria carried in the pull request body's **Acceptance
criteria** section. Do not open the tracking issue to find them; an absent
criteria section is itself a finding (Important in Claude and Amp review). A
review before a pull request exists uses the criteria its assignment carries.

## Adopted review arrangements

Substantive checks apply to every route. These arrangements replace conflicting
presentation and reporting-scope defaults in this file and Code Review:

- **Codex** — accept native priorities, inline findings, summaries, no-findings
  responses, and provider boilerplate. No Important/Nit conversion, formal
  review object, zero tally, affirmative per-check assertions, or proof of
  lower-priority completeness is required. The native high-priority reporting
  filter is accepted, not an explicit unchecked-material limitation. Preserve
  every actual finding, including P2/P3, with its identity, priority, citations,
  and disposition; native acceptance never dismisses it. A final thumbs-up
  reaction can confirm a clean round only under Development Workflow's
  request, material, and terminal-result correlation.
- **Claude** — Claude Code's mapped provider, the Claude CI review, publishes
  each diff-anchored comment separately and posts exactly one top-level summary
  on successful publication. These separate comments replace Code Review's
  single formal review submission. Important/Nit labels,
  all-findings reporting, summary scope, and the tally remain required,
  including `0 important, 0 nits` for a clean round. This review is advisory,
  with no APPROVE or REQUEST_CHANGES verdict.
- **Amp** — the Amp review child thread follows the Claude arrangement, with two
  differences. It posts its diff-anchored inline findings and its one summary
  together as a single submitted COMMENT-type review, never APPROVE or
  REQUEST_CHANGES. Its summary also carries the `<!-- ai-agent -->` marker, the
  child thread's URL, and the reviewed commit, because the review is posted
  under the same GitHub account as the change it reviews.

Code Review's
[Project-Adopted Review Arrangements](./.claude/skills/code-review/references/posted-review-policy.md#project-adopted-review-arrangements)
and Loop Engineering's
[Review Completion Evidence](./.claude/skills/loop-engineering/references/post-push-review.md#review-completion-evidence)
and
[Ready Gate](./.claude/skills/loop-engineering/references/post-push-review.md#ready-gate)
state what accepting a native scope establishes and how it bears on readiness.

## Claude CI publication failures

When delivery at a finding's requested diff anchor remains unconfirmed, the
Claude CI reviewer posts one top-level failure notice in place of the normal
summary.
It begins with `Inline delivery unconfirmed` and identifies each affected path
and line, severity, finding and delivery uncertainty. If the comment is known
to be published but its original anchor is uncertain, cite its URL and say
which part of the anchor could not be confirmed. Include any unanchorable
findings and required coverage gaps. Omit the tally line, trigger phrases and
descriptions already confirmed inline. If the notice itself cannot be confirmed,
leave the round incomplete. The [reviewer procedure](./docs/agent-work/claude-ci-review.md#reviewer-procedure)
defines publication and retry handling. This exception applies only to Claude CI.

## Severity labels for posted reviews

Claude and Amp review use Code Review's two posted labels, **Important** and
**Nit**, as its
[Two-Label Severity](./.claude/skills/code-review/references/posted-review-policy.md#two-label-severity)
section defines them, not the internal verdict, which the default posted report
omits under its
[Project-Adopted Review Arrangements](./.claude/skills/code-review/references/posted-review-policy.md#project-adopted-review-arrangements)
section. Codex managed review uses native priority labels; its
presentation and reporting scope follow the adopted arrangements above. In this repository, a hard project rule includes every MUST rule of a
skill whose `description` matches the changed files and every applicable MUST
rule in project conventions, such as [Security](./docs/security/index.md),
subject to registered deviations in the
[Agent Skills register](./docs/agent-work/skill-exceptions.md#the-register).
Code Review's
[Two-Label Severity](./.claude/skills/code-review/references/posted-review-policy.md#two-label-severity)
section names the other exceptions, and the
[reporting exclusions](#reporting-exclusions) below are this repository's
do-not-report list.

**Guidelines:**

- Flag each applicable hard-rule violation as Code Review's
  [Mandatory Checks](./.claude/skills/code-review/references/posted-review-policy.md#mandatory-checks)
  section requires. Claude and Amp review MUST label a hard-rule violation
  Important; Codex review uses its native priority label without implying an
  exact equivalence.

## Mandatory checks

Run the following checks on every review and raise findings within their scope:

- **Skills and project conventions conformance** - verify the change against
  every skill whose `description` matches the changed files and every applicable
  project convention. Honor the
  [Agent Skills register](./docs/agent-work/skill-exceptions.md#the-register).
  Code Review's
  [Mandatory Checks](./.claude/skills/code-review/references/posted-review-policy.md#mandatory-checks)
  and
  [Acceptance Criteria](./.claude/skills/code-review/references/review-lenses.md#acceptance-criteria)
  lens state how to cite a violation and what external-evidence absence is not.
- **Acceptance criteria** - assess every criterion in the pull request body
  under [Code Review's review lenses](./.claude/skills/code-review/references/review-lenses.md),
  Acceptance Criteria boundary, which also covers external verification. Claude
  and Amp review label an acceptance-criteria violation Important; Codex uses
  its native priorities. Contributor verification and required evidence remain
  separate readiness obligations in
  [Out-of-tree acceptance evidence](./docs/agent-work/acceptance-evidence.md).
- **Public-repository safety** - this repository is public and is meant to hold
  nothing that identifies a person or a machine. Verify the
  [safety lenses](#public-repository-safety-lenses) below for every changed
  file, apply the [VM runtime lenses](#vm-runtime-lenses) to a change of the
  axmc Linux VM runtime, and apply the [language lenses](#language-lenses) for
  each kind of file in the diff.
- **Refactoring opportunities** - examine changed code, scripts, workflow
  definitions, and documentation for concrete ways to simplify
  responsibilities, remove duplication, or reduce unnecessary complexity. Code
  Review's
  [Refactoring Opportunities](./.claude/skills/code-review/references/review-lenses.md#refactoring-opportunities)
  lens states how to report an opportunity and where the check stops.

Code Review's
[Mandatory Checks](./.claude/skills/code-review/references/posted-review-policy.md#mandatory-checks)
section governs each finding's label, `file:line` evidence, and fix. Code
Review's
[Acceptance Criteria](./.claude/skills/code-review/references/review-lenses.md#acceptance-criteria)
lens and Loop Engineering's
[Ready Gate](./.claude/skills/loop-engineering/references/post-push-review.md#ready-gate)
state how the acceptance-criteria check's code-inspection limit relates to the
contributor's verification.

## Public-repository safety lenses

Each lens is a hard project rule. Claude and Amp
review label a violation Important; Codex review uses its native priority label.

- **No credentials or host-identifying values.** No token, key, password,
  registration or JIT configuration, `.env` value, internal hostname, IP
  address, LAN address, machine or user name, home-directory path, email
  address, or account name is committed, in a file, a default, an example, a
  comment, or a test fixture. The public maintainer handle and the owner and
  repository names of this repository and of `axross/skills` are allowed, and so
  are the default runner labels `axpc` and `axmc`, the two committed host labels,
  kept by the maintainer's decision, and the macOS signing team ID and designated
  requirement that a later CLI record may hold, and the maintainer's update-feed
  public key in `app/crates/feed/application-feed.json` and the coexisting installer's
  `app/crates/app/tauri.conf.json`, the separate release-verification
  public key in `app/crates/feed/release-public-key.txt`, and the tests that pin
  each, as Security records (see
  [Security](./docs/security/disclosure.md#nothing-identifying-or-secret-is-committed)).
  Verbatim third-party licence and copyright text in the notices under
  `app/notices/` and the licence copies they draw on, the crates' published
  repository URLs in those notices, and `docs/marshal/notices.md`'s references to a
  third-party crate's public repository are the exception Security records for
  personal names, account names and email addresses, so they are not reported; such
  a name or address anywhere else still is.
  An example uses an obviously fake
  placeholder (`<owner>`, `<repo>`, `example.invalid`). A value a runner needs
  is read from the environment or a prompt at run time.
- **No values specific to the repository this code was extracted from.** The
  runner material is generic. An owner, repository, image, container, volume,
  or scheduled-task name belonging to a particular consumer is a parameter,
  never a literal. The default runner labels `axpc` and `axmc` are the two
  exceptions.
- **No self-hosted runners for this repository's own jobs.** Every workflow
  here uses a GitHub-hosted runner (`ubuntu-latest`, `ubuntu-24.04-arm`,
  `windows-latest`, `macos-latest`, or another hosted label).
  A `runs-on` that names `self-hosted`, or a label only a self-hosted runner
  carries, is a finding. A runner image or host script in this repository is a
  product the repository ships, not a runner it uses.
- **Third-party actions are pinned to a full SHA.** Any `uses:` outside the
  `actions/` organization is pinned to the 40-character commit SHA behind its
  latest release tag, with that tag as a trailing comment
  (`uses: owner/action@<sha> # vX.Y.Z`). The SHA must be the tag's peeled
  commit. `actions/*` stays on a major tag by the recorded decision in
  [Security](./docs/security/dependency-pins.md#actions-stays-on-major-tags); do not
  report it. A reusable workflow, a `docker://` reference, and a `run:` step
  that downloads and executes remote code without a checksum are held to the
  same standard. There are three recorded exceptions, all in
  [Security](./docs/security/dependency-pins.md#pinning-convention): a step that
  installs the Rust toolchain `cli/rust-toolchain.toml` or
  `app/rust-toolchain.toml` names through `rustup`, the Node that
  `actions/setup-node` installs in `release.yaml`, and `tauri-cli`, installed
  from source with `cargo install --locked` at the one version in
  `app/tauri-cli.version`. Any other unpinned download is still a finding.
- **Least-privilege workflow permissions.** Every workflow declares a
  top-level `permissions:` block that starts from `contents: read`. A broader
  scope is granted on the job that needs it, is justified in a comment or in
  [Workflow permissions](./docs/security/workflow-permissions.md#workflow-permissions-start-from-read-only), and never on a job that runs
  pull-request-controlled code. `pull_request_target` and `workflow_run` need a
  stated reason; `issue_comment` workflows check out the default branch, never
  the pull request's head.
- **Cache and volume boundaries.** A runner image, host script, or workflow
  that shares a cache or volume between jobs is judged against the threat model
  in [Shared runner storage](./docs/security/pool-isolation.md#shared-runner-storage-is-a-cache-poisoning-surface): what a job can write for a
  later, more privileged job to read. A volume that crosses a repository, a
  trust level, or a fork boundary, a cache keyed by attacker-controlled input,
  and a cache restored into a job that holds a secret are findings. A shared
  mount is justified where it is declared. A volume of installed toolchains
  (the tool cache, `~/.cargo`, `~/.rustup`) is a finding unless it meets all
  three conditions of the bounded exception in
  [Per-repository isolation](./docs/security/pool-isolation.md#per-repository-isolation-on-a-runner-host): one target repository, no
  deployment-secret job on its labels, and no pull request from a fork on its
  labels. Any volume on an entry whose labels run a deployment-secret job or a
  fork pull request is a finding.
- **Runner registration and lifetime.** A runner is ephemeral and registered
  per job through a just-in-time configuration. A long-lived registration
  token, a runner reused across jobs without a reset, and a container that
  runs privileged, mounts the Docker socket, or mounts the host's home
  directory without a stated need are findings. The one socket that has a stated
  need is the VM-local Docker socket that the axmc VM runtime mounts into the
  runner container of a per-job VM; see
  [Security](./docs/security/vm-isolation.md#the-vm-local-docker-socket). Any other
  socket mount, and any socket mount on axpc, is a finding.
- **Secrets stay out of logs and images.** A secret is never echoed, passed on
  a command line that a process listing exposes, written into an image layer
  (`ENV`, `ARG`, `COPY`), or left in a build cache. Two exceptions for a
  credential are recorded, both in `sign-macos` in `release.yaml`:
  `security`'s password arguments, and `notarytool`'s `--key-id` and `--issuer`
  arguments for the notary key's ID and issuer ID. The `.p8` key reaches
  `notarytool` only as a file path. Any other change to how the key's ID, issuer ID
  or `.p8` reaches `notarytool` is a finding to raise (see
  [Security](./docs/security/disclosure.md#nothing-identifying-or-secret-is-committed)).

## VM runtime lenses

These lenses apply to a change of the axmc VM runtime: `cli/src/runtime/tart/`,
`cli/src/macos/`, `cli/src/golden/`, `cli/src/build/golden_macos.rs`,
`cli/src/build/build_vm.rs`,
`cli/src/image/macos_base.rs`, the golden VMs' provisioning assets, and the macOS
host document. Each is a hard project rule, owned by
[Security](./docs/security/vm-isolation.md#a-linux-job-on-axmc-runs-in-a-per-job-vm)
and the sections after it. Claude and Amp review
label a violation Important; Codex review uses its native priority label.

- **No JIT configuration in an argument list.** The JIT configuration reaches the
  guest only on the standard input of a `tart exec -i` call, never with `-t`, and
  inside the VM only the launcher puts it in the Docker client's environment. It is
  never an argument of `tart`, `tart exec`, the launcher or `docker`, never a log
  line, and never part of the VM's image.
- **Guest output is bounded.** Every guest-agent call's captured output is cut off
  at a fixed bound (64 KiB), and the CLI never parses it beyond its expected form.
  The one exception is the diagnostics export's `docker cp` archive, which
  `VmCopy` streams; the strict archive reader and the bundle limits bound it
  instead. An unbounded read of any other guest call, or a parse that trusts its
  shape, is a finding.
- **Deletion on every failure path.** Every exit from a slot's cycle after the
  clone, and from a build until its rename, deletes that VM within a budget: an
  error, a failed probe, a boot failure, a stop, an interrupt and a timeout. After
  the rename the build VM is the golden VM and is not deleted. A new early return,
  `?` or `break` between the clone and the deletion is checked for it. The shim
  deletes the VM when the liveness pipe closes, which covers a CLI that ended at the
  exit deadline or died, and a VM neither deleted is left to the next `start` or
  `build`. No shim or other child inherits the instance lock.
- **The Softnet check and rules on every boot.** Every `tart run` follows a Softnet
  file check and a version check, and carries the two Softnet rules from
  [Security](./docs/security/vm-isolation.md#softnet-confines-a-job-vms-network) and no
  other network option. A boot path that skips the check, a cached result, the
  runtime setting Softnet's SUID bit, and a fallback to Tart's default network
  are findings.
- **No shared directory, clipboard, audio, USB accessories or Rosetta.** Every
  `tart run` turns off graphics, the clipboard, audio and USB accessories, and
  carries no `--dir` and no `--rosetta`. Every Tart call sets `TART_NO_AUTO_PRUNE`,
  gets the runtime's `PATH`, and has a standard output that is not a terminal.
- **The VM-local socket is the only socket.** The VM runtime's job container mounts
  the job VM's own `/var/run/docker.sock` and nothing else of a host, and is never
  privileged. The Docker runtime's run arguments (`job_run_arguments`) carry no
  socket and no bind mount. A mount of any other socket, a host path, a socket on
  axpc, a VM that serves more than one job, and a change to the socket's mount that
  does not raise the image contract version with a new approved fingerprint are
  findings. The image's Docker client and `docker` group id stay equal to the golden
  VM's pins.
- **Names and cleanup stay exact.** Cleanup at `start` matches only the job VMs of
  configured pools by their name form, so it never deletes a golden VM or a build
  VM. Only `build` deletes golden VMs, and only `build` and a build VM's own shim
  delete a build VM. A looser match could delete a VM the runtime does not own.
- **Pins hold.** The base image is pinned by digest, the current pin is never on
  the retired list, Docker Engine, and the runner image's Docker client, come from
  Docker's apt repository at pinned versions after the signing key's fingerprint is
  checked, and the tested Tart and Softnet versions agree between the CLI and the
  host document. The macOS base is pinned by digest in `MACOS_BASE`, and a bump
  records its macOS version and publication day with it.
- **The golden macOS VM stays closed.** A change to its provisioning
  (`cli/src/golden/macos.rs`, `cli/src/golden/scripts/macos/`, `build::golden_macos`)
  keeps Remote Login and Screen Sharing off, keeps the automatic download and
  installation of macOS updates off, checks the runner archive's SHA-256 against the
  runner record before it unpacks anything, keeps the JIT configuration on the
  launcher's standard input and off every command line, and keeps
  `MARSHAL_TEST_RUNNER` out of release builds. A change that weakens any of these is
  a finding.
- **The macOS VM limit holds.** A macOS slot counts under `PlaceLock` before every
  clone, and `build` before it creates a macOS build VM, and a count that is
  unreadable counts the VM. A clone outside the lock, a path that clones without a
  count, and a change to the counting rule that under-counts are findings.

The Dockerfile lens's rule against `apt-get upgrade` is about the runner image. The
golden VM's provisioning upgrades the base's Ubuntu packages on purpose, so a
rebuild picks up security fixes; that is not a finding.

## Language lenses

Apply the lens for each kind of file in the diff.

- **Dockerfile.** A base image is pinned to a version and, for a shipped image,
  a digest. Layers are ordered and combined so a rebuild reuses the cache, and a
  package-manager cache is removed in the layer that created it. The image does
  not run as root unless the workload requires it, and the reason is stated.
  Downloads are checksum-verified. `ADD` from a URL, `latest` tags, and
  `apt-get upgrade` are findings.
- **Shell.** Scripts start with `set -euo pipefail` (or a stated reason they do
  not), quote every expansion, avoid `eval` and `curl | sh`, and handle a
  missing tool or a failed download explicitly. Untrusted input, such as a
  pull request title or branch name, is never interpolated into a command.
- **PowerShell.** Scripts set `$ErrorActionPreference = 'Stop'`, avoid
  `Invoke-Expression`, pass arguments as arrays rather than built strings, and
  check native-command exit codes (`$LASTEXITCODE`) explicitly, because
  `Stop` does not cover them. A scheduled-task or service definition runs with
  the least-privileged account that works.
- **Workflow YAML.** Expression injection: an untrusted context value
  (`github.event.*.title`, `body`, `head_ref`, a comment body) is passed through
  an `env:` variable and quoted, never expanded inside `run:`. A job has a
  `timeout-minutes`. `concurrency` cancels superseded pull request runs only.
- **Release workflows.** A change to
  [`release-build.yaml`](./.github/workflows/release-build.yaml),
  [`release.yaml`](./.github/workflows/release.yaml), the release-build job and the
  `Install Blocks` job in `merge-checks.yaml`, the scripts under `.github/scripts/`,
  the release tooling under [`release/`](./release), or `cli/.cargo/config.toml` is
  checked against each bullet of the release record in
  [Security](./docs/security/release-authority.md#a-release-is-published-only-from-a-dispatch-on-main).
  A publish or attest step outside `release.yaml`, a job that both runs the npm tree
  and holds `id-token: write`, an asset other than the app executable
  `marshal-<v>-windows-x64.exe`, the MSI `marshal-<v>-windows-x64.msi`, the Mac disk
  image `marshal-<v>-macos-arm64.dmg`, the Mac update archive
  `marshal-<v>-macos-arm64.app.tar.gz`, the update feed `latest.json` and `SHA256SUMS`, such as a helper binary or a command-line file, an MSI custom action
  that runs code other than the start of the installed app under
  `AUTOLAUNCHAPP=True` and the uninstall's deletion of the HKCU Run value `Marshal`,
  an MSI that asks for elevation, writes `PATH`, or shares the command line's upgrade
  code or a component code, a download that is none of the pinned WiX package, the
  recorded Rust toolchain exception, the recorded `tauri-cli` exception installed at
  the pin `tauri-cli-version.sh` reads, the `tauri-cli` crate archive that
  `update-tool` refuses unless it matches `app/tauri-cli.crate.sha256`, the pinned
  `cargo-deny` that the pinned `jdx/mise-action` installs in `update-tool`, with
  `install_args: cargo-deny` and `cache: false` (recorded under Security's release
  authority), or the Node that
  `actions/setup-node` installs (recorded under Security's Pinning Convention), or a departure from the record that
  the change does not also make to the record, is a finding. Install-time
  verification is optional for the installer, so a document or comment that presents
  the check block as required of an operator is a finding, and so is a change that
  weakens a pin, drops one of the check block's four checks, or drops the build
  leg's product-version check or its failing run. An `environment:` in any
  job but `release.yaml`'s `sign-update` and `sign-macos`, or in a step, a `.yml`
  workflow or a workflow a pull request runs, a signing secret read by any job or
  step but `sign-update`'s sign step, which reads the two update-feed secrets, and
  `sign-macos`'s `check`, `keychain` and `notarize` steps, which read only the five
  Apple secrets each needs, and a read by either job of the other's secrets, are
  findings. `sign-update` and `sign-macos` are the only jobs that hold either; a
  signing job that joins them brings its rules to this list, to
  `check-release-shape.mjs` and to its test in the same change, and keeps
  [Security's record](./docs/security/release-authority.md#a-release-is-published-only-from-a-dispatch-on-main).
  A job or step that a later job can pass without, such as `continue-on-error`, a
  job-level `always()`, `!cancelled()` or `failure()`, a step condition in
  `assemble-signed`, `update-tool`, `sign-update` or `verify-macos`, or one in `attest`
  or `release` that skips a step, which the shape check does not see, and an attest
  or release job that reads the unsigned set are findings. A change to the identifier `app.axross.marshal`, the team pin, or the
  G2 intermediate's pin without its source and the record's update is a finding.
  The update feed's jobs in `release.yaml` are `update-tool`, `sign-update` and
  `assemble-signed`'s feed steps. The `merge-checks.yaml` dry runs `update-feed-scope`,
  `update-feed-pack`, `update-feed`, `update-feed-app` and `update-feed-app-macos` are
  not release-run jobs, and are findings only if they declare an
  `environment:`, read a secret or publish, or, in `update-feed-pack`, keep an entry rule
  for the Mac update archive that `check-update-archive.sh` holds. Also findings: a feed job in
  `release-build.yaml`; an
  update-feed secret read outside `sign-update`'s sign step; a checkout,
  another action, a package manager or a download in `sign-update`; the signer run
  other than by its hash-checked path under `unshare --net`; a privileged
  command in `sign-update` other than
  `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0`, run only where
  `/proc/sys/kernel/apparmor_restrict_unprivileged_userns` exists and is not 0,
  in its `userns` step before the sign step, as
  [Security](./docs/security/workflow-permissions.md#feed-signing-lifts-ubuntus-user-namespace-restriction)
  records; the two update-feed secrets on a command line or in output; a
  `latest.json` published without passing the feed check against the committed
  release-verification public key, or left outside `SHA256SUMS` and the
  attestation; a Mac update archive signed or listed in the feed on a hash other than
  the one `sign-macos` output, a feed check hash handed over with `--recorded` for a file
  other than that archive, a `sign-update` that does not need `sign-macos`, and a `tar`
  of the archive in `sign-macos` whose flags differ from the merge checks' pack job's;
  a change to
  `app/crates/feed/release-public-key.txt` without the rotation record and procedure
  that The Update-Feed Key in [Updates](./docs/marshal/updates.md#the-update-feed-key)
  describes; an accepted advisory added to `app/tauri-cli.deny.toml` without the
  maintainer's review; and a `tauri-cli` pin move without the checksum in
  `app/tauri-cli.crate.sha256`, or an `update-tool` that builds a crate archive it has
  not checked against it.
  M2's Mac signing jobs, `sign-macos` and `verify-macos`, are in `release.yaml`. These
  are findings: a `sign-macos` or `verify-macos` job for the Mac app in any other
  workflow; in `sign-macos`, a read of `APPLE_INSTALLER_P12_BASE64`, a signing tool not called by
  its `/usr/bin/` path, a `codesign --deep`, an app signed without the hardened
  runtime, a timestamp or the identifier `app.axross.marshal`, a disk image made with
  other `hdiutil create` arguments than the app job's, an update archive packed from
  another app than the one the disk image holds or without `COPYFILE_DISABLE=1` and
  `--no-mac-metadata --no-xattrs`, and a notarization result read
  from the exit code instead of the status; and, in the `app-macos` job of
  `release-build.yaml`, a secret, a signing step, a cache, an action but checkout and
  artifact upload, a build that does not carry the release version, or a measured-tools list that leaves out a tool the
  Mac signing scripts call.
  A change that relaxes the record needs the maintainer's review.
- **Rust.** The CLI under `cli/` and the app's crates under `app/` have no
  `unsafe` and no panic on an input path (`unwrap`, `expect`, `panic!`,
  indexing). The CLI collects every error in the order
  [Validation rules](./docs/marshal-cli/json-validation.md#validation-rules) specifies rather than returning
  the first. A new CLI crate has an
  entry in [Library dependencies](./docs/marshal-cli/dependencies.md) and passes `cli/deny.toml`; a new direct
  dependency of an app crate is recorded in [Security](./docs/security/dependency-pins.md#the-apps-dependencies)
  and passes `app/deny.toml`. A new
  procedural-macro crate, such as one a derive feature brings, is flagged for the
  maintainer's review, and so is a new duplicate-version skip. No token or JIT
  configuration reaches a `Debug` form, a log line, an error message, a command
  line, a control-channel response, or, in the app, the page, a view state or an
  event; a new log line or response that could carry
  one unmasked is a finding (see
  [Security](./docs/security/local-agent.md#tokens-stay-out-of-the-log-and-job-clients-end-with-start)).
  A change to a validation rule changes the shared fixtures
  and their expectations in the same change. Give `file:line` evidence as in the other
  lenses.
- **The app's web view.** A change under `app/` is also checked against the app's
  record in [Security](./docs/security/app-trust.md#the-app-surface), its web view,
  capability and token bullets. The content security policy in `tauri.conf.json`
  stays the one Security states in full, and `tauri.conf.json` keeps the web view
  on bundled files with no developer tools in the release build. The four
  capabilities, the main window's and the confirmation window's on both systems and
  the two macOS-only drag capabilities of those windows, together with
  `tauri.macos.conf.json`'s window list and the permission files Tauri generates, keep
  to the permissions Security lists; a permission, a capability or Tauri feature
  added, such as `dynamic-acl`, is a finding. The
  pages stay text-only: `dom.js` refuses `style`, `href`, `src`, `srcdoc`, `action`, `formaction` and
  `on*`,
  and text from the configuration, Docker or the agent is set as text, never as
  markup, with no inline script, remote asset or npm package. No token sits in the
  page, a view state or an event after `token_set` is called. A change to the
  policy, a capability, a permission file, `tauri.conf.json`,
  `tauri.macos.conf.json` or the element builder needs the maintainer's review. The test manifest `build.rs` links into the
  integration tests holds only the version 6 common controls dependency and only on
  a Windows MSVC target; another entry in it, such as an execution level, a second
  `embed-resource` call, or a test skipped or cfg-ed out to avoid it, is a finding
  and needs the maintainer's review.
- **Diagnostics.** A labelled diagnostic container is removed only by a
  finalisation, which tries its export while its clock allows and uses its recorded
  settings, or by the manual recovery. The one exception to the recorded settings is
  a container an earlier process left: no record exists, so a startup with the
  pool's diagnostics on adopts it with the pool's current settings. A path that
  removes one without trying its export while its clock allows, or finalises one
  the backend already retains with a later plan's settings, is a finding. A
  diagnostic VM on axmc is deleted without an export by design in exactly three
  cases: a second SIGINT, a `start` that ends while it still holds the VM (the VM
  shim), and a leftover at the next `start`, each reporting the diagnostic gap. A
  fourth export-less deletion of a VM, or any of the three that reports no gap, is a
  finding (see [CLI](./docs/marshal-cli/tart-backend.md#tart-backend), the paragraph "Evidence a
  VM loses"). The sink checks refuse and never create, repair, or relax, and a new
  log line, warning, or channel answer names only the pool, the container, and the
  gap, never bundle contents. The exporter child and each of its clients, the
  `docker` clients on axpc and the `tart exec` clients on axmc, end by their
  deadline and with `start`; a new wait in that path that has no bound,
  or that polls for liveness instead of a closed pipe or a process handle, is a
  finding (see [CLI](./docs/marshal-cli/diagnostics.md#diagnostics) and
  [Security](./docs/security/local-agent.md#diagnostic-evidence-stays-private)).
- **Image contract.** A change to the run contract, which is the argument lists,
  the launcher, and the labels the CLI reads, or to what the runner image must
  provide for it, such as a path, user, group, or tool the launcher or a job
  relies on, raises the contract version in `images/actions-runner/Dockerfile`
  and in `cli/tests/build-definition/Dockerfile`, and adds the new version's row
  to `APPROVED_CONTRACTS` in `cli/src/image/contract.rs`. A change that alters
  either without raising the version is a finding, even when `APPROVED_CONTRACTS`
  cannot see it. A runner bump sets the `FROM` line and the `runner-version` and
  `runner-released` labels of both Dockerfiles, sets `DECLARED_RUNNER_VERSION`,
  and adds the release's date and the SHA-256 of its osx-arm64 archive, both from
  the actions/runner release page, to `RUNNER_RELEASES` in
  `cli/src/image/runner.rs`. The
  tests that depend on the declared values read them from the Dockerfiles or the
  CLI's contract version, so neither change edits any other test; see
  [CLI](./docs/marshal-cli/runner-images.md#the-image-contract).
- **Documentation.** A claim about runner behavior is either verified or
  described as planned. A document that describes a file, image, or script
  that does not exist yet says so.

## Reading beyond the diff

[Code Review's review scoping](./.claude/skills/code-review/SKILL.md#review-scoping)
owns boundary checks; its
[Boundary Claims](./.claude/skills/code-review/references/scoping.md#boundary-claims)
section states how to check the owners a change names and the neighbors whose
scope overlaps it. For
installed-skill changes, follow
[Agent Skills](./docs/agent-work/skill-installation.md); installed directories are
generated and must match their selected lockfile inventory.

## Reporting exclusions

In posted reviews, MUST NOT repeat exact mechanical failures from the checks
that [`merge-checks.yaml`](./.github/workflows/merge-checks.yaml) runs through
`mise run check` on every pull request. The exclusion is only the exact
mechanical defect named below:

- Prettier formatting (`mise run format:check`) of Markdown, JSON, YAML, and
  TypeScript files.
- markdownlint (`mise run lint:markdown`), shellcheck (`mise run lint:shell`),
  hadolint (`mise run lint:docker`), actionlint (`mise run lint:actions`), and
  PSScriptAnalyzer (`mise run lint:powershell`) findings on the files each one
  covers.
- The relative-link check (`mise run check:links`).
- The `docs/` structural validators (`mise run check:docs`). Their narrow
  structural findings are excluded; documentation accuracy and ownership are
  not.
- Rust formatting (`mise run format:check`), clippy (`mise run lint:rust`), the
  CLI's tests (`mise run test:rust`), and its licence, source, and duplicate checks
  (`mise run deny:rust`). The advisory check runs in its own workflow and is not
  required.
- The app's clippy (`mise run lint:app`), tests (`mise run test:app`), licence,
  source, and duplicate checks (`mise run deny:app`), toolchain pin check
  (`mise run check:app-pins`), lockfile check (`mise run check:app-lock`), main
  window page tests (`mise run test:app-frontend`), the test of the `tauri-cli` pin's
  reader (`mise run test:tauri-cli-version`), and the licence notices check
  (`mise run check:notices`).
- The agreement of `skills-lock.json` with `.claude/skills/`
  (`mise run check:skills`). Whether an installed copy matches its upstream
  source is not checked in CI and remains reportable.

MUST report broader rule failures these checks do not establish:

- Design failures.
- Inaccurate documentation.
- Wrong owners.
- Missing coverage.

A linter passing does not show that a Dockerfile, script, or workflow is safe,
only that it is well-formed. Code Review's
[Do Not Report](./.claude/skills/code-review/references/posted-review-policy.md#do-not-report)
section states how far these exclusions reach, for internal self-review and for
checks CI runs that are not listed.

## Reporting

Reviewers need not enumerate passed criteria, applied skills, changed files, or
successful refactoring checks. Report findings and explicit limitations in the
provider's presentation, as the adopted review arrangements above describe.
Code Review's
[Summary Scope](./.claude/skills/code-review/references/posted-review-policy.md#summary-scope)
section governs naming unchecked material and referencing findings.

Loop Engineering's
[Review Completion Evidence](./.claude/skills/loop-engineering/references/post-push-review.md#review-completion-evidence)
states when a post-push review is complete and what a quiet review does not
establish, and its
[Ready Gate](./.claude/skills/loop-engineering/references/post-push-review.md#ready-gate)
keeps contributor readiness separate. The
[delivery procedure](./docs/agent-work/independent-review.md#review-coverage-evidence)
owns the remaining readiness blockers.

**Guidelines:**

- Model-authored review prose MUST NOT include any provider's review trigger
  phrase, documented in
  [the post-push review](./docs/agent-work/independent-review.md#the-post-push-review),
  anywhere in a summary or an inline comment. Refer to it by name instead, for
  example "the review request". App-generated status and help text are exempt;
  the model does not control that fixed text. The Claude workflow's loop guard
  admits the reviewer's own `claude[bot]` comments unless they carry a Markdown
  heading, so a summary that quotes the phrase can start another review.
