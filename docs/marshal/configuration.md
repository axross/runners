---
type: Specification
title: "Marshal configuration and pool editor"
description: "How do token entry, file diagnostics and applying or discarding a pool edit work?"
---

# Marshal configuration and pool editor

## Configuration and Tokens

The agent reads the TOML configuration from `%LOCALAPPDATA%\marshal\config.toml` on
Windows and `~/Library/Application Support/marshal/config.toml` on macOS, which is
also the macOS control socket's folder, so the agent keeps it private (0700).
[The Configuration File](#the-configuration-file) says what the window shows of it,
and [The Agent's Configuration](../marshal-cli/resident-agent.md#the-agents-configuration) how the agent
loads it. The agent reads each pool's token
from the token store when it admits the pool and at each registration, never from a
file: it ignores the configuration's `tokenPath`, which the shared validation still
requires of a JSON configuration and the TOML format does not have. On Windows a token is a Credential Manager entry
for the repository, and on macOS a login-keychain item, with the names
[The Token Store](../marshal-cli/token-store.md#the-token-store) gives; either is entered in the main
window's Tokens tab, and the app never shows a stored token and never reads the store
itself.

When the configuration names organisation pools, the Tokens tab separates
Repositories from Organisations, with headings above the lists. An organisation
row uses the organisation's lower-case login and names every pool sharing its
token. Set Token on a skipped pool's card selects that row; its form and removal
question work like a repository's. The card names the organisation and gives the
runner group its own line under the name. Without an organisation pool, the tab
keeps its single repository list without section headings.

Today's token files are not imported. A host that moves from the command line to the
app enters each repository's token in the window, once.

## The Configuration File

K1 ([#77](https://github.com/axross/runners/issues/77)) owns this section. The agent
runs `config.toml`, migrates a `config.json` it finds alone at its start, and keeps the
last valid configuration in use when a Start All finds the file broken or gone, or a
Reload finds it broken (a Reload of a missing file is refused as `config_unusable`).
The window takes all of it from the snapshot's `configuration`: `path`, `problems`,
`status`, `in_use` and `migration`, as [The Snapshot](../marshal-cli/agent-protocol.md#the-snapshot) lists
them. It adds no state; the wording lives in the `marshal-view` crate.

- **The footer** names `config.toml` and, after a migration, says when this agent
  migrated `config.json` and that `config.json` is no longer read. It carries no warning
  about the configuration.
- **The configuration's items** stand in the Messages region, as warnings, while the agent
  holds a configuration that is not the file's, in the order of the kinds that
  [the region](./window.md#the-windows-page) lists; each is announced once when it appears, as
  its heading and its first line. The last valid configuration, with the heading "Marshal runs
  the configuration it read today 03:15", names the file's problems (or that it is missing) in
  its line, "config.toml is not valid (…). Fix the file, then choose Reload config.toml.", and
  ends with the next step below. When `config.toml` has appeared since a migration that could
  not write it, the same kind of item has the heading "Marshal runs the configuration of
  config.json it read today 03:15" and the same line. A migration that could not write
  `config.toml` has the heading "Marshal runs the configuration of config.json" and the line
  "config.toml was not written. Marshal runs the configuration of config.json until it next
  starts, and tries again then.", where the first sentence is the agent's reason, as it gave
  it, with a capital unless it starts with a file name. A migration still waiting to happen
  has the heading "Marshal migrates config.json when it next starts" and the line "Quit Marshal
  and launch it again.". Only the item whose next step is Reload config.toml, the last valid
  configuration while the runners run or resume and the agent offers the editor, carries that
  button, which is tonal, as an item's action is never solid. It runs the editor's reload, with
  the editor's own question about unapplied changes, from any tab, and returns focus to itself
  when that question or the review is cancelled. It is unavailable for the reasons the footer's
  Reload config.toml is, which the page takes from the editor, not the view, and so is each
  Reload button while the question about unapplied changes is open. Both buttons read
  "Reload config.toml", and the item's accessible name is "Reload config.toml in the
  configuration warning" and the footer's is "Reload config.toml on the configuration line". The
  last valid item's heading holds the day the configuration was read, so the live region keys it
  on the configuration and its line, and does not say it again when "today" becomes "yesterday".
- **The stopped banners** keep their roles. With no configuration the banner names
  `config.toml`, and says to launch Marshal again when `config.json` waits to be
  migrated. When `config.json` broke the rules at its migration, the invalid
  configuration banner names `config.json`, its problems in the JSON wording, and that
  a fix takes effect when Marshal starts again. The other banners for a stop for the
  file end with the next step below.
- **The next step.** Every place that names the step after `config.toml` is fixed, or
  the step that makes Marshal read an edit made in the file, names the same one: the
  configuration's items, the [Settings tab's](./settings.md#the-settings-tab) introduction,
  unavailable reason and notes, the announcement and log line of a refused setting, and
  the banners of a stop for the file. While a migration of `config.json` is pending, or
  `config.json` was rejected at its migration, it is to quit Marshal and launch it
  again. Otherwise, while the runners run or resume, it is "Reload config.toml" when the
  agent offers the editor and no migration failed, and "Stop All and Start All" when it
  does not or a migration failed. In every other state, building, stopping and quitting
  included, it is "Start All". The editor's own "take effect at the next Start All"
  results after a write on a stopped agent are not this step: they describe pool and
  host changes, which wait for Start All.

Build needs a configuration in use: it uses that configuration's image name and reads
no file. `app/crates/view/tests/view/configuration.rs` covers each wording, the button of each
next step, both hosts' words and the announcement, and the recorded snapshots name `config.toml`.

**Rolling back.** A release without K1 reads `config.json` as it was when it was
migrated; changes made in `config.toml` since then are not carried back. After rolling
forward again, `config.toml` is read as it was, and edits made to `config.json` in the
meantime are ignored while `config.toml` exists. Delete `config.toml` to migrate
`config.json` again at the next start.

## The Configuration Editor

K3 adds Edit to each pool card. A card's form replaces its runner rows, not the
running pool: the draft changes nothing until Apply. Edit Host Settings opens the
host-wide fields in the footer, and reads Done while they are open. A file the editor
has not read, or whose read a change on the Settings tab has made stale, is read
first: Edit, Add Pool and Edit Host Settings read `config.toml` again, with the
read's busy state and announcement, and open the form only once the read has found
the file editable; an uneditable file keeps this control unavailable with its reason.
While the editor holds no read of the file, or the file it read cannot be edited
here, the Pools tab shows that reason with a Read Configuration button, which reads
`config.toml`. The profile selects the fields; the page offers
neither `schema_version` nor `[lifecycle]`. An unset value stays unset unless edited,
so displaying a default never adds it to the file. The page sends only changed
keys and array-entry operations, leaving comments and layout to the agent's write
path.

The pool fields are those of a repository pool. An organisation pool's
`organization` and `runner_group` keys have no field, so the form neither shows nor
changes them, and its Repository field reads as not set; its other fields edit as
any pool's. The agent's check refuses a repository on it, since a pool has one
target, and refuses volumes on it. A new pool is added with a repository. Set an
organisation pool's target in a text editor. Removing a pool offers to remove the
token of a repository no remaining pool names, never an organisation's. Remove an
organisation's token from the [Tokens tab](#configuration-and-tokens) before removing
the last pool that names it; after that, the tab has no row for it.

An on-demand pool's `scale_set` key has no field either, so the form neither shows
nor changes it; its other fields edit as any repository pool's. The agent's check
refuses a non-empty `labels` on it, since its scale-set name is its only label. Add,
change or remove `scale_set` in a text editor.

`config-editor.js` keeps the unapplied draft across view updates and window hides.
`editor.js` draws its fields, problems, change bar and in-list review. Apply first
asks the agent to check, then lists the agent's effects for every pool. A change
that stops runners names the pools and warns that their running jobs fail. Cancel
gets focus; Esc cancels and returns focus to the opener. Confirmation sends the
same operations at the original file revision, never at the check's preview
revision. A transition, lost contact or a different running/stopped state drops
the review and keeps the draft. Confirmation repeats the non-writing check; if
the effects changed, it shows the new review instead of writing. The agent
repeats validation before writing. A successful or refused confirmation keeps the
same logical focus on Done, with a saved or not-applied result. This also holds
while token removal or the final read finishes after a successful write.
Done or Esc closes the result and moves focus to the heading; starting another
edit or read also clears the result. A confirmed write the agent does not answer
in time, or whose connection ends before it answers, may still have been applied,
so it is reported as "Configuration may have been saved" rather than not applied.
The notice asks to read config.toml again before editing, and the draft stays.

An edit refused by the agent keeps the draft and shows structured problems beside
their fields, with the key and line as accessible descriptions. A problem with no
matching field requires a text editor. A value omitted because its type is wrong
has an explicit Remove invalid value action, so an optional key can be unset
without supplying its default. Locked fields keep their label and problem
description and explain the lock on hover and keyboard focus. Read Again asks before dropping a draft.
Reload reads the file now and uses the same check and confirmation flow. It does
not watch or poll the file. Availability comes from the negotiated methods and
the agent's snapshot; a transition, lost contact, migration, update drain,
pending apply, runtime restart or a setting being saved explains why Apply and
Reload are unavailable.

An applied Reload or Edit also puts the file's `[lifecycle]` settings in effect,
whether the runners run or are stopped, as Start All does, so the Settings tab shows
the file's values. On Windows the sign-in entry follows `start_at_login`, keep-awake,
the network stop and the resume follow the settings from then on, and a waiting
resume is cancelled when `resume_after_stop` is now off. A check, a refusal and a
failure change no setting in effect. On a Mac, keep-awake and the resume follow the
settings and the app's login item follows `start_at_login`. When the written change
was made on an agent stopped because `config.toml` was missing or invalid, the agent
becomes stopped by you, as after a successful Build: the window drops its
configuration banner for the stopped-by-you one, Build is available and the Settings
tab follows the file. The runners stay stopped until Start All. A `config.json`
rejected at its migration keeps its stop, because the agent refuses Reload and Edit
then. After a written or applied Edit or Reload the window also removes the refusal,
lost-contact and unanswered notes under the settings, which that read has made
obsolete.

**The Settings tab and the editor.** Both change `config.toml`, so the page keeps
their changes apart. While the editor shows a form, holds unapplied changes, shows a
review or a question about dropping changes, or has a read, check or apply in flight,
every Settings checkbox is unavailable, with the reason
[The Settings Tab](./settings.md#the-settings-tab) lists. From the moment a checkbox
sends a change until its call returns, the editor's controls that open a form, read,
check, apply or reload are unavailable, with "Unavailable while a setting is being
saved." After the call returns, whatever came of it, the editor's read is stale until
a read that began afterwards completes; a read already in flight when the call
returns leaves it stale. The next form therefore reads first, and a draft made in it
is checked against the file as the setting left it, so it needs no Read Again.

**Remaining limit.** The window does not watch the file. A hand edit made while a
draft is open, or a setting change the agent saves after the 10 s the window waits
for its answer, moves the file's revision, so the agent refuses that draft as changed
elsewhere (`config_changed`). Read Again reads the file anew and still asks before it
drops the draft.

The review may offer to remove the tokens of repositories no remaining pool uses.
Keeping them is the default. Removal uses the existing `token_remove` method only
after the configuration write succeeds. Its result travels separately through
`configuration` so a store refusal can show its cause and offer Try Again even
after the repository has left the Tokens tab. A failed removal never undoes the
saved configuration, and retrying it never reapplies the edit. A removal the agent
does not answer, or whose connection ends first, is neither removed nor failed: its
row says the agent has not answered, that the token may still be stored, and offers
no retry. No stored token is read or displayed. A successful retry keeps its
focusable Removed control and does not offer another removal. A later read
cancels an old removal choice when any pool names that repository again,
ignoring letter case. The focusable
Cancelled result keeps the same control key and cannot retry; removing the pool
again does not restore the old choice. A retry waits until the configuration
check and review finish, and locks configuration actions until its answer arrives.
A successful write followed by a failed read is reported as saved, with a request
to read again, not as an unapplied draft. Retained token-removal retries are
unavailable until the configuration can be read and edited again.

The page tests exercise minimal edits, source revisions, refusal retention,
discard confirmation, optional token removal and retry, labelled problems,
draft persistence across views and hides, and Cancel/Esc focus. They also exercise
the Settings checkboxes' reasons and their precedence, the editor's lock while a
setting is being saved, and the read before a form after a setting change
(`tests/frontend/settings-editor-page.test.mjs`, which also covers the "Marshal" group's Open Log Folder
failure and the return of focus), the Open Log Folder link of the full-window message and of the banners,
what it asks of the app, and the dialog its failure opens, with focus going back to the link
(`tests/frontend/message-link-page.test.mjs`), and the dialog's role, name, description, keys, inert
page, what it does while another dialog is open and how a Stop question from the menu takes its place,
and that the stop confirmation still runs and cancels as before (`tests/frontend/log-folder-dialog.test.mjs`),
and the configuration item's Reload config.toml button: it runs the editor's reload and no agent
command, asks the editor's question first, returns focus to itself, is unavailable for the
footer's reasons and is named apart from the footer's button
(`tests/frontend/configuration-item-page.test.mjs`).
These Node tests
use a document stand-in: they establish neither rendered layout nor native web
view or screen-reader behaviour.

`mise run test:app-render` renders the bundled page in the pinned Chromium on
Linux x64. [Development Setup](../operations/development-setup.md#rendering-gate) says how to
prepare it, [Testing](../conventions/testing.md) where it runs, and
[the dependency pinning convention](../security/dependency-pins.md#pinning-convention) how its controller and browser are
pinned. It drives `playwright-core`'s browser API, not the Playwright test runner
or Puppeteer, and writes its screenshots and measurements under
`app/target/render/output/`.

The renderer uses `dump_view --editor-profile axpc|axmc` over recorded running,
stopped, transition and lost-contact snapshots, and a fake Tauri command bridge
with shaped protocol replies, not captured native command executions.
For the Settings tab it uses `dump_view --editor-profile axpc|axmc --agent-offers-editor`
(with `--host macos` on the Mac profile) over `running_lifecycle.json`, the one recorded
snapshot with a `lifecycle` part.
The bridge retains pool membership edits in memory for read-back, not on disk;
it does not reproduce other field writes or live runner effects.
It covers the editor states in both themes, with and without forced colours, at
880 and 480 px. It also renders the Settings tab on both profiles, in the same
themes and widths, while the editor holds unapplied changes: each setting's
checkbox stays focusable, does not toggle, is reported disabled in Chromium's
accessibility tree, and carries the editing reason in its accessible description
and balloon, and the "Marshal" group below them keeps its Open Log Folder button
enabled (`--app-version 0.4.0` makes the recorded agent's version differ, so its line
shows), with the notices path wrapping only after a separator. It renders the Updates row's
two longest states in the same themes and widths (`--update`): a feed with no entry after an
update that did not install, on both profiles, and a Mac copy that cannot replace itself, on
the Mac profile only.
It also renders four more views of the main window on the axpc profile, in the same
themes and widths: the recorded GitHub topic (`--github`), so that a runner row carries
a job, the GitHub column and the Open run link; the Tokens tab, which the page hides
unless it is selected, with a token form and its error and a removal question beside a
plain row; and the diagnostics of two recorded snapshots, with the problem icon and the
dot. The first two also render with forced colours.
Three messages that name the log folder, each with an Open Log Folder link, render on both
profiles in the same themes and widths, with the Mac's words on the Mac profile
(`--host macos`): the full window that says Marshal cannot reach its agent
(`dump_view --connection no-agent`), the build failed banner from `build_failed.json`, whose
link sits beside Build Again, and the restart limit banner from `stopped_restart_limit.json`,
whose link stands alone. Chromium's accessibility tree has to show the one link, named by its
text, and Playwright's role query has to find the one region named Messages that holds the
banner. With the bridge rejecting `open_log_folder`, Enter on the link has to open the failure
dialog described below and leave the live region and the notice line empty; after OK, focus is
back on the link with its outline measured.
The two banners' windows also have to say their context line, which names the state and its reason
(`Stopped since today 03:41 · the runtime core failed 4 times`, each count joined to its word by
a no-break space, which the restart limit's window also has to keep on one line when its line is
narrowed to wrap there). A recorded state in which every
pool waits for the container engine (`waiting_for_docker.json`) renders on both profiles in the
same themes and widths, for its line, `Waiting for Docker · running since today 03:15 · 3 pools`
(`Waiting for Tart` on the Mac). The first launch (`first_launch.json`) renders on both profiles in
the same themes and widths for the messages region's structure as well as its context line: the
region named Messages has to lead the list and hold, in order, its heading row, the state banner for
the runner image that cannot run jobs, and a list with exactly one item, the no-token banner. The
check also measures the region's look on the first launch, the state in which every pool waits for the
container engine (whose warning state message takes the neutral band), the build failed and restart limit
banners and the worst case below; the restarting state and the recorded stops built with
`--stop-reason` do not run it. In every theme it asserts that the heading Messages is visible and
13/18 medium; that the view's count (`1 error · 1 warning` on the first launch) sits beside it on one
line, is 12/16 and is outside the heading; that each message's heading is 13/18 medium and starts
with its tone's hidden word, which Chromium's accessibility tree has to expose, so a word hidden by
`display` or `visibility` fails, and its lines outside an error state message's details box are
12/16; that each action or link is under its message's lines, at their left edge; that each mark is 16 px and no two tones share a mark; and that each item has a 1 px divider.
Outside forced colours it also asserts that the state message's band is the destructive tint for an
error and the neutral tint otherwise, that an item has no tint, that the dividers are the subtle
border colour, and that the count and each line are in the low tone and each heading is not. In
forced colours it asserts instead that the card has a border and that each mark is visible and drawn
in a colour other than the card's background. Mutation controls, which run only in the light theme
outside forced colours, fail the band's tint for an error and for a warning, the divider, the count,
the hidden word in the document and in the accessibility tree, the mark's size, the size and the tone
of the lines and the heading's weight, two more cover the 32 px row rule, one on the region's
heading row and one on a message that holds only its heading, and one more covers an action or link
above its lines. The forced-colours
assertions have no mutation control.
The configuration's items render on both profiles in the same themes and widths over
`running.json` with `--agent-offers-editor` and `--configuration` (`last-valid`,
`last-valid-pending` or `json`), which sets the configuration part the agent reports: the last
valid configuration with the Reload config.toml button, the same with a migration waiting, whose two
items carry no button, and `config.json` run after a migration that could not write the file. The
region has no state message there, so it holds its heading row and the list of items, in the order
the view gives them. The check reads the names of the Reload config.toml buttons from
Chromium's accessibility tree: the footer's by "Reload config.toml on the configuration line", the item's, in the
region, by "Reload config.toml in the configuration warning", and none by the plain label, while
both read "Reload config.toml" on the page and the item's button is tonal. Mutation controls, in the light theme outside forced
colours at 480 px, name the footer's button by the plain label and the item's by the footer's name,
and draw the item's button solid, and each has to fail.
The messages region at its worst renders on both profiles in the same themes and widths: a state
message and 12 items on Windows, 14 on the Mac, with the settled headings, lines, actions and links
of these messages. It is a stand-in (`worst-case.mjs`) laid over the running state, because some of
those item kinds are not in the view yet, and a change that adds a kind writes its entry as the
view gives it; its listener items, update items, image items and configuration item mirror the
view's words, links and action. The overflow, row height, contrast and size scale checks have to pass on it;
no height is asserted, and the run prints the region's height per profile and width.
The image items render on both profiles, each in the same themes and widths, for the context line
and the region's kinds that the view gives: an image that may be out of date (`running.json`, a
runner that may be newer), one out of date for its packages (`packages_old.json`, which runs jobs,
so its step says it still does), one out of date after Stop All (`image_out_of_date_stopped.json`,
beside the state message), an image that does not match while the runners are stopped
(`stopped_image_mismatch.json`, beside the state message that the image cannot run jobs) and while
every runner backs off (`every_runner_backing_off_image.json`, where the state message keeps only
the line about the rows), and a stopped build (`build_cancelled.json`). On the Mac the mismatch is
the Linux golden VM's, which `dump_view`'s `--image-verdict` words as the agent does, and the
stopped build names the golden macOS VM that it was on, from `--golden-vms`. Each state's region
is asserted to hold the kinds the view gives, in its order, and each state's context line and
count are asserted too. The render check runs only on Linux x64, so on another machine
`dump_view` output for each state is compared with these assertions by hand.
The link of each of those image items, and of the stopped build's, is a jump that the check
presses from the keyboard in the light theme at 880 px: Show the image selects Pools and moves focus
to the image card's heading, whose whole element is in the list's view and holds the focus ring.
The image card is checked in every rendered state that has a list, in every theme and width, before the state's measurements are filed, whichever tab shows. That covers the states `record()` files and each of the editor's own flows that files a result: the review, applied, refused, changed and unwritable scenarios, the token retry and reuse flows, settings while editing, and the saved states, with the review card shown where one is. A full window has no card and is skipped: the heading's key and
`tabindex`, each block's label, state word and rows, the leftovers and the note are the view's, the
card holds no button or link and is the last card of the Pools tab, and only the editor's review card follows it while it shows (a review card before it fails), and a row's term column is 112 px. A page whose fixture gives no view to compare the card with fails, and mutation controls fail a heading without its key or `tabindex`, a button in the card, a changed row value, a missing leftover line, a card that is not the last, and a missing view, while the review card after it passes.
Its rows and leftover lines are measured as rows of at least 32 px with the other rows, and a date
that is narrowed to nothing still takes one line. Seven states draw what the others do not: a running build (`building.json`), an image
that is not built (`stopped_image_missing.json`), no usable configuration with the card's note
(`stopped_no_configuration.json`), the containers or VMs a stop left (`leftover.json`), and, on the
Mac profile only, a VM of a pool no longer configured, whose line is the longest (`--leftover`), the
golden macOS VM that no pool uses, a configuration with Linux pools only (`--golden-macos-vm-not-used`,
which words the image as the agent does when no pool runs on macOS), and the Linux golden VM that no
pool uses, a configuration with macOS pools only (`--image-verdict "not used, no Linux pool"`, with
the golden macOS VM used), each drawn as Not used with its Use row ("No pool runs on macOS." or "No
pool runs on Linux."). The Mac draws its golden macOS VM beside its Linux golden VM in every one of
them but the Linux-pools-only state, and with no usable configuration both read Not checked, each
with its Check row.
The restarting state (`restarting.json`) and recorded stops built
with `dump_view`'s `--stop-reason` and `--resume` render the same way, each for its context line: a
network stop with a resume armed, whose line takes two lines at 880 px and makes the header at least
122 px tall, a sleep stop with none, a stop for resuming too often, and, on the Mac profile only,
a network stop with no gateway hardware address. The longest running line
(`listener_not_listening.json` with the recorded GitHub topic) renders on both profiles too: a
skipped on-demand pool not listening, two on-demand runners running and two running jobs, so
its line takes two lines at 880 px and makes the header at least 122 px tall, the view's icon
is asserted to be some not up, and each of its four counts is joined to its word by a no-break
space and held there when the line is narrowed to wrap. A host with only on-demand pools
(`on_demand_only.json`, whose two listeners both listen and one on-demand runner runs) renders on
both profiles as well: its heading is asserted to read `All on-demand pools listening`, in the view
and in the page, its icon all up, and each count of its line is held to its word. The same fixture
after Stop All (`--pending stop-all`) is the longest heading that counts listeners,
`2 of 2 on-demand pools listening`, with the line `Stopping since today 03:52` and the icon some
not up.
A running state with the request budget line shown and the editor offered
renders on both profiles in the same themes and widths: on Windows from `on_demand.json`
with the recorded GitHub topic, and on the Mac from `on_demand_mac.json` with the Mac's
words and the golden macOS VM beside its Linux golden VM on the image card, which `dump_view` builds with
`--host macos` and `--golden-macos-vm` so that the strings come from the view and not
from a copy. On the Mac that state has nothing to put in the messages region, so the page has to
draw none at 880 and 480 px and the list has to start at its tabs' panels. On Windows the
fixture's listeners that do not listen for a cause give the region three items (another
listener, a rejected scale set and a failed token store), so the page draws one region with
those three and the list does not start at its panels. The state's
context line has to be the view's and the page's: on Windows
`Running since today 03:15 · 7 pools · 5 on-demand pools not listening · 1 running job`, with no
on-demand runner clause because none of the fixture's six on-demand pools runs a runner, and with
the count of listeners because five of the six do not listen, and on the Mac
`Running since today 03:15 · 3 pools · 1 on-demand runner running`. The check that follows
narrows that line to the text through each count's number and requires the count, its
no-break space and the first letter of its word to stay on one line; a copy of the line with
plain spaces has to fail it. The check does not cover the break the hyphen in `on-demand`
allows. Every state of the Mac profile opens with a Macintosh user agent, so the page
marks itself as it does in the Mac's web view. The same run renders the menu's
confirmation window, in its own 440 × 240 window with the longest Quit question (the
bridge answers `read_confirmation` from the views it holds), and the main window's
in-window dialog, which Stop All opens in the page's layer, in light, dark and forced
colours on both profiles. Each message that names the log folder, on both profiles and in
the same themes and widths, is also rendered with the dialog that a failed Open Log Folder
opens over it (the Windows host's failure is that the folder did not open, the Mac's that it
is missing), and again after OK, with focus back on the link. The Settings tab's "Marshal" group is
pressed in the `settings-held` states, with the editor's draft open, on both profiles at both widths,
and its dialog is rendered and measured over the page there too (`-marshal-dialog`). The check reads Chromium's tree for the one alert dialog, its name and
description, its one OK button holding focus, and an inert page behind it, presses Tab and
Shift+Tab, and requires nothing in the live region or the notice line; a dialog without its
role, its description or its inert page, or with a second button, has to fail it.
It measures horizontal overflow, the scroll/footer boundary, a balloon cut off by
the scrolling area, text contrast (4.5:1), field boundaries and keyboard focus
(3:1), and Chromium's accessibility tree for field names, problem/reason
descriptions and pool headings. It also measures [the size scale](./window.md#size-scale):
button, tab, field and pill heights (28 px, 28 px, 28 px and 24 px, each as a
`min-height` and as laid out, and each growing when its text is raised to 40 px, which a
fixed height would not), the 16 px checkboxes, rows of at least 32 px, every
target at least 24 × 24 px (the checkbox clear of other targets by 4 px instead, and a
checkbox label or link answering a click along its whole height, and a state with one in view
testing none failing), the Open run link
and the checkbox labels leaving their rows' heights unchanged (the row of an Open Log Folder
link beside a button takes its height from the button, so only the link alone in a banner's
row binds the row check), the diagnostics marks
filling their 16 px column, and
text of at least 12/16 in one of the scale's four size and line-height pairs. It measures the
dialog buttons at 32 px, as a minimum, in both dialogs, and the padding, margin, row gap, column gap
and corner radii of every rendered element against the scale's steps and radii, outside the exemptions
[the size scale](./window.md#size-scale) names, each of which some rendered state has to use. A
dialog has to lie wholly inside its window with nothing scrolling, which the confirmation
window's does with the longest Quit question; the rects are compared, since the
document's scroll height does not show a dialog that the window's centring cuts off at both ends.
At 880 px the header and the footer of that state stay within
[the bound for each host](./window.md#size-scale). The footer's buttons sit beside its text
at 880 px and under it at 480 px, and its budget line keeps "15 s" on one line when the line
is narrowed to wrap there, as the context line keeps each count with its word. It reports the
smallest target and the smallest text with the other measurements. The `labels-*` states
render the labels line of the always-on cards on both profiles in the same themes and widths,
from recorded lists to which `dump_view --labels` adds the labels they predate: running, skipped,
stopped and backing-off cards, the longest list, a pair of labels that do not fit the line together,
the Mac's macOS and Linux pools, a pool that
reports an empty list, an agent that does not report them beside on-demand cards that have no
line, and one label wider than the line. Each card's line has to read as the labels the state
gives it; every other label has to stay on one line, the labels' lead has to be in another tone
than the labels, and the long list has to wrap at 480 px.
Keyboard checks retain focus through held writes, confirmation refusals, token
removal retries and failed read-back. They keep uneditable Host Settings inert
with an explained reason. Pool heading expectations come from fixture names,
including pools marked for removal, not from the headings already in the DOM.
Deliberate overflow, low-contrast, broken-name, missing-heading,
missing-reason, control-height, minimum-height, row-height, token-row-height, image-row-height,
image-line-height, image-term-column, image-date-break (the Mac's macOS base date allowed to break at its hyphens), image-card (the heading's key or `tabindex` removed, a button added, a row value changed, a leftover line removed, the card no longer last, the fixture's view missing),
target-height (the Open Log Folder link's padding among them), target-width, text-pair, hit-area (on the labels, the Open run link
and the Open Log Folder link, on the full window and on a banner), checkbox-size, checkbox-clearance, kept-row (the labels, the Open run
link and the Open Log Folder link alone in a banner), diagnostics-mark-size, text-size, scale-radius (a radius off the scale, and a pill, tab, tab list or
chip that is not full), scale-spacing, dialog-button-height (a lowered minimum in the
confirmation window and in the Open Log Folder dialog, a fixed height in the Stop dialog in the layer),
dialog-fit (in the confirmation window and in the Open Log Folder dialog), Open Log Folder dialog (its role, its description,
an inert page and a second button, and a page left inert with no dialog over it), header-and-footer-height (on
each host), missing-footer-part (the editor's part, one of its two lines or the budget line
removed, and an image line added, before the bound is measured, on each host), footer-button-place (the
buttons forced beside the text at 480 px, and under it at 880 px), budget-line-break (a plain
space where the no-break space is), context-line-break (plain spaces where the no-break
spaces are), label-break (labels that may break at a hyphen: of a pair that each fit the 480 px line and
do not fit it together, the second breaks at a hyphen instead of moving to the next line whole),
label-tone (the lead in the tone of the labels), the messages region's band (the tint of an error and of a
warning state message), divider, count, hidden-tone-word (in the document and in the accessibility
tree), mark-size, action-placement (an action or link above its lines), line-size and line-tone, heading-weight and
message-row (a message that holds only its heading under 32 px), heading-row (the region's heading row under 32 px), over-wide-label (a label wider than the line
that may not break inside it, so it runs past the card) and path-break (the "Marshal" group's licence notices path
flattened to plain text, which breaks at a hyphen at 480 px) mutations must fail those checks. The job retains screenshots and
measurements for 14 days. This is browser evidence, not a native Windows or Mac
app, IPC, contrast-theme or screen-reader run; those stay manual checks on a real
host.
