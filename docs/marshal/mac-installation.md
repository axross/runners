---
type: Procedure
title: "Installing the Mac app"
description: "Where must Marshal be installed, and how is it upgraded or removed?"
---

# Installing the Mac app

These steps apply to the [Marshal app bundle](../marshal/mac-app.md#the-bundle-and-the-disk-image).

## Installing, Upgrading and Uninstalling

Open the disk image and drag Marshal to Applications, then open it from there.
Marshal controls an agent only from a bundle directly in `/Applications` or
`~/Applications`: a copy opened from
the mounted disk image, Downloads or anywhere else starts no agent, says "Move Marshal
to Applications", and offers only Open Marshal and Quit Marshal; quitting it ends
only that copy. A Marshal that is moved, renamed or replaced while it runs is a
changed executable, so its agent stops every runner and ends, and the next copy
opened from Applications says why it ended: "The last agent ended because Marshal was
moved". The ending copy leaves an empty marker, `agent-ended-moved`, in
`~/Library/Application Support/marshal`, and that next copy removes it.

Marshal updates itself from the signed feed once a release carries the Mac's entry, which
the first release after M4's pull request 2 will do; 0.3.0's feed has a Windows entry only, and its
Mac app has no updater, so a Mac on 0.3.0 installs the next release by hand. The update waits for the jobs already running to finish, replaces its own bundle in
place and opens the new one, as [Updates](../marshal/updates.md#updates) describes. That
design is tested in CI on a macOS runner against a local feed and against a dry-run archive
signed with a throwaway key. It has not been checked
on a real Mac yet, so the exchange, the relaunch and the absence of an administrator's
password prompt are expected, not observed; that check is still pending and is the maintainer's run on a real Mac at the overhaul's final verification. The
update needs the user who runs Marshal to be able to make an entry in the bundle's
folder and to own the bundle, as [Updates](../marshal/updates.md#updates) says;
otherwise nothing is downloaded, and the log says why once for each version. A
copy that runs from outside Applications does not update. If an update could
not be installed and Marshal left the previous version beside it, in the home folder or
in the system temporary folder (the log names the path), quit Marshal, move that bundle
back to `Marshal.app` in Applications and open it, before macOS empties the temporary
folder; [Updates](../marshal/updates.md#updates) says more, and how to fix a bundle that
cannot be replaced.

To upgrade by hand, for example when Marshal cannot replace itself, quit Marshal, which
stops the runners, replace it in Applications with the new version, and open it. The
configuration, the logs, the golden VMs and the Keychain items are kept either way.

With the command line still running, the app shows that another Marshal holds the
runner lock. Stop it with `marshal stop`, then remove the command line with the
uninstall procedure of the guide at the last command-line release's tag, which
[The Last Command-Line Release](../marshal-cli/release-artifacts.md#the-last-command-line-release)
says how to open. For a manual copy at `~/.local/bin/marshal`, use that guide's macOS block under
Migrating From a Manual Install instead. From then on the app runs the pools.

To uninstall, quit Marshal and move it to the Trash. What it leaves, and how to remove
each:

| Left                                    | Remove it with                                                                                                                                                                                                                     |
| --------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The configuration and the agent's state | `rm -r ~/Library/Application\ Support/marshal`                                                                                                                                                                                     |
| The logs                                | `rm -r ~/Library/Logs/marshal`                                                                                                                                                                                                     |
| The web view's data                     | `rm -r ~/Library/WebKit/app.axross.marshal ~/Library/Caches/app.axross.marshal`                                                                                                                                                    |
| The golden VMs                          | `tart delete <name>` for each `marshal-golden-linux-...` and, with a macOS pool, `marshal-golden-macos-...` that `tart list --source local` shows                                                                                  |
| The bases in Tart's cache               | `tart delete <source>` for each `ghcr.io/cirruslabs/ubuntu` and `ghcr.io/cirruslabs/macos-tahoe-base` entry that `tart list --source oci` shows; the macOS base alone is a download of about 26 GB, and more once unpacked on disk |
| The login item                          | Turn "Open Marshal when I log in" (`start_at_login`) off in the Settings tab before quitting, or remove Marshal in System Settings under General, Login Items & Extensions; a login item left behind shows there without its app   |
| The instance lock                       | `rm /Users/Shared/.marshal-instance.lock`, once no Marshal, the app or the command line, runs on the Mac                                                                                                                           |
| Each token                              | Remove in the Tokens tab before quitting, or `security delete-generic-password -s app.axross.marshal -a github.com/<owner>/<name>`                                                                                                 |

A dry-run disk image from the release's dry run installs the same way; its bundle
version is `0.0.0`, so the next real release replaces it.
