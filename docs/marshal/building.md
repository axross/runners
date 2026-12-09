---
type: Procedure
title: "Building Marshal"
description: "Which build, manifest and tool pin produce the app on each platform?"
---

# Building Marshal

## Building the App

The app's workspace is built with Cargo like the CLI, and the Tauri crate also needs
a platform web view, so the whole workspace builds only on Windows and, for
[The Mac App](./mac-app.md#the-mac-app), on macOS. The CLI document
lists the gates that run without it under [The App Workspace](../marshal-cli/toolchain.md#the-app-workspace).

The release executable is built with `cargo tauri build --no-bundle` in
`app/crates/app`: Tauri's bundler is not used, because it writes a per-machine
installer and fetches tools this project does not pin, and the release workflows build the
installer. The manifest already carries the feature lists the tool would
write, and the generated permission files are checked in, so a build changes no tracked
file; the Windows job fails if it does, or if it leaves a file that is neither tracked
nor ignored. Tauri links the Visual C++ runtime statically and uses the Universal C
Runtime that Windows 11 includes.

### Select the experimental GPUI build

From `app/` on Windows x64 or Apple silicon, build the same executable with:

```sh
cargo build --locked -p marshal-app --bin marshal-app --no-default-features --features gpui-shell
```

The default feature is `tauri-shell`, which the release workflows use. The
experimental build selects GPUI Kit 0.12.0 with Base and the Pre 0.3.15 engine.
Both shells dispatch the agent, diagnostic exporter and Unix shims before
starting a graphical runtime. They share the session, the installation-location
check and the launcher for child processes.

The GPUI shell owns a Tokio runtime for the session. The foreground event loop
owns the presentation state. Closing the last window leaves the session running.
On Windows, click the notification icon to open Marshal, or right-click for its
menu. On macOS, use the menu bar icon. Launching the executable again asks the
resident GUI to show its window. **Quit Marshal** uses the session's runner
policy from either menu. A sign-in launch keeps the session in the tray until
a window is requested.
The GPUI merge checks build and exercise the executable on both native hosts.
Release installers and updates continue to use the Tauri build.

### Engine for full parity

Use **GPUI Pre 0.3.15** with Kit/Base 0.12.0 for the Windows x64 and Apple
silicon parity work. This is the engine in the app lockfile, the tray prototype
has passed build and process checks on both targets, and both dependency graphs
have a reviewed licence policy. Keep Tauri as the packaged baseline through the
migration. The decision rests on integration and compatibility evidence. A
performance advantage for either shell has yet to be measured.

| Concern                     | Pre in Marshal                                                                                                                                                                                                                                      | Fast 0.1.20 alternative                                                                                                                                                                                      |
| --------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Windows executable          | Pre embeds a manifest with Common Controls v6, per-monitor DPI awareness and as-invoker execution. Keep a single manifest when adding Marshal's icon and version resources. Inspect the final executable and its test executables during packaging. | Kit enables `windows-manifest-provided-by-host`. Fast skips its own manifest and the host must supply the required settings.                                                                                 |
| List redraws                | An explicitly cached entity with a definite size can reuse the rendered subtree until notification or a bounds or text style change. A new window starts a new frame cache.                                                                         | Fast retains subtrees and can reuse clean portions around dirty nested cached views. The gain depends on which rows change and which entities receive notifications.                                         |
| Licensing and compatibility | Kit, Base and Pre declare Apache-2.0. The target-specific dependency exceptions and shader/text notices are documented. Windows and macOS CI exercise the native shell.                                                                             | Fast declares Apache-2.0. This source comparison supplies no target-specific dependency audit, native test result or timing for a Fast binary. A future trial needs a separate Fast-only build and lockfile. |

Sources for the comparison are [Kit's engine features](https://docs.rs/crate/gpui-kit/0.12.0/source/Cargo.toml),
[Pre's resource script](https://docs.rs/crate/gpui-pre/0.3.15/source/build.rs),
[Pre's view cache](https://docs.rs/crate/gpui-pre/0.3.15/source/src/view.rs),
[Fast's manifest switch](https://docs.rs/crate/gpui-fast/0.1.20/source/src/fast/windows_manifest.rs),
[Fast's cached subtree reuse](https://docs.rs/crate/gpui-fast/0.1.20/source/src/fast/splice.rs),
the [dependency policy](../security/dependency-pins.md#the-apps-dependencies)
and [licence notices](./notices.md#licence-notices).

Keep the session, latest view and ordinary draft alive in the resident GUI.
Closing the main window destroys its native window. Reopening creates a window
and fetches the current view. Keep token text and its undo history out of
resident drafts. Keep the tray and menu on the native UI thread using
`tray-icon` and `muda`. A secondary launch activates the resident GUI. Windows
requests headless mode after the last window closes. macOS restores accessory
activation when the main window closes.

### Native comparison record

The tray precursor's CI jobs passed on both supported platforms. These elapsed
times include different build and test steps and describe CI workload only.

| Hosted job                        | Windows                                                                                | macOS                                                                                 |
| --------------------------------- | -------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| Tauri app build job               | [18m 30s](https://github.com/axross/runners/actions/runs/48222622838/job/148026506791) | [1m 57s](https://github.com/axross/runners/actions/runs/48222622838/job/148026507504) |
| Pre shell build and process tests | [5m 17s](https://github.com/axross/runners/actions/runs/48222622838/job/148026507129)  | [3m 37s](https://github.com/axross/runners/actions/runs/48222622838/job/148026507286) |

The following paired measurements are pending packaging on Windows x64 and
Apple silicon. Build each shell from the same revision in release mode. On each
OS use the same machine, display, resolution, scale, window size, input method
and agent fixture. Record the OS build, GPU, fixture revision, pool count and
build flags alongside results. Alternate shell order and retain individual
samples for first launch and warm reopen.

| Measure                  | Boundaries for both builds                                                                                                                                                                                            |
| ------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Sign-in readiness        | Measure from login launch to a responsive tray with the same agent state and the main window closed.                                                                                                                  |
| First open and reopen    | Measure from tray activation to the first interactive pool row. Close the window, then measure a second activation in the same resident process.                                                                      |
| Idle CPU, RAM and GPU    | Sample for 60 seconds after settling in tray-only, visible and closed-again states. Include the GUI, agent and attributed web content, renderer and GPU helpers. Record process IDs, memory metric and counter units. |
| List-update latency      | Replay the same ordered pool changes. Time each update from session delivery to the frame displaying the changed row. Record fixture length, median and p95.                                                          |
| Package size and CI time | Record MSI or DMG bytes and installed bytes per platform. Time equivalent build, test and packaging steps on the same runner image and cache state.                                                                   |

Interactive native evidence for this slice is outstanding on both systems.
On Windows use Japanese IME and Narrator. On macOS use the Japanese input
method and VoiceOver. Compose, convert and commit text in the routing label
and confirm that Enter commits the composition without submitting the form.
Tab to the unavailable action, record its spoken name, state and reason, then
try activation by keyboard, screen reader and pointer. Verify dialog focus on
open and return. With a synthetic test token, check the accessible value, copy,
cut, Undo and logs after accepted and rejected submissions and after hiding.
Reopen and verify that the ordinary draft survives. Record the observed
utterances, results and OS/AT versions with the [slice evidence](https://github.com/axross/runners/issues/265).

### The Build Script and the Test Manifest

[`build.rs`](../../app/crates/app/build.rs) declares the commands and has
`tauri-build` write the app's Windows resources, among them a manifest that asks for
version 6 of the common controls. The `common-controls-v6` feature needs it: the menu
and the web view runtime then import `TaskDialogIndirect`, which only that version
exports, and a process gets that version only when its manifest asks. `tauri-build`
links its resource into the binaries alone, so a test executable that links the Tauri
runtime, as `tests/ipc.rs` does, stopped at load with `STATUS_ENTRYPOINT_NOT_FOUND`
(`0xc0000139`) before it ran a test.

When the target is Windows with the MSVC environment, which the script reads from the
target's `CARGO_CFG_TARGET_*` variables and not from the host, `build.rs` also compiles
a manifest holding only that dependency with `embed-resource` and links it with
`cargo:rustc-link-arg-tests`, which Cargo gives to integration test executables. The
`app_unit` integration target compiles the same module tree as the library, including
the update tests that use a mock Tauri runtime. Its executable receives the manifest
alongside the IPC, policy and process integration tests. The app binary and its
`main.rs` tests keep the manifest, icon and version that `tauri-build` supplies.

The feature stays on, and no test is skipped to avoid the manifest. `tauri-build` 2.7
has no option to link its resource into every target; when a release has one, it
replaces this second manifest and the `embed-resource` build dependency.

### The `tauri-cli` Pin

[`app/tauri-cli.version`](../../app/tauri-cli.version) is the one place that sets the
version of `tauri-cli`: one line holding one exact `X.Y.Z`.
[`tauri-cli-version.sh`](../../.github/scripts/tauri-cli-version.sh) reads it and
refuses a file that is a range, a prefix or more than one line, so a loose value
never reaches `cargo install`. The Windows `app` job of
`merge-checks.yaml`, and the Windows leg and the `app-macos` job of `release-build.yaml`, install `tauri-cli` with
`cargo install tauri-cli --version "=<pin>" --locked` under `$RUNNER_TEMP`, with no
cache, so the tool compiles on every run. The release build that W1's installer pull
request (pull request 3) added reads the same file the same way, and so does W4's
`update-tool` job in `release.yaml`, which builds the update signer from the crate archive whose SHA-256
[`app/tauri-cli.crate.sha256`](../../app/tauri-cli.crate.sha256) commits. Do not
write the version anywhere else. To move it:

1. Look up the latest `tauri-cli` release, never recall it.
2. Change the one line of `app/tauri-cli.version`, and run `mise run check:app-pins`
   and `mise run test:tauri-cli-version`.
3. In the same change, write the new archive's line in `app/tauri-cli.crate.sha256`,
   `<sha256>  tauri-cli-<X.Y.Z>.crate`, with the SHA-256 of
   `https://static.crates.io/crates/tauri-cli/tauri-cli-<X.Y.Z>.crate` checked
   against the `cksum` the crates.io index lists for that version, and run
   `mise run test:update-tools`, which fails while the two versions differ.
4. Inspect the archive's `Cargo.lock`. The [signer patch](../../app/tauri-cli.signer-lock.patch)
   upgrades its locked `serde_json` to 1.0.157 before the advisory check and locked build.
   When upstream includes the fix, remove the patch and its application step together.
   If the patch is still needed, regenerate it against the verified lockfile and record
   the new preimage hash. Run the advisory check on the resulting signer lockfile,
   remove obsolete exceptions from [the signer policy](../../app/tauri-cli.deny.toml),
   and bring each new advisory to the maintainer.
5. Check the `tauri` crate's version in `app/Cargo.toml` is one the new tool supports,
   and let the Windows job run `cargo tauri build --no-bundle` against it.

Dependabot does not cover the pin, because it is not a crate of the workspace.
[Security](../security/dependency-pins.md#pinning-convention) records why the install
is an exception to the checksum rule.

The Windows job's timeout is 45 minutes, twice the 20 min 37 s the whole job took on
[#95](https://github.com/axross/runners/pull/95)'s green run, rounded up to whole 5
minutes.
