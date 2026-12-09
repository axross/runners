---
type: Specification
title: "Signed updates and drain outcomes"
description: "When does the app install an update, wait for a job, or prompt again?"
---

# Signed updates and drain outcomes

## Updates

W4 ([#78](https://github.com/axross/runners/issues/78)) owns this section. An
installed app, on Windows and on the Mac, updates itself from a signed feed: it asks its
agent to drain, waits for the jobs already running to finish, and installs the new
release. Windows installs the MSI; the Mac exchanges its bundle in place.
[Security](../security/app-trust.md#updates-come-only-from-the-signed-feed) holds
the rules the update path is reviewed against, and
[CLI](../marshal-cli/agent-lifecycle.md#the-update-drain) holds the agent's drain.

The maintainer's update-feed public key, minisign key ID `6F39E3131E21E1E4`, is
committed in `app/crates/feed/application-feed.json`. The macOS Tauri installer carries the same key. A release published before the one that first carries
the feed has no `latest.json`, so a check finds no feed and changes nothing; an app with no
committed key, or a development build at `0.0.0-dev`, never reads the feed.

**Checking.** The app reads
`https://github.com/axross/runners/releases/latest/download/latest.json` when it
starts and every hour after, through the app's Rust HTTP client. A check gives up after 30 s; a failed one is logged and shown in the Settings tab's
Updates row, and changes nothing else. For a release newer than its own, the app checks the download address (`https`,
`github.com`, under `/axross/runners/releases/download/`), downloads the update file
(the MSI on Windows, the app archive `marshal-<version>-macos-arm64.app.tar.gz` of the
feed's `darwin-aarch64` entry on the Mac) within 10 minutes, and verifies the file against the application key. The trusted comment in its signature
must name the feed's version.
Only then does it hold the update, and it does not check again while it holds one. A
feed with no entry for the platform gives nothing to take: the app logs that the feed has no release it takes.
Windows checks the signed bytes for the MSI compound-file header before draining.
It passes the verified MSI bytes to the native installer. On macOS the
Tauri updater receives the selected entry and rechecks the archive signature at
install time.

**Draining.** Holding a verified update, the app asks its agent for
`drain_for_update` once the agent is running or stopped, no drain is under way and no
action of the window waits for an answer. While the agent resumes, builds or stops,
or another client's drain is under way, it waits; a refused drain is asked again a
minute later. While the agent drains, the window's summary line, the menu's first line
and the live region read `Updating to <version>: waiting for <N> runner(s) to finish`,
or `Updating to <version>` when it waits for none; the icon's tooltip reads the same
after the prefix `Marshal:` and in lower case, as `Marshal: updating to <version>:
waiting for <N> runner(s) to finish`. Start All and Build stay unavailable. Stop all
stops every runner and the agent ends for the update with the runners stopped by you;
Quit installs nothing.

**What the window shows.** The Settings tab's "Marshal" group has an Updates row, in
plain text with no warning style, link or button, and it raises no chip, for a failed
update too. It says the latest outcome: not checked yet; up to date; the feed having no
entry for this computer, with the publishing-error sentence that asks for a report at
github.com/axross/runners/issues; a failed check, with its time, its reason where the
session has one (the feed could not be reached, its contents are not valid, it names a
download address Marshal does not take, or the download failed) and when the next check
is; a verified update held, never read as up to date, with why it has not begun to
install (it waits for the running jobs, or the agent cannot drain); the drain, in the
words of the header's line; or a failed update, with its reason and, except for a Mac
copy that cannot replace itself and a new app that did not open, when the next check is.
Each state's first line is in the normal tone and its second in the low tone. A failed
update stays recorded after a later outcome, which the row then lists before the
failure's first line; a Mac copy that cannot replace itself is left out while an update
waits or drains, because that check found the copy replaceable. The failure of a Mac
whose bundle was exchanged but whose new app did not open reads "The update to
`<version>` is installed, but Marshal did not open it: `<reason>`." and then asks to
quit and open Marshal again; from the code, not from a device, the Mac then refuses to
start its agent, so its window may show the full-window message in place of the tab. The
times are the session's: a check's start, and the next check an hour after the check or
the dropped update that set it. [Settings](./settings.md) holds the row's place in the
group.

**Installing on Windows.** The session waits up to 60 seconds for the agent from
its own drain to exit, using a Windows process handle. It must then write the
restart record with the runner state before it can hand the verified MSI to the
native installer. The installer stages the bytes under
`%LOCALAPPDATA%\Marshal MSI staging\<GUID>.msi` and launches the system
`msiexec.exe` with `/i <staged path>`, `/passive`, `/promptrestart`,
`AUTOLAUNCHAPP=True` and `LAUNCHAPPARGS`. It quotes the original GUI arguments
for both the MSI property and the relaunched process, including empty arguments,
embedded quotes and trailing backslashes. Windows Installer shows progress, and
the [per-user WiX package](../marshal-cli/release-artifacts.md#installers) relaunches
the app from its installed path.

Once the installer starts, the session ends the old GUI. If the agent's exit
cannot be confirmed, the record cannot be written, staging fails or the
installer cannot start, the GUI stays open. The session drops the update,
removes its restart record, reconnects with the prior runner state and checks
again in an hour. The [Windows qualification procedure](./windows-update-qualification.md)
covers both the running and operator-stopped cases.

**Installing on the Mac.** The session also waits for the agent to exit and
attempts to write the restart record. The agent's process is watched through the child the app started, whose end its own wait reports, and
otherwise with `/bin/ps`, matched by the process's start time, so a reused process ID is
not taken for the agent. `ps` runs in UTC and the C locale, so a time zone or daylight
saving change cannot alter the start time it reports. It answers only by exit 0 with the
start time (running) or exit 1 with nothing (no such process); any other outcome is no
answer, which reads as still running, never as exited, and when the first look gets none
the app logs that the agent's process cannot be watched and installs nothing. To install, the plugin verifies the archive again and
exchanges `Marshal.app` in place, and the app starts a `/bin/sh`, in its own process
group, that waits for the app's process to end and then opens the new bundle at the same
path with `/usr/bin/open`; the app then ends. The record is in
`~/Library/Application Support/marshal/` and applies as on Windows. A bundle is replaced
only when the check passes that it can do so without an administrator's password; the app
makes it before a download and again before the exchange, as the next paragraph says. A
copy that runs from outside `/Applications` and `~/Applications`, which the location guard refuses
an agent, has no updater: it reads no feed, downloads nothing and drains nothing, since
it would replace a bundle that no agent of its own runs from.

**A bundle the app cannot replace.** Before it downloads or drains for an update, the
Mac app checks that it can make an entry in its bundle's folder and that the bundle
belongs to its user. The owner it reads is that of the path the updater moves, so a
symlink at the bundle's path counts by its own owner, not by its target's. If not, nothing is downloaded, drained or installed, and the log
says once for that version, at warning level, `The update to <version> is available, but
Marshal cannot replace itself`, with the folder that cannot be changed or the bundle
that belongs to another user. In the expected case this keeps Tauri's updater from
reaching its fallback for a refused exchange, which asks for an administrator's password
through an AppleScript prompt; an exchange refused after a passed check still reaches it,
a risk [App trust](../security/app-trust.md) accepts. The app stays at its version, and
the next hourly check looks again. A bundle
copied in by another account, or installed with `sudo`, belongs to that account: give it
to the user who runs Marshal, with `sudo chown -R "$(id -un)" /Applications/Marshal.app`
run by an administrator. A standard user cannot make entries in `/Applications`, so on
such an account move `Marshal.app` to `~/Applications` instead, which the location guard
also accepts. Installing Marshal again from the disk image also fixes it.

**After a failed install on the Mac.** The plugin's macOS install exchanges the two
bundles in one step where the file system can, and otherwise moves the old bundle aside
and moves it back if the new one does not move in. A failure before the exchange, and one
that the plugin puts right by moving the old bundle back, leave `Marshal.app` in place,
and the running app stays as it was: the app drops the update, starts its agent again as
after any failed install and checks again an hour later.

Only when the move back fails too does the plugin keep the old bundle as `Marshal
(previous version).app` beside it, or in the home folder, or, if neither can be written,
in the system temporary folder, which macOS empties on its own. Then nothing is at
`Marshal.app`. The running app keeps its icon, since its process and its open files are
untouched, but it cannot start an agent from a path that holds no file, so it refuses
(`OwnExecutable::check`: `the executable <path> cannot be read`, and the connect step
logs `The agent was not started`), and the window shows lost contact until Marshal is
restored and opened again. The app logs `The update's installer did not start: the update
could not be installed and the previous version could not be put back; it was kept at
<path>, so move it back to <bundle> to run Marshal again`. To restore it, quit Marshal,
move that bundle back to `Marshal.app` in Applications (replacing what is there), and
open it, or install from the disk image.

**The rehearsal build.** The app crate's `rehearsal` feature, off by default, is for manual Mac and
[disposable Windows rehearsals](./windows-update-qualification.md). No workflow or task enables it, and
`app/crates/feed/tests/feed.rs` fails if one does. It takes three values when the build
is made, and the build fails without them:

- `MARSHAL_REHEARSAL_FEED`: the local test feed's address, in place of the committed
  `latest.json` address;
- `MARSHAL_REHEARSAL_PUBLIC_KEY`: the throwaway key, in the base64 form `tauri.conf.json`
  holds, in place of the committed key;
- `MARSHAL_REHEARSAL_DOWNLOAD_PREFIX`: the address every download must start with, ending
  in `/`, in place of the rule for this repository's release files.

On Windows, rehearsal uses the production native MSI installer with these test
feed settings. The rehearsal client accepts its local feed over HTTP and requires the throwaway key's
signature to name the offered version. On the Mac the installer also uses that key and
keeps `requireSignedVersion`. A default build
carries the committed feed, key and download rule and no `dangerous` option, which a test
of `marshal-feed` shows. For example:

```bash
MARSHAL_REHEARSAL_FEED=http://127.0.0.1:8765/latest.json \
MARSHAL_REHEARSAL_PUBLIC_KEY="$(cat rehearsal.key.pub)" \
MARSHAL_REHEARSAL_DOWNLOAD_PREFIX=http://127.0.0.1:8765/download/ \
cargo build --locked --release -p marshal-app --features rehearsal
```

That builds the executable. The Mac rehearsal puts it in its own `Marshal.app`; the
Windows procedure packages it with the per-user MSI. A
rehearsal build needs a version other than `0.0.0-dev`, since a development build never
checks. `.github/scripts/set-release-version.sh <version> [<repository root>]` gives it
one: it writes `<version>`, which must be `X.Y.Z` or `X.Y.Z-<prerelease>`, over the
`0.0.0-dev` placeholder in the CLI's and the app's `Cargo.toml` and `Cargo.lock`, and
refuses files that no longer hold the placeholder. Run it on a scratch copy of the
checkout, named by the optional root, so that the checkout keeps its placeholder.

**The Mac updater's tests.** The tests of the Mac entry (taken only when newer, from an
allowed address, with a signature that verifies and names the feed's version, and
refused for a changed archive, another key or another version), of the replaceability
check, of the exchange into a temporary folder standing for Applications, of an install
that fails after the signature verified and leaves the bundle in place, of the relaunch
order, of the watch on a process that the app did not start (including a running process
whose recorded start time differs) and of the not-restored report are unit tests of `marshal-app` built for macOS
only, with throwaway-key fixtures described in
`app/crates/app/tests/fixtures/mac-update/README.md`. `mise run test:app` does not run
them; on a Mac, the command that [Testing](../conventions/testing.md#check-commands)
gives for the Mac updater's tests does, and the `app-macos` job of `merge-checks.yaml` runs them on a macOS hosted
runner. A test that makes a folder unwritable fails when run as root.

**The Mac entry in the feed round trip.** `tests/update_feed.rs` runs on macOS too, in the
merge checks' `Update Feed In The App On macOS` job. It reads the `darwin-aarch64` entry of
a feed whose archive a macOS job packed with the `tar` command and flags of `sign-macos`
and the Linux `update-feed` job signed with a throwaway key, and it accepts the archive and
refuses a changed archive, another key and another version, as the Windows job does for the
MSI. The pack job also checks the archive's entries on the real `bsdtar`, with the script that
`verify-macos` runs on the release's archive: each entry starts with `Marshal.app/`, and
no path component starts with `._` or is `..`, and no entry is a link. No pull request
run reaches an
Environment. [The Mac update
archive](../marshal-cli/release-artifacts.md#the-mac-update-archive) and the round trip's
jobs are owned in Release artifacts.

**A lost connection during the drain.** If the agent's process still runs, the app
reaches it again without starting another. If the agent's first snapshot still shows
this app's drain, for the same version and process, the drain was past its last steps
and goes on, and its `ending` installs as above; otherwise the app asks again. If no
agent answers while the process still runs, the app waits for it to exit as after
`ending`. If it has
exited, the agent ended unexpectedly: the app installs as above, and the record says
the runners stay stopped if the last state it heard keeps them stopped, as the
restart after a drop reads it. When nothing installs, the agent is started again
stopped or running as `ending`, or that last state, said.

**The record.** `update-stopped-by-you.json` in `%LOCALAPPDATA%\marshal\` (on the Mac,
`~/Library/Application Support/marshal/`) names the
update's version, when it was written, and `running`, whether the runners were
running; a record without `running` is one written before it was added, and keeps
them stopped. A launch of that version within 30 minutes of it starts the agent
running when `running` is true and stopped otherwise, without consulting
`start_runners_on_launch`, so an update never undoes a stop by you or by a signal;
every launch removes it, so it applies once. Without a record that applies, a launch
is fresh.

**An older agent.** An app that finds a running agent older than the agent it starts,
for example after an installer was run by hand, asks it to drain for that version and
then starts its own agent, stopped unless `ending` said the runners were running.
The comparison is with the version of the `marshal-cli` library the app links, which
the agent gives in `welcome`, not with the app's own package version, so a release
that stamps the two differently does not replace the app's own agent again and again.
An older agent that does not list `drain_for_update` is used as it is, logged once,
and nothing installs while it runs.

**After Windows Installer starts.** A successful launch confirms only that
Windows Installer took the handoff. If it rolls back the upgrade and Marshal
stays closed, open Marshal from the Start menu. The app applies its normal
launch settings when the restart record names a different version. On startup
it removes released staging files and retries files still held by an installer.
The unsigned executable may lose its place in the notification area after an update.

**The feed check.** The `marshal-feed` crate holds the address rule and the same
signature rules the plugin applies, and builds `marshal-feed-check`, which the release
run uses on the feed it writes before anything is published:

```text
marshal-feed-check [--public-key <file>] <latest.json> <version> <SHA256SUMS> <platform>=<file>... [--recorded <file>=<sha256>]...
```

It checks the feed's version, that it has exactly the given platforms, each entry's
address under the release's tag, each file's SHA-256 against `SHA256SUMS`, and each
signature, and lists every problem. Without `--public-key` it checks against the
release-verification public key embedded when it is built, which is separate from the
application key in `application-feed.json`; [Security](../security/app-trust.md#updates-come-only-from-the-signed-feed)
owns that rule. `--public-key` selects a throwaway key for the merge checks' round
trip, and stays the first argument when it is given. Its tests use throwaway keys in
`app/crates/feed/tests/fixtures/`.

`SHA256SUMS` is the build's, and cannot list a file that a job after the build made,
such as the Mac's update archive, which `sign-macos` packs. `--recorded <file>=<sha256>`
hands over that file's hash instead, taken from the job's output and not from an
artifact. The option may be repeated and may stand anywhere after `--public-key`. A
file it names is not looked up in `SHA256SUMS`, and is checked against the hash it
carries. The check refuses:

- an entry that is not a file name and 64 lower-case hexadecimal digits;
- a name given twice;
- a name that `SHA256SUMS` lists too, so that no file has two recorded hashes;
- an entry that names none of the `<platform>=<file>` arguments.

**Where the feed stands.** The release run signs the build's MSI and the Mac update
archive, writes `latest.json` with a `windows-x86_64` and a `darwin-aarch64` entry,
checks it with the feed check against the committed release-verification key, passing the
archive's hash from `sign-macos` through `--recorded`, and publishes it, attested, with
`SHA256SUMS` listing it and the archive. A feed published before the release run signed
an archive has no `darwin-aarch64` entry, so a Mac check on it finds none for its
platform, which the app reads as no release, and changes nothing. 0.3.0, the first release
after W4's last pull request, was the first to carry a feed, and its feed has only the
Windows entry. The first release after M4's pull request 2 will be the first to carry the
Mac entry. [The update feed's tools and
checks](../marshal-cli/release-artifacts.md#the-update-feeds-tools-and-checks)
owns the jobs and the scripts.

### The Update-Feed Key

The key is a minisign key made by `tauri signer generate`, protected by a password.
Agents never handle the private key or its password.

The maintainer manages the key as follows:

- **Generation.** Generate and publish the public key as follows:
  1. Generate the key on your own machine with a password.
  2. Post the public key on [#78](https://github.com/axross/runners/issues/78).
  3. Set `pubkey` in `app/crates/feed/application-feed.json` and the macOS installer’s
     `plugins.updater.pubkey` in `app/crates/app/tauri.conf.json`. For the initial
     release, commit the approved public key separately in
     `app/crates/feed/release-public-key.txt`.

  The application and release-verification keys now committed have the minisign key ID `6F39E3131E21E1E4`.

- **The two secrets.** The maintainer stores the private key, the whole text of the
  file `tauri signer generate` wrote, as the `release` Environment secret
  `UPDATE_FEED_SIGNING_KEY`, and its password as `UPDATE_FEED_SIGNING_KEY_PASSWORD`.
  Only `sign-update`'s sign step reads them.
- **The offline backup.** The maintainer keeps a copy of the key file and of the
  password offline, the two stored apart, and reports on the tracking issue that the
  secrets and the backup exist before a release is signed with them.
- **Rotation.** Installed apps trust one key, so a new key is introduced through a
  release:
  1. Update both copies of the app public key, retaining the old public key in the separate
     release-verification source. Sign the transition release with the old key,
     which the installed apps and the publication check both accept.
  2. Replace the two secrets with the new key and its password, and switch the
     committed release-verification source to the new public key, only after the
     maintainer confirms that the hosts have taken that release and before
     publishing the next release. A mismatch blocks publication; no override
     bypasses the check.
  3. Reinstall any host that missed the release in step 1 from a newer release's
     MSI.
- **Loss.** Without the old key no installed app accepts a new one through the feed.
  Recover as follows:
  1. Generate a new key.
  2. Commit its public key in both the app and release-verification sources.
  3. Release with the new signing key.
  4. Reinstall each host from that release's MSI.
- **A leak.** Rotate at once, as above.
