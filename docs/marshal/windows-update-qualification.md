---
type: Procedure
title: Qualify the native Windows MSI update
description: Exercise a signed upgrade through the installed GUI in a disposable Windows profile and collect the evidence for production cutover.
---

# Qualify the native Windows MSI update

Run both cases on a disposable x64 Windows VM from the candidate revision that selects
the native installer with `--features rehearsal`. The **baseline** is that revision
stamped 1.2.0. It contains the adapter under test. Its installed GUI must fetch and
install the signed 1.2.1 MSI. The maintainer can run this qualification when development
takes place on Linux. Record the revision and results in the delivery PR before changing
the production installer. [Manual rehearsal trust policy](../security/app-trust.md#updates-come-only-from-the-signed-feed).

## Build the two packages

Use Git Bash, the pinned Rust toolchain, MSVC and Windows SDK, WebView2, .NET for the
pinned WiX tool, Windows PowerShell and Python 3. Use a fresh directory in the
disposable user's profile. The packages have the real per-user UpgradeCode. Start with
a clean VM profile that has no Marshal install, tokens, configuration or running agent.
Fetch build tools and dependencies before disconnecting the VM from external networks.

From the candidate checkout in Git Bash:

```bash
set -euo pipefail
repo="$PWD"
work="$(mktemp -d "$(cygpath -u "$USERPROFILE")/marshal-qualification-XXXXXXXX")"
cd "$work"
unset CARGO_TARGET_DIR
mkdir packages engine bin
pin="$(bash "$repo/.github/scripts/tauri-cli-version.sh")"
cargo install tauri-cli --version "=$pin" --locked --root "$(cygpath -w "$work/tools")"
signer="$work/tools/bin/cargo-tauri.exe"
bash "$repo/.github/scripts/fetch-wix.sh" "$work/wix"
password="$(openssl rand -hex 24)"
"$signer" signer generate --ci --password "$password" --write-keys "$work/update.key" >/dev/null
export MARSHAL_REHEARSAL_FEED=http://127.0.0.1:8765/latest.json
export MARSHAL_REHEARSAL_DOWNLOAD_PREFIX=http://127.0.0.1:8765/download/
export MARSHAL_REHEARSAL_PUBLIC_KEY="$(cat "$work/update.key.pub")"
```

Make two fresh copies of the **same** candidate source. This example uses a commit.
For an uncommitted candidate, include its tracked edits and new adapter files in both
copies before stamping, and retain the source diff and hashes with the revision.
Record the host target from `rustc -vV` in the scratch app directory.

```bash
revision="$(git -C "$repo" rev-parse HEAD)"
for v in 1.2.0 1.2.1; do
  mkdir "$work/src-$v"
  git -C "$repo" archive "$revision" | tar -x -C "$work/src-$v"
done
for v in 1.2.0 1.2.1; do
  src="$work/src-$v"
  bash "$src/.github/scripts/set-release-version.sh" "$v" "$src"
  (cd "$src/app" && cargo build --locked --release -p marshal-app --bin marshal-app --features rehearsal)
  powershell.exe -NoProfile -File "$(cygpath -w "$src/.github/scripts/build-msi.ps1")" \
    -App "$(cygpath -w "$src/app/target/release/marshal-app.exe")" \
    -Notices "$(cygpath -w "$src/app/notices/THIRD-PARTY-NOTICES-windows.txt")" \
    -Version "$v" -Output "$(cygpath -w "$work/packages/marshal-$v-windows-x64.msi")" \
    -WixDirectory "$(cygpath -w "$work/wix")"
done
msi="$work/packages/marshal-1.2.1-windows-x64.msi"
TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$password" "$signer" signer sign \
  --private-key-path "$work/update.key" --app-version 1.2.1 "$msi"
cp -r packages tampered
printf x >> "tampered/${msi##*/}"
cp -r packages wrong-version
rm "wrong-version/${msi##*/}.sig"
TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$password" "$signer" signer sign \
  --private-key-path "$work/update.key" --app-version 1.2.2 "wrong-version/${msi##*/}"
unset password
(cd "$work/src-1.2.0/cli" && cargo build --locked --bin fake-docker)
cp "$work/src-1.2.0/cli/target/debug/fake-docker.exe" "$work/bin/docker.exe"
sha256sum "$work"/packages/*.msi "$work"/src-*/app/target/release/marshal-app.exe
cygpath -w "$work"
```

Use the printed Windows path as `$work` in PowerShell. Use the repository's
[manual helper](../../tests/manual/windows-update.py) from the candidate checkout
as `$helper` (for example, `$helper = (Resolve-Path tests/manual/windows-update.py).Path`
from the checkout). It serves exactly the local manifest and MSI, launches the installed
GUI with known arguments, and reads back the actual Windows process arguments.

## Prepare an offline agent

1. Disconnect the VM's external network adapter and leave loopback enabled. In this
   disposable user account, add `$work\bin` to the user PATH and set the **user**
   environment variable `FAKE_DOCKER_DIR` to `$work\engine`. Sign out and back in
   so Explorer, the installer-launched GUI and its agent see the settings. Check
   `(Get-Command docker.exe).Source` equals `$work\bin\docker.exe`. Use a VM with
   no other Docker client. The repository's stand-in supplies the expected image
   contract and records engine calls. No Docker daemon, runner registration or job is required.
2. Copy `tests/host-configuration/toml/accepted/windows-minimal.toml` from the
   checkout to `%LOCALAPPDATA%\marshal\config.toml`, creating the directory first.
   Keep the one example pool and leave `start_runners_on_launch` at its default of
   true. Install **only the baseline** from PowerShell:
   ```powershell
   $baseline = Join-Path $work 'packages\marshal-1.2.0-windows-x64.msi'
   $app = Join-Path $env:LOCALAPPDATA 'Programs\marshal\marshal-app.exe'
   $p = Start-Process msiexec.exe -ArgumentList "/i `"$baseline`" /passive /norestart" -Wait -PassThru
   if ($p.ExitCode -ne 0) { throw "Baseline install exited $($p.ExitCode)" }
   (Get-Item $app).VersionInfo.ProductVersion
   Get-FileHash $app
   ```
   Compare the version and hash with the 1.2.0 build. In the installed GUI, save the
   literal dummy token `qualification-only` for the fixture repository. With external
   networking disconnected, **Start all runners** can admit the pool and reach running
   with zero jobs. Confirm it passes resuming. A missing token can instead stop the
   agent with `no_pool_started`. Quit through the GUI and confirm both processes exit.
3. Take a VM checkpoint here, with the baseline installed, the helper stopped and
   the external network still disconnected. Restore this checkpoint before each case.
   Save evidence outside the VM before restoring it.

## Run once running and once stopped by the operator

1. Start a process and file trace in the VM, for example with Process Monitor.
   Capture process creation and exit, file opens, reads and deletions for Marshal,
   its staging owner and Windows Installer. Start capture before launching the GUI
   so a short-lived installer is observable. Start the server in a separate terminal:
   ```powershell
   py -3 $helper serve "$work\packages"
   ```
2. Run `py -3 $helper launch`. The installed GUI starts hidden with `--sign-in`.
   Open it from the tray. The server returns the manifest, then waits at the MSI
   request. In the **running** case confirm the agent has settled at running with
   no jobs. In the **stopped** case, wait for running, click **Stop all runners**,
   confirm if prompted, and wait for the stopped-by-you state. Capture the window
   and `py -3 $helper snapshot` in each case. The baseline agent's startup argument
   can differ from its current state. Record both PIDs and the state before release.
3. Within the ten-minute download window, type `OFFER` in the server terminal.
   Leave the GUI, agent and installer alone through the upgrade. Once the new GUI
   and agent have settled, run the checks below. Set `$state` to `'running'` or
   `'stopped'` to match the case. A nonzero helper exit fails the observation.
   ```powershell
   py -3 $helper snapshot --expect-agent $state
   (Get-Item $app).VersionInfo.ProductVersion
   Get-FileHash $app
   Test-Path "$env:LOCALAPPDATA\marshal\update-stopped-by-you.json"
   ```
   Expect two new PIDs, one GUI and one agent at the installed path, version
   1.2.1 and the newer EXE's hash. The helper compares decoded GUI argv including
   the empty value, space, embedded quote and final backslash. The agent must have
   launched in the expected mode and the window must show the corresponding state.
   The stopped case must stay stopped despite start-on-launch being enabled.
   The matching restart record must have been consumed (`False`).
4. In the trace identify the system `msiexec.exe` client by full image path, PID,
   parent, timestamp and command line. Capture `/i <staged MSI>`, `/passive`,
   `/promptrestart`, `AUTOLAUNCHAPP=True` and `LAUNCHAPPARGS`. Record the old agent
   exit before handoff, old GUI exit, installer read and new GUI/agent start.
   Expect `%LOCALAPPDATA%\Marshal MSI staging\<GUID>.msi`. Windows Installer
   inherits handles to the file and directory from the old GUI. Inspect the file's
   read-only sharing mode, the installer's successful read across GUI exit, and the
   new GUI's cleanup at startup or on retry after the installer closes its handles.
   Copy the path from the trace and verify
   `Test-Path -LiteralPath $stagedMsi` returns false. Preserve the sharing-violation
   and overlapping-attempt results from the adapter tests beside this trace. Record
   a missing client command or unobserved staged-file lifetime as an open check.

### Observe staging across GUI exit

In one successful case, use a second PowerShell terminal in the disposable
profile. Before releasing the offer, simulate an overlapping attempt by holding
a uniquely named file open with read sharing only. The handle models a staging
lock held by another installer. Capture its path alongside the actual installer's
different staged path.

```powershell
$stage = Join-Path $env:LOCALAPPDATA 'Marshal MSI staging'
[IO.Directory]::CreateDirectory($stage) | Out-Null
$other = Join-Path $stage ("{0}.msi" -f [guid]::NewGuid())
$held = [IO.File]::Open($other, 'CreateNew', 'ReadWrite', 'Read')
```

Set `$oldGui` to the baseline GUI PID in the snapshot. Start this probe, then
release the offer in the server terminal. It requests write access without writing
or truncating the file. Record the sharing violation while the installer is still
using its file. If cleanup has already removed the path, the timing was missed.

```powershell
Wait-Process -Id $oldGui
$files = @(Get-ChildItem -LiteralPath $stage -Filter '*.msi' -File |
  Where-Object FullName -ne $other)
if ($files.Count -ne 1) { throw 'Expected the active installer staging path' }
$stagedMsi = $files[0].FullName
try {
    $probe = [IO.File]::Open($stagedMsi, 'Open', 'Write', 'ReadWrite, Delete')
    $probe.Dispose()
    throw 'The staged MSI allowed write access after GUI exit'
} catch [IO.IOException] {
    if (($_.Exception.HResult -band 0xffff) -ne 32) { throw }
    "Sharing violation on $stagedMsi after GUI PID $oldGui exited"
}
```

Keep `$held` open through relaunch. Verify the real staged path disappears while
`Test-Path -LiteralPath $other` stays true. Dispose of `$held` in this terminal
with `$held.Dispose()`. Observe the new GUI's cleanup retry remove that now-released
path. Record both times. On an interrupted case, dispose of the handle and save the
trace before restoring the checkpoint.

## Check refused offers and recovery

Use a fresh baseline checkpoint for each refusal. Save the baseline process snapshot,
release the offer, and capture the app's refusal, the unchanged installed hash and
the absence of an installer launch in the trace.

- **Changed bytes.** Run `py -3 $helper serve "$work\tampered"`. This copy
  has an appended byte and the good package's signature.
- **Wrong signed version.** Run `py -3 $helper serve "$work\wrong-version"`.
  The unchanged bytes have a valid signature naming 1.2.2. The helper announces
  1.2.1. In both refusal cases expect the baseline GUI and agent PIDs to survive.
- **Staging failure and retry.** On a clean baseline, before launch, put a regular
  file at the expected staging directory path. In PowerShell:
  ```powershell
  $stage = Join-Path $env:LOCALAPPDATA 'Marshal MSI staging'
  New-Item -ItemType File -Path $stage -ErrorAction Stop
  ```
  Run the stopped case with the good package. Expect verification and drain, a
  staging error, zero installer launches, the baseline GUI still running, an agent
  reconnected stopped and no restart record. Remove only the file this case created.
  Leave the GUI running for the next hourly check. Release the good offer again
  and verify the stopped-case upgrade and staged-file cleanup.

## Regression checks and evidence

From `app/` on Windows, run the session and app tests for the candidate.
The first command covers exit timeout, disconnected and competing drains, Quit,
failed restart-record write and installer failure. The second includes verification
refusals and the Windows adapter tests when compiled for their declared features.

```powershell
cargo test --locked -p marshal-session --test session
cargo test --locked -p marshal-app --test app_unit
```

Run feature-gated adapter tests with the same three build variables as the rehearsal
and `cargo test --locked -p marshal-app --features rehearsal --test app_unit`.
Record the named cases and results, including zero launches for tampered bytes or
a mismatched signed version and removal of the restart record after a failed handoff.
Use the existing [merge checks](../../.github/workflows/merge-checks.yaml) for
`cargo test --locked --package marshal-app --test update_feed -- --ignored` with
`MARSHAL_UPDATE_FEED_DIR` pointing at the signed round-trip artifact. Retain the
[Test The MSI step](../../.github/workflows/release-build.yaml) result for real
upgrade, downgrade refusal and uninstall. [Verification commands](../conventions/testing.md).

For each case attach the candidate revision, tool versions, hashes, before/after
state and process snapshots, installer trace excerpts and the matching
[app and agent log lines](./session.md#logs) to the delivery PR. Mark unobserved
checks explicitly. Omit private keys, passwords and unrelated VM data. After saving
evidence, quit the new GUI, stop the server with Ctrl+C and remove Marshal through
Installed apps. Check that the installed EXE is gone. Revert or discard the
disposable profile and remove the scratch builds, fake engine, dummy credential
and signing key. Repeat the affected checks on the production-cutover revision.
