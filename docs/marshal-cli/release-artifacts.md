---
type: Architecture
title: "Release artifacts and workflow boundaries"
description: "Which artifacts and jobs does the release workflow build, check and publish?"
---

# Release artifacts and workflow boundaries

## Releases

A release is a `v<version>` tag on the default branch and the GitHub release that
carries its files, such as `v0.1.0`. The maintainer starts one by dispatching
[`release.yaml`](../../.github/workflows/release.yaml) on main, and semantic-release
works out the version from the commits since the last `v*` tag. Releases are never
prereleases. The run has nine jobs. `sign-update` and `sign-macos` each declare the
Environment `release`, and each waits for an approval of it. `sign-update` reads only
the update-feed signing key and its password, in its sign step, and `sign-macos` reads
only the five Apple secrets, in the steps that need them; every other decision is the
maintainer's dispatch. The CLI recovery release, `v0.2.0`, was the earlier use of
the Environment: its `sign-macos` ran under it.
[Development Workflow](../releases/publish.md#cutting-a-release) gives the
maintainer's steps and the version rules, and
[Security](../security/release-authority.md#a-release-is-published-only-from-a-dispatch-on-main)
records the controls around it.

Since W1's installer pull request, a release carries the Windows app, Marshal, and
its installer, and no command line. From M2's pull request 3 it also carries the
signed, notarized Mac disk image and, from M4's pull request 2, the Mac update archive.
No release carried only Windows files: the one release cut after W1's installer pull
request and before 0.3.0 is the CLI recovery release, `v0.2.0`, which carries the
command line with a macOS package and was built from a historical program
tree; the releases before the pull request carry the command line too.
[The Last Command-Line Release](#the-last-command-line-release) identifies where
their procedures are.

The version is never committed. `cli/Cargo.toml`, `app/Cargo.toml` and their
lockfiles on main hold the placeholder `0.0.0-dev`, so a local build of the app
carries the product version `0.0.0-dev`. The release build writes the version over
the placeholder in the runner, with
[`.github/scripts/set-release-version.sh`](../../.github/scripts/set-release-version.sh),
before it compiles: the `[package]` version of `cli/Cargo.toml`, the
`[workspace.package]` version of `app/Cargo.toml`, and in each lockfile the version
of every package without a source, which are the workspace's own crates and
`marshal-cli` by path. The script refuses, changing no file, unless the version is
`X.Y.Z` or `X.Y.Z-<prerelease>`, each manifest has exactly one such version line,
each lockfile lists `marshal-cli` (and the app's lists `marshal-app`), and every
line it would change holds the placeholder. It writes through a temporary file, so
it keeps the CRLF line endings of a Windows checkout. `--locked` then fails if a
manifest and its lockfile disagree, and the app executable's product version is the
version from the same field. `mise run test:set-release-version` tests the script.

Each app release from the first one after M4's pull request 2 carries six files, and
nothing else:

| File                                       | Built on         | Compiler host target     |
| ------------------------------------------ | ---------------- | ------------------------ |
| `marshal-<version>-windows-x64.exe`        | `windows-latest` | `x86_64-pc-windows-msvc` |
| `marshal-<version>-windows-x64.msi`        | `windows-latest` | -                        |
| `marshal-<version>-macos-arm64.dmg`        | `macos-latest`   | `aarch64-apple-darwin`   |
| `marshal-<version>-macos-arm64.app.tar.gz` | `macos-latest`   | `aarch64-apple-darwin`   |
| `latest.json`                              | `ubuntu-latest`  | -                        |
| `SHA256SUMS`                               | `ubuntu-latest`  | -                        |

The `.exe` is the bytes of the built `marshal-app.exe`, a bare file, not an archive,
and the `.msi` is the installer that holds it unchanged. The `.app.tar.gz` is the
Mac update archive: the signed, notarized `Marshal.app` that the disk image holds,
packed by `sign-macos`, which the Mac updater installs from
([The Mac Update Archive](#the-mac-update-archive)). `SHA256SUMS` is in the
`sha256sum` format, one line for each of the other five files. `latest.json` is the
update feed ([The Update Feed's Tools and Checks](#the-update-feeds-tools-and-checks)).
0.3.0, the first app release, carries five files, without the `.app.tar.gz`, so its
`SHA256SUMS` lists four.
Neither the executable nor the MSI is code-signed: Windows signing is deferred until a need arises, such as Smart App
Control being On, so the MSI raises the prompts that [Installing](./install-on-windows.md#installing)
describes. A file name keeps the pattern `marshal-<version>-<target><suffix>`, and the
version tells an app file from a command-line one.

[`release-build.yaml`](../../.github/workflows/release-build.yaml) builds them. It
is a reusable workflow with `contents: read` and no publish or attest step, and its
caller passes the version. Its Windows leg builds natively on `windows-latest`, with no
cross-compilation and no cache action, and:

1. fails unless `rustc`'s host target is `x86_64-pc-windows-msvc`, so a change of
   runner image fails the build instead of shipping the wrong architecture;
2. writes the version with `set-release-version.sh`, and maps the installer's
   version, as [Installers](#installers) describes;
3. runs the CLI's base-address, instance-roots, build-definition, release-overrides,
   agent-overrides, and scale-set client tests and the app's mode-dispatch tests
   with `--release` and `MARSHAL_EXPECT_RELEASE=1`, the same tests the merge checks run in the release
   profile, on the target itself;
4. installs `tauri-cli` with `cargo install tauri-cli --version =<pin> --locked`
   into a directory under `$RUNNER_TEMP`, with the pin read from
   [`app/tauri-cli.version`](../../app/tauri-cli.version) by
   [`tauri-cli-version.sh`](../../.github/scripts/tauri-cli-version.sh), the one place
   the merge checks' `app` job reads it from too, so one edit moves both
   ([the app’s `tauri-cli` pin](../marshal/building.md#the-tauri-cli-pin));
5. builds the app with `cargo tauri build --no-bundle` in `app/crates/app`, and fails
   if the build changed `app/Cargo.lock`;
6. fails unless the built `marshal-app.exe`'s product version, read from its version
   resource by
   [`check-product-version.ps1`](../../.github/scripts/check-product-version.ps1), is
   the version its caller passed, in a dry run too, and runs the same check with a
   version that differs, which must fail, so a check that cannot fail does not pass;
7. copies the app to its release name, and fails if it imports a `vcruntime` DLL;
8. builds the MSI from the app and the licence notices, as the Installers section
   describes, and runs the installer test there;
9. hands the SHA-256 of the app and of the MSI to the next job as job outputs, and
   uploads those two files by name.

The leg's timeout is 50 minutes: twice the leg's wall-clock time in its first
successful dry run, 22 min 56 s in pull request #117, rounded up to whole 5
minutes.

An assemble job then downloads the leg's files and runs
[`assemble-release.sh`](../../.github/scripts/assemble-release.sh) with the version,
the mode, the directory and the handed-over SHA-256 values. In the `unsigned` mode,
which the build workflow uses, the script fails unless the files are exactly the
executable and the MSI and each SHA-256 matches its handed-over value. In the `signed`
mode, which `assemble-signed` uses, the set also holds the Mac disk image, the Mac
update archive and `latest.json`, and a third, a fourth and a fifth value are handed
over: the disk image's SHA-256 and the archive's, both from `sign-macos`, and the
SHA-256 of the `latest.json` the job has just written, so that the script checks all
three as it checks the Windows files.
Either way the script writes `SHA256SUMS` with a line for each file in a fixed order,
the executable, the MSI, the disk image, the update archive and then `latest.json`
(the feed stays last), checks it with
`sha256sum --check --strict`, and the job uploads the files as one artifact. The
build's artifact, `marshal-release`, is the unsigned build set: the dry run uploads
it, and a release's `assemble-signed` job starts from it, so one implementation writes
every `SHA256SUMS`. `mise run test:assemble-release` tests both modes.

A second job, `app-macos`, builds the unsigned Mac app on `macos-latest`. It holds
`contents: read`, reads no secret and declares no Environment. It fails unless
`rustc`'s host target is `aarch64-apple-darwin`, writes the version with
`set-release-version.sh` before anything compiles, builds the app with
`cargo tauri build --no-sign` at the installer version, packs it in a `ditto` archive,
makes an unsigned disk image with `hdiutil`, and uploads both as `marshal-macos-app`,
apart from `marshal-release` and so outside the unsigned set. The archive's SHA-256
is the workflow output `app_sha256`. [Mac](../marshal/mac-app.md) owns the layout.
The job runs in the dry run and in a release dispatch, where `sign-macos` reads its
output and a failure of it blocks the release.

Tauri links the Visual C++ runtime statically, so `marshal-app.exe` needs no Visual
C++ redistributable on the host, and it uses the Universal C Runtime that Windows 11
includes. [`cli/.cargo/config.toml`](../../cli/.cargo/config.toml) still sets
`+crt-static` for the library's own tests and helpers, built in `cli/`, which no
release ships. The import check runs `dumpbin /dependents`, found through `vswhere` among
the MSVC tools the build links with. It fails unless `dumpbin` listed the app's
dependencies, `KERNEL32.dll` among them, so a run that read nothing cannot pass.

A release never ships a helper: `fake-docker`, `fake-tart`, `fake-softnet`,
`fake-macos`, `instance-helper` or `commands-helper`. The release-profile tests build them into
`cli/target/release`, and the leg copies only `app/target/release/marshal-app.exe`
out, the leg's artifact holds that file and its MSI, and the assemble job, the attest
job and the release gate refuse a set of files that holds anything else.

### Installers

The MSI holds the app unchanged and is not signed. The installed `marshal-app.exe` is
byte-identical to the attested bare executable, so it matches its `SHA256SUMS` line.
The MSI's own version is the release's `X.Y.Z`, and a dry run's is `0.0.0`, while
its file name keeps the full dry-run version.
[`installer-version.sh`](../../.github/scripts/installer-version.sh) maps the
version: it keeps a release `X.Y.Z`, maps `0.0.0-dryrun.<n>` to `0.0.0`, and refuses
any other prerelease form and an `X.Y.Z` beyond a Windows Installer
`ProductVersion`'s limits (major and minor at most 255, patch at most 65535).
`mise run test:installer-version` tests it.

The MSI is built by [`build-msi.ps1`](../../.github/scripts/build-msi.ps1) from
[`marshal.wxs`](../../.github/scripts/marshal.wxs) with WiX 7.0.1, which
[`fetch-wix.sh`](../../.github/scripts/fetch-wix.sh) installs from a pinned and
checked package; [Security](../security/dependency-pins.md#pinning-convention) records
the pin. It is a per-user package named `Marshal`, manufacturer `axross`, so
Settings, Apps lists `Marshal` with the publisher `axross`. It needs no
administrator rights, and:

- installs `marshal-app.exe` and `THIRD-PARTY-NOTICES.txt`, the app's checked-in
  licence notices for Windows
  ([`app/notices/THIRD-PARTY-NOTICES-windows.txt`](../../app/notices/THIRD-PARTY-NOTICES-windows.txt)),
  into `%LOCALAPPDATA%\Programs\marshal\`, and a Start menu entry named Marshal that
  starts the app. It adds nothing to `PATH`.
- has its own upgrade code, `{F53C5F78-BA20-4941-9091-988AFDFD656B}`, which never
  changes, and its own component codes. The command line's MSI has another upgrade
  code, so neither installer upgrades or removes the other, and when both are
  installed they share the folder with different files: removing one leaves the
  other's.
- replaces an installed version that is lower or equal, a build of the same version
  included, and refuses a higher one with the message "A newer version of Marshal is
  already installed.", leaving the installed version in place.
- starts the app after an install or an upgrade only when the `msiexec` line sets
  `AUTOLAUNCHAPP=True`, with the `LAUNCHAPPARGS` property as its arguments. W4's
  update runs
  `msiexec.exe /i <msi> /passive /promptrestart AUTOLAUNCHAPP=True LAUNCHAPPARGS="<its own arguments>"`.
  The action runs the installed `marshal-app.exe` after the install is committed,
  does not wait for it, and runs in the installing user's own process, so for this
  per-user package the app runs as that user and is not elevated by the installer.
  Without `AUTOLAUNCHAPP=True` it starts nothing, and an uninstall, a refused
  downgrade, and the removal of the earlier version during an upgrade never start it.
  Reinstalling the very same MSI over itself is a maintenance run, which starts
  nothing either.
- on an uninstall that is not part of an upgrade, deletes the HKCU Run value
  `Marshal` (under `Software\Microsoft\Windows\CurrentVersion\Run`), which W3's
  sign-in start writes. It runs `reg.exe delete` from the system folder as the user,
  last in the uninstall's script and only when the value exists, so an absent value is not an error, and a failure to delete it does not
  fail the uninstall. An upgrade keeps it.
- keeps the configuration, the tokens in Credential Manager, any old token files,
  the logs in `%LOCALAPPDATA%\marshal\` and the web view's data folder,
  `%LOCALAPPDATA%\app.axross.marshal\`, when it is uninstalled.

It has no dialogs and no UI extension. Its custom actions are the downgrade message,
which runs no code, the start of the installed app, and the `reg.exe` deletion of
the one Run value.

[`test-msi-installer.ps1`](../../.github/scripts/tests/test-msi-installer.ps1) runs
on the build leg with the real `msiexec`. It installs and uninstalls the release MSI
without `AUTOLAUNCHAPP`, so the app it holds never runs, and checks its version,
upgrade code, name, publisher, the per-user context, the installed app's and the
notices' SHA-256, the Start menu entry and its target, an unchanged user `PATH`, that
no `marshal-app.exe` was started, and that the uninstall keeps the logs, the
configuration folder and the web view's data folder. It then builds throwaway MSIs at
fixed test versions from a stand-in, compiled in the test, that records its path, its
arguments and its user and exits, and checks:

- an install with `LAUNCHAPPARGS` but without `AUTOLAUNCHAPP`, and one with
  `AUTOLAUNCHAPP=1`, start nothing;
- an upgrade and a same-version rebuild with `AUTOLAUNCHAPP=True`, and an upgrade
  run with W4's line, `/passive /promptrestart AUTOLAUNCHAPP=True LAUNCHAPPARGS="..."`,
  start the installed app with `LAUNCHAPPARGS` as its arguments, as the installing
  user, and keep the Run value;
- a lower version over a higher one fails with the message, keeps the higher one, and
  starts nothing;
- an uninstall with `AUTOLAUNCHAPP=True` on its line starts nothing, removes the Run
  value `Marshal` and leaves another Run value, and an uninstall without the value
  passes;
- the extraction the optional check relies on, which holds `marshal-app.exe` and the
  notices and nothing else;
- that the MSI's custom actions are those three, with the deletion started from the
  system folder, that it writes no environment
  variable, and that no table names a machine, account or workspace;
- an upgrade while a copy of a stock waiting console program, packed as
  `marshal-app.exe`, runs from the install path.

The upgrade code is checked against the command line's, and no component may share
the command line's component code. Each measured outcome is a log line that starts
with `MEASURED:`, and the installer logs are kept as the
`installer-test-logs-windows-x64` artifact of the run. A failed check fails the leg.

### The Dry Run and the Release Workflow

[`merge-checks.yaml`](../../.github/workflows/merge-checks.yaml) calls the build
workflow on every pull request and every push to the default branch, as the dry
run, with the version `0.0.0-dryrun.<run number>`: the build leg, the Mac app job and
the assemble job run, the app must carry the product version
`0.0.0-dryrun.<run number>`, the MSI is built and tested, and the `marshal-release`
artifact, with its `SHA256SUMS` and its two files, is uploaded to the run, as is
`marshal-macos-app`, but nothing is attested or published, and no job references an
Environment. The `Install Blocks` job then runs the documented install blocks against
that artifact, as [What the Install Tests Cover](./install-on-windows.md#what-the-install-tests-cover)
describes. [`release.yaml`](../../.github/workflows/release.yaml) runs only on a
manual dispatch on main, in nine jobs on the dispatched commit. Every job but `plan`
needs `plan` directly and runs only when the plan job handed out a version:

1. `plan` runs semantic-release as a dry run. Its gate,
   [`.github/scripts/verify-release.sh`](../../.github/scripts/verify-release.sh),
   which `@semantic-release/exec` runs from
   [`release/.releaserc.json`](../../release/.releaserc.json), hands out the next
   version. With nothing to release, it hands out none, and the other jobs are
   skipped.
2. `build` is the build workflow, which builds and assembles the unsigned files at
   that version into `marshal-release`.
3. `update-tool` needs `plan`. It builds the signer and the feed check with no
   Environment and no secret.
4. `sign-update` needs `plan`, `build`, `update-tool` and `sign-macos`. It signs the
   build's MSI and the Mac update archive under the `release` Environment. It
   downloads the archive as `marshal-macos-update` and refuses it unless its SHA-256
   is the one `sign-macos` output, because the build's `SHA256SUMS` cannot list a
   file that `sign-macos` packs after the build.
5. `sign-macos` needs `plan` and `build`. It signs the build's Mac app, builds,
   signs, notarizes and staples the disk image, and uploads it as
   `marshal-macos-arm64-signed`, under the `release` Environment. It then packs the
   same signed app as the update archive, hashes it, and uploads it as
   `marshal-macos-update`, apart from the signed set.
6. `verify-macos` needs `plan`, `build` and `sign-macos`. It holds no secret and no
   signing identity, and checks the signed disk image and the app in it, and that
   the update archive holds the same app.
7. `assemble-signed`, where every file of the release meets, needs `plan`, `build`,
   `update-tool`, `sign-update`, `sign-macos` and `verify-macos`. On `ubuntu-latest`
   with `contents: read` and no Environment, it checks each file against its single
   line in the build's `SHA256SUMS`, copies the signed disk image and the update
   archive into the set, writes `latest.json` from the signatures with an entry for
   each of the MSI and the archive and checks it, writes `SHA256SUMS` again over the
   executable, the MSI, the disk image, the archive and `latest.json` with
   `assemble-release.sh`, which checks the disk image and the archive against the
   SHA-256 values that `sign-macos` output, and uploads the files as
   `marshal-release-signed`.
8. `attest` downloads `marshal-release-signed` and fails unless it holds exactly
   that version's six files, `SHA256SUMS` lists exactly the other five, and
   `sha256sum --check --strict` passes. It then attests the build provenance of the
   executable, the MSI, the disk image, the archive and `latest.json` with
   `actions/attest`. It checks nothing out and installs no npm package.
9. `release` downloads `marshal-release-signed` and runs semantic-release. The gate
   makes the same check for the version semantic-release worked out in that run,
   before anything is tagged. semantic-release then pushes the tag and its note, and
   `@semantic-release/github` creates a draft release with the generated notes,
   uploads the six files, and publishes it. `mise run test:verify-release` tests
   the gate.

A failure of any job stops the run before any tag is pushed. The jobs and their
`needs` chain are the contract that M2 and M4, other children of roadmap
[#72](https://github.com/axross/runners/issues/72), extend
([Extending the Release Workflows](./release-extensions.md#extending-the-release-workflows)), and
`mise run check:release-shape` fails if they drift from it.

The runner image's definition is embedded in the library (see [Build](./build-images.md#build)), so a
change to it, such as a runner bump, reaches a host only through a new release and
an update.

### The Update Feed's Tools and Checks

[Updates](../marshal/updates.md#updates), under The Update-Feed Key, owns the installed
app's behavior and the key procedure.
[Security](../security/app-trust.md#updates-come-only-from-the-signed-feed) owns the
release-verification trust rules, and
[the extension contracts](./release-extensions.md#w4s-feed-pull-request-and-m4s-archive)
own what the feed adds to the release graph.

The release run signs the build's MSI and the Mac update archive and publishes
`latest.json`, the update feed, in three jobs of [`release.yaml`](../../.github/workflows/release.yaml):

- **`update-tool`** builds `cargo-tauri` and `marshal-feed-check` with
  [`build-update-tools.sh`](../../.github/scripts/build-update-tools.sh), the script
  the merge checks also run. [Dependency pins](../security/dependency-pins.md#pinning-convention)
  owns how the `tauri-cli` archive is pinned and checked.
  Its `timeout-minutes` is 15: twice the whole time of the merge checks'
  `update-feed` job, which runs the same checkout, toolchain, `cargo-deny` and
  script; its longest run measured took 6 min 59 s (run 46947392252), and twice that,
  rounded up to a whole five minutes, is 15.
- **`sign-update`** signs the build's MSI and the Mac update archive under the
  `release` Environment with its scripts, each marked `# sign-update: <name>`.
  [The extension contracts](./release-extensions.md#w4s-feed-pull-request-and-m4s-archive)
  own its checks and limits, and
  [Security](../security/release-authority.md#a-release-is-published-only-from-a-dispatch-on-main)
  owns its secrets.
- **`assemble-signed`'s feed steps** write `latest.json` with
  [`write-update-feed.sh`](../../.github/scripts/write-update-feed.sh), one
  `<platform>=<file>=<signature>` argument per signed file, `windows-x86_64` for the
  MSI and `darwin-aarch64` for the Mac update archive, check that
  `marshal-feed-check` is the binary `update-tool` built, run it on the feed against
  the committed release-verification key, and then call `assemble-release.sh` in its
  `signed` mode, so `latest.json` is in `SHA256SUMS` and the attestation. The feed
  check lists the build's `SHA256SUMS` for the MSI, which the build recorded. It
  takes the archive's hash through `--recorded <file>=<sha256>`, filled from
  `sign-macos`'s output, because `sign-macos` packs the archive after the build and
  the build's `SHA256SUMS` cannot list it
  ([Updates](../marshal/updates.md#updates), under The feed check, owns the option and its
  refusals).

### The Mac Update Archive

The Mac updater installs from `marshal-<version>-macos-arm64.app.tar.gz`, the same
signed, notarized `Marshal.app` that the disk image holds. Notarizing the disk image
notarizes the app in it, and the archive holds that app unchanged: the app is not
stapled on its own, as in the disk image. No release has packed, signed or published the archive yet: 0.3.0
came before M4's pull request 2 and carries no archive. The archive's path through
the release run:

1. `sign-macos` packs it after the disk image is stapled and hashed, with
   `COPYFILE_DISABLE=1 "$SYSTEM_BIN/tar" --no-mac-metadata --no-xattrs -czf <archive> -C <folder> Marshal.app`,
   in a step marked `# sign-macos: update-archive` with a 3-minute bound. The flags
   make every entry start with `Marshal.app/` and leave out AppleDouble `._`
   entries, since the updater drops the first path component of each entry unchecked.
   The step hashes the archive and hands the hash over as the job output
   `macos_update_sha256`; a later step uploads the archive as `marshal-macos-update`,
   outside `marshal-release` and the signed disk image's artifact. The job's `check` step
   keeps its file rule, which is the app archive and the disk image, and gains `tar`
   in its tool list.
2. `verify-macos` checks that the archive's hash is `sign-macos`'s output, that
   `check-update-archive.sh` accepts it (it lists an entry, every entry starts with
   `Marshal.app/`, no path component starts with `._` or is `..`, and no entry is a
   symbolic or hard link), that it unpacks
   to exactly one `Marshal.app`, and that this app's file list (with each file's
   executable bit), `Info.plist` values and code directory hash equal the disk image's
   app's, with its strict signature, team and designated requirement. The script is
   the one place the entry rules are written, and the merge checks' pack job runs it
   too. The `..` refusal is what keeps the updater's unchecked first path component
   safe: the plugin joins the rest of each entry's path and unpacks it. The link
   refusal keeps it safe from an entry that unpacks through a link an earlier entry
   created; the signed app holds none, since its layout is one executable, the
   icon and the notices.
3. `sign-update` signs it with `signer sign --app-version <version>`, as it signs
   the MSI, after refusing it unless its hash is `sign-macos`'s output.
4. `assemble-signed` copies it into the set, writes the `darwin-aarch64` entry,
   checks the feed with `--recorded`, and passes its hash to `assemble-release.sh`,
   which writes its line in `SHA256SUMS` after the disk image's and before
   `latest.json`'s.
5. `attest` attests it, and the release publishes it.

The app job measures `tar` as well as `ditto` and `hdiutil`, so a missing `tar`
fails before any secret is read. The dry run never packs the archive in the app job:
the merge checks' round trip does, below.

### The Round Trip in the Merge Checks

Five jobs of `merge-checks.yaml` run the round trip of the Mac update archive and the
MSI through the feed. The archive must be packed by macOS's `tar`, signed by `sign-update`'s own scripts,
which run only on Linux, and read by the updater on macOS, so the round trip crosses
systems:

1. `Decide Whether The Round Trip Runs` (`update-feed-scope`) decides whether the
   other four run.
2. `Update Feed Pack The Mac Archive` (`update-feed-pack`, macOS) downloads
   `marshal-macos-app`, refuses it unless its hash is the app job's `app_sha256`
   output, unpacks it with `ditto -x -k`, packs the dry run's
   `marshal-<version>-macos-arm64.app.tar.gz` with the same `tar` command and flags
   as `sign-macos`, runs `check-update-archive.sh` on it, which is CI's evidence that
   the flags work with the real `bsdtar`, and uploads the archive and hands its hash
   over as a job output. The job checks the repository out, without keeping
   credentials, to run the script, so that its entry rules are the ones `verify-macos`
   applies and not a copy of them. The plan had the job check nothing out and keep the
   rules inline; the maintainer approved the checkout in its place, and the job still
   holds `contents: read` and reaches no Environment or secret.
   `check-macos-app-jobs.mjs` holds its `tar` flags equal to `sign-macos`'s, holds
   that it and `verify-macos`'s `test-signed-dmg.sh` each run the script once and list
   no entry themselves, by pinning their `tar` lines to the pack and the unpack, and
   holds the checkout and the permission.
   `mise run test:update-archive` produces each refusal of the script.
3. `Update Feed Round Trip` (`update-feed`, Linux) signs the MSI and the archive and
   checks the feed, as described below.
4. `Update Feed In The App On Windows` and `Update Feed In The App On macOS`
   (`update-feed-app` and `update-feed-app-macos`) each run the app's updater test
   on the feed, since the updater reads only the running system's entry.

The first job runs on a push to main and on
pull requests that change any of these: the workflows `release.yaml`, `release-build.yaml`
and `merge-checks.yaml` in `.github/workflows/`; anything under
`.github/scripts/` or either crate `app/crates/feed/` or `app/crates/updater-parity/`; the
`app/tauri-cli.*` files; `app/Cargo.toml` or `app/Cargo.lock`; or,
in `app/crates/app/`, `Cargo.toml`, `tauri.conf.json`, `src/updates.rs`, anything
under `src/updates/`, and `tests/update_feed.rs`. On others the other four jobs are
skipped, so no required check waits. None reaches an Environment or holds a secret. Each
job's timeout is twice its longest measured whole-job time, rounded up to 5 minutes, as
the workflow's comments record. `update-feed` builds
the tools with `build-update-tools.sh`, the script `update-tool` runs, then
[`feed-round-trip.sh`](../../.github/scripts/tests/feed-round-trip.sh) makes a throwaway
key for the run, and
[`run-sign-update.sh`](../../.github/scripts/tests/run-sign-update.sh) runs `sign-update`'s
own scripts, extracted from `release.yaml` with
[`extract-run-scripts.mjs`](../../.github/scripts/tests/extract-run-scripts.mjs), on the
dry run's MSI and the packed archive with that key; the archive's hash, which
`sign-update`'s `check` step compares, is the pack job's output. The feed check passes
the feed `write-update-feed.sh` writes with both entries, taking the archive's hash
through `--recorded`, and refuses, with the diagnostic for each cause, a changed
MSI, a changed archive, a recorded hash that is not the archive's, an archive with no
recorded hash, another key's signatures, signatures for another version, and the
throwaway signatures against the release-verification key; the job's output is
searched for the key and its password. The
`update-tool` and `assemble-signed` text is not extracted: the round trip runs
the scripts those steps call. The two app jobs run `tests/update_feed.rs` to compare
the shared update client with the pinned Tauri verifier on the signed MSI or Mac
archive. Windows supplies the verifier through the test dependency
`marshal-updater-parity`. The production Windows GUI uses the native MSI installer.
Both verifiers must accept the intact file with the matching key and signed version.
The tests also cover tampering, key rotation, a different signed version and a valid
signature whose trusted comment omits the version.

### The Last Command-Line Release

The last command-line release is the CLI recovery release,
[`v0.2.0`](https://github.com/axross/runners/releases/tag/v0.2.0), published on
2026-12-01 (PST). It was cut after W1's installer pull request merged, not before it as
F0's plan required, and the app merges that followed do not satisfy that ordering.
It releases the complete program tree at `dc8e1ebcc0722997206487f3dcca2ae7e519cf02`,
W1's first parent, through the release workflow main had at the time. Its five files
are the Windows CLI executable `marshal-0.2.0-windows-x64.exe`, the CLI's MSI
`marshal-0.2.0-windows-x64.msi`, the bare macOS CLI `marshal-0.2.0-macos-arm64`, the
signed and notarized macOS package `marshal-0.2.0-macos-arm64.pkg` and `SHA256SUMS`,
and none is an app or a test helper.

The tag's `docs/operations/cli-recovery.md` opens the command-line guide, which
links to the procedures for installing and checking the command line on Windows and
macOS, migrating from a manual install, updating it, uninstalling it and rolling
back, at the same tag. Open that tag's document on GitHub, at
[`docs/operations/cli-recovery.md`](https://github.com/axross/runners/blob/v0.2.0/docs/operations/cli-recovery.md),
and use the procedures there rather than the app's blocks in this document. Replace
the path in that link to reach any other file at that tag, such as
[`docs/marshal-cli/signing.md#reading-a-signature`](https://github.com/axross/runners/blob/v0.2.0/docs/marshal-cli/signing.md#reading-a-signature),
which holds the commands that read the command line's signed macOS package. The recovery guide
distinguishes the release's workflow commit from the program commit it built. Its
optional check blocks hold a `REPLACE_WITH_RELEASE_VERSION` placeholder in their
`version` assignment, which is `0.2.0` for this release, and its rollback blocks stay
pinned to `0.1.0`. Its program tree keeps the
command line's runtime documentation and embedded inputs. The commit before W1's
installer pull request on main, its first parent, holds the command line and
everything that pull request removed.

Moving a host from the command line to the app is that release's uninstall procedure
for the command line, then [the Windows app installation procedure](./install-on-windows.md#installing). The command line's MSI and
this one are separate products that share `%LOCALAPPDATA%\Programs\marshal\`, so
uninstalling the command line removes `marshal.exe` and its `PATH` entry and leaves
Marshal's files, and `where.exe marshal` then finds nothing.

### What the Release Tests Cover

Each of these runs in `mise run check`, on Linux, with no signing identity and no
secret:

| Task                                | What it covers                                                                                                                                                                                                           |
| ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `mise run check:release-shape`      | Reads the `.yaml` and `.yml` workflows and fails unless the rules listed under this table hold.                                                                                                                          |
| `mise run test:release-shape`       | Runs that check against the unchanged workflows, then against copies altered one change at a time, and expects each to fail.                                                                                             |
| `mise run test:assemble-release`    | Runs `assemble-release.sh` against temporary directories: both modes, the two or five lines in order, and a refusal for another file set, a changed file, a wrong hash or a wrong argument count.                        |
| `mise run test:verify-release`      | Runs the release gate against temporary directories, and checks that `.releaserc.json`'s asset globs match exactly the six files the gate passes.                                                                        |
| `mise run test:set-release-version` | Runs the version stamp against copies of the CLI's and the app's manifests and lockfiles, and the committed ones: only the versions they own change, and a file that does not hold the placeholder is refused unchanged. |

`mise run check:release-shape` enforces these rules. They apply to every `.yaml` and
`.yml` workflow, unless a rule names a file or job. Each failure names its rule, and
a workflow that cannot be read or a missing `release.yaml` or `release-build.yaml`
fails it too.

- **The Environment.** Only `release.yaml`'s `sign-update` and `sign-macos` declare
  one, at job level, and each declares `release`. No step does, and no job of another
  workflow does.
- **Triggers.** `release.yaml` is triggered by `workflow_dispatch` alone. A workflow
  that `pull_request` or `pull_request_target` triggers calls only local workflows
  (`./.github/workflows/...`), so the rule above covers what it calls.
- **The secrets.** No workflow reads a signing secret, whether by `secrets.APPLE_*`,
  `secrets.UPDATE_FEED_*`, `secrets[...]`, `toJSON(secrets)` or `secrets: inherit`,
  except the entries below. No job of the release workflows reads any secret but
  `sign-update` and `sign-macos`. `sign-update` reads only the two update-feed secrets,
  and only in its sign step. `sign-macos` reads only the five Apple secrets, never
  `APPLE_INSTALLER_P12_BASE64` or an `UPDATE_FEED_` secret, each only in the step
  that needs it: the `check` step reads all five, the `keychain` step the Application
  certificate and its password, and the `notarize` step the three notary secrets.
- **The chain.** Every job of `release.yaml` but `plan` needs `plan` directly and
  carries `if: github.ref == 'refs/heads/main' && needs.plan.outputs.version != ''`.
  `update-tool` needs `plan`, `sign-update` needs `plan`, `build`, `update-tool` and
  `sign-macos`, `sign-macos` needs `plan` and `build`, `verify-macos` needs `plan`, `build` and
  `sign-macos`, `assemble-signed` needs `plan`, `build`, `update-tool`, `sign-update`,
  `sign-macos` and `verify-macos`, `attest` needs `plan` and `assemble-signed`, and
  `release` needs `plan` and `attest`. `sign-update`, `sign-macos`, `verify-macos` and
  `assemble-signed` carry their time bounds, and `always()` appears only on
  `sign-macos`'s clean-up and notary-log upload steps.
- **`sign-update`.** It runs on `ubuntu-latest`, holds exactly `contents: read`, sets
  `timeout-minutes` to at most 15, and sets no `shell:` and no `defaults.run.shell`. It
  checks out nothing, and its only actions are `actions/download-artifact` and
  `actions/upload-artifact`, each on a major tag with no `repository`, `run-id` or
  `github-token` input. Every `run:` starts with `# sign-update: <name>` and holds no
  `${{ }}`; the scripts run only system tools by `$SYSTEM_BIN` path, no package
  manager, fetcher or interpreter, and refer to no file of the repository, to
  `GITHUB_PATH`, `GITHUB_ENV` or `GITHUB_OUTPUT`, and assign none of `PATH`, `BASH_ENV`
  and `ENV`. Exactly one `# sign-update: sign` step runs the signer, as
  `"$SYSTEM_BIN/unshare" --map-root-user --net`, on one line pinned as written, which
  is the job's only use of `$SYSTEM_BIN/unshare`, and it reads exactly the two secrets
  into `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Exactly one
  `# sign-update: userns` step comes immediately before it and is the one `sudo`, in
  the text the release record pins: guarded by the limit file existing and not being 0.
- **`sign-macos`.** It runs on `macos-latest`, holds exactly `contents: read`, sets
  `timeout-minutes` to at most 60, checks out nothing, and its only actions are
  `actions/download-artifact` and `actions/upload-artifact`, each on a major tag with
  no `repository`, `run-id` or `github-token` input. Every `run:` starts with
  `# sign-macos: <name>` and holds no `${{ }}`; the scripts call each signing tool by
  its absolute `$SYSTEM_BIN` path, run only commands from a short list, and assign none
  of `PATH`, `BASH_ENV` and `ENV`. Its `hdiutil create` arguments equal the app job's.
  The marker of a script may hold hyphens, as `# sign-macos: update-archive`. Its
  `macos_update_sha256` output is exactly `${{ steps.update.outputs.update_sha256 }}`;
  its one `update-archive` step has `id: update` and holds
  `archive="update/marshal-${VERSION}-macos-arm64.app.tar.gz"` and
  `echo "update_sha256=${hash}" >>"$GITHUB_OUTPUT"` once each; and it uploads `update`
  as `marshal-macos-update` once. The clean-up step and the notary-log upload carry
  `if: always()`, and no other step of it carries a condition.
- **`verify-macos`.** It runs on `macos-latest`, holds exactly `contents: read`,
  declares no Environment, sets `timeout-minutes` to at most 20, and checks out with
  `persist-credentials: false`. No step of it uses an `actions/cache` action, and no
  step of it carries an `if`. It downloads `marshal-macos-update` into `update` once
  and calls `test-signed-dmg.sh` once, with seven arguments, the seventh being
  `"update/marshal-${VERSION}-macos-arm64.app.tar.gz"`.
- **`update-tool`.** It runs on `ubuntu-latest`, holds exactly `contents: read`, sets
  `timeout-minutes` to at most 15, checks out with `persist-credentials: false`, uses
  `jdx/mise-action` with `cache: false` and no `actions/cache`, runs
  `build-update-tools.sh`, and sets no `shell:`.
- **`assemble-signed`.** It runs on `ubuntu-latest`, holds exactly `contents: read`,
  sets `timeout-minutes` to at most 10, checks out with `persist-credentials: false`,
  calls `assemble-release.sh` in its `signed` mode and `write-update-feed.sh`, and no
  step of it carries an `if`. Its `MACOS_DMG_SHA256` is exactly
  `${{ needs.sign-macos.outputs.macos_dmg_sha256 }}`, its one download of
  `marshal-macos-arm64-signed` has the pinned `path`, and the `cp` of the disk image
  comes from that path. Its `MACOS_UPDATE_SHA256` is exactly
  `${{ needs.sign-macos.outputs.macos_update_sha256 }}`, its one download of
  `marshal-macos-update` has the pinned `path`, one line names the archive, one `cp`
  copies it from that path, and the feed check run holds `--recorded` once, with the
  archive's name and `MACOS_UPDATE_SHA256`, and no other recorded hash. The feed check binary is hashed against the
  `update-tool` output by a block pinned as written and run once, after it, against the
  committed key, with `unsigned/SHA256SUMS` among its arguments and no override. After
  that run the script ends with the hash of `latest.json` and the `signed` call of
  `assemble-release.sh`, which passes the disk image's hash and then the archive's,
  with nothing between or after them, and no line before the
  run names `latest.json` unless it writes it with `write-update-feed.sh`.
- **`attest` and `release`.** `attest` holds exactly `id-token: write` and
  `attestations: write`, and its `subject-path` lists exactly the executable, the MSI,
  the disk image, the update archive and `latest.json`. Each downloads exactly one artifact,
  `marshal-release-signed`, and no step of `release` reads `needs.build`.
- **No way past a failure.** No job or step of `release.yaml` sets
  `continue-on-error`, and no job-level or step `if` uses `always()`, `failure()` or
  `cancelled()`, whatever their case and inner spaces. A step condition of `attest`
  or `release` that skips a step, such as `if: false`, is not seen.
- **The environment of `release.yaml`.** None of `PATH`, `BASH_ENV`, `ENV`,
  `SYSTEM_BIN` and `SYSTEM_SBIN` is an `env:` key at any level.
- **The dry run's `assemble`.** Its checkouts set `persist-credentials: false`, a
  script calls `assemble-release.sh` in its `unsigned` mode, and none writes `SHA256SUMS` itself, which means
  a `>` or `>>` redirection to it, `tee`, or `cp` or `mv` with it as the destination;
  reading it, as `cat` or `sha256sum -c` does, is not a write.
- **The Mac app job.** `app-macos` in `release-build.yaml` runs on `macos-latest` with
  a 45-minute timeout and uses no action but `actions/checkout` and
  `actions/upload-artifact`. It uploads `marshal-macos-app` once and no other artifact,
  and its `app_sha256` output is the workflow's. A step with no condition checks that
  `rustc`'s host target is `aarch64-apple-darwin`, and another writes the version with
  `set-release-version.sh "$VERSION"`, from `inputs.version`, before any step that runs
  cargo. It builds with `--locked` and `cargo tauri build ... --no-sign`, and no step
  runs `codesign` to sign, `security import`, `notarytool` or `stapler`. `assemble`
  does not need it. Its `Check The Signing Tools` step has no condition, fails when a
  tool is missing, measures `ditto`, `hdiutil` and `tar`, looks up `notarytool` and `stapler`
  with `xcrun --find`, and runs the openssl decode the Mac signing jobs use.
