---
type: Specification
title: "Window and notification-area presentation"
description: "What do the window, menu icons, fonts, colours and sizes show, what does a click on the icon do, and how does the window meet a larger text size?"
---

# Window and notification-area presentation

## The Window's Page

The windows load only bundled files from
[`app/crates/app/frontend/`](../../app/crates/app/frontend), with no npm package, as
ES modules, with no inline script, no `style` attribute and no `eval`. The content
security policy is in [`tauri.conf.json`](../../app/crates/app/tauri.conf.json) and
[Security](../security/app-trust.md#the-app-surface) states it. What the window and
menu show for a snapshot is computed in the `marshal-view` crate, which has no
operating system dependency; the page only draws the view it is given and sets every
string through `textContent`.

A runner row is named by its slot, as in `Runner 2`; the name is built from the slot
alone, so it reads the same whether or not a runner is registered in that slot. It writes
its state out beside a mark: "Container running" with a check,
"Saving diagnostics" with a check while the runner's diagnostic container is
finalising, "Registering" with a ring, "Backing off" and "Held" with the history mark,
and "Stopped" with a square. A backing-off or held runner shows the agent's reason under
its state, and a held one is a runner whose job host a host prerequisite refuses, so
its reason says which. A state the app does not know shows the runner's own reason as
its words, with a dash, or the state's word when there is no reason, as the version
rules in [CLI](../marshal-cli/agent-protocol.md#version-rules) require.

The agent gives a skipped pool's reason after its place in the configuration, as
`pool[0]: no token.` (`repositories[0]` from an agent that read `config.json`), and the view
reads the cause after that place. A pool
skipped for want of a token says "No token for owner/app. Start All skipped this
pool." with Set Token. A pool skipped because the token store failed, or because there
is none, keeps the agent's reason on its card, and its repository's row shows the
store's words, such as "The token store failed: access was refused (kind
access_refused, code 5).", instead of "No token", with no "No repository has a token
yet" banner; Set Token stays, since a save goes through the same store and says if it
fails too. A pool skipped because the agent knows the token is stored but could not read
it, which the agent says as "the token is stored but could not be read", keeps that
reason on its card; its repository's row still reads "Token set", so it offers Replace
Token and not Set Token, and saving through Replace Token is how the pool is admitted
again. The announcement of a save names such a pool beside those skipped for want of a
token. A token save or removal the agent has not answered says so, and the row then
follows the snapshot, since the agent may still do it.

| File                                                | Holds                                                                                                                                              |
| --------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| `index.html`, `main.js`, `revision.js`              | The page, the first `read_view`, the `marshal:view`, `marshal:confirm` and `marshal:hidden` listeners; the order views are drawn in                |
| `render.js`, `pools.js`, `tokens.js`, `settings.js` | The header, tabs and footer; the pool cards, runner rows and diagnostics, and the image card; the token rows; the settings and the "Marshal" group |
| `controls.js`, `tooltip.js`, `dialog.js`, `live.js` | Buttons that stay focusable when unavailable, and text links; the balloon; the two dialogs; the live region                                        |
| `dom.js`, `icons.js`                                | The element builder, which refuses `style`, `href`, `src`, `srcdoc`, `action`, `formaction` and `on*` attributes, and the inline icons             |
| `main.css`, `tokens.css`, `fonts.css`               | The window stylesheet; the colour and size tokens; the one place that names the font files                                                         |
| `confirmation.html`, `confirmation.js`              | The confirmation window's page, with Cancel focused                                                                                                |
| `config-editor.js`, `editor.js`                     | The editor's unapplied draft and its calls to the agent; its fields, review, notice, bar and footer                                                |

A balloon opens below its control, or above it near the bottom of the window. When
the scrolling area has room on neither side, a balloon opened by keyboard focus
scrolls the area just far enough to show it whole, keeping its control in view; one
opened by the pointer stays where it is, so nothing moves under the pointer.

Esc closes the first of these that is open and does nothing more: a tooltip balloon,
then a dialog, then the open token form or removal question the focus is
in, then the editor's Read Again or Reload question, which shows on every tab, then
the editor's review or saved result, which shows on the Pools tab only and so is
cancelled only while that tab is on show, and only then hides the window. The page
clears a token field as soon as it calls `set_token` or `set_organization_token`,
whatever the outcome, and keeps the token in no variable; `save-token.test.mjs` loads
the page over a stand-in for the document and drives that path with a call that
resolves and one that rejects. It also clears every open token field when the app
sends `marshal:hidden`, which it does at every place it hides the window, and when
the web view reports the page hidden, a second route; the form stays open and empty.

When Marshal does not control the runners, one message stands in place of the list, with
at most one action, such as Try Again.

Otherwise one region, "Messages", leads every tab's list, drawn as one card. Its visible heading
names it, and the view's count of its messages by tone sits beside the heading, in the low tone,
outside the heading that names the region: "2 errors · 9 warnings · 2 notes", "1 error",
"1 warning" or "1 note", errors first, a tone with none left out, and no count when the region
holds no message. It holds at most one state message, which says what the agent is doing or why it
is stopped, then one item for each problem of the host as a whole. The items go error, then
warning, then neutral, and within a tone in the order of their kinds: Marshal moved (the last
agent ended because Marshal was moved), workloads left behind (containers or VMs), no tokens,
a list cut short, GitHub checks paused, a listener that is not listening for a stated cause
(one item for each pool, in the pools' order, with the link Show the token when a token is
the fix, see [On-Demand Pools in the Window](./github-status.md#on-demand-pools-in-the-window)),
the images (below), the configuration (the last valid configuration or
`config.json` run, then a migration that waits), GitHub status (the running agent does not report
it, the agent has no room for another subscription and asks again every 60 s, or an oversize
report left runners out), a failed update, a missing update feed entry (both with the link Show
Updates, see [Updates](./updates.md#updates)). Marshal moved and the GitHub status items are the neutral items, a
note each with no action, so they show after the others.

The images have one item each, in the snapshot's order, none while the latest build is building
that image, and none for an image that is not built or not used. The view judges the rest by the
check's verdict and the warnings the agent reports for the image, and gives at most one item for
an image. An image that does not match Marshal is an error item, "The runner image does not match
Marshal" ("The golden VM", "The golden macOS VM"), whose first line says what it has and what
Marshal needs (the image contract on Windows, the golden VM version and the image contract
for the Linux golden VM, the version for the golden macOS VM), or, for a verdict the view
cannot take apart, "Its check found: " and the verdict. An image whose warnings say it is
out of date (`image_old` or `packages_old`) is a warning item, "... is out of date". Any other
image with a known warning is a warning item, "... may be out of date", for example a runner that
may be newer than the one in it; a warning code the view does not know says nothing. After its
heading, each item lists the sentence of each of its warnings in the agent's order, and then
the step: "Choose Build Image to build it again." while the runners are stopped or a build runs,
"It still runs jobs. To build it again, stop the runners, then choose Build Image." for an
out-of-date image that runs jobs, and "Stop the runners, then choose Build Image." for one that
does not match, with the agent's last state used while contact is lost or Marshal quits. An item that may be out of
date has no step. None has a button: Build Image stays in the header and the tray menu
as before. Each has the link Show the image, which jumps to the image card, and the link
adds nothing to the announcement, which is the heading and the first line, once for an image whatever
the days in its sentences say. A build that was stopped ("The build was stopped") follows the image
items while the build the agent last ran was cancelled just before the stop, and says what to check, "a stopped
build may already have replaced" it: the image on Windows, and on the Mac the golden VM the
build was on when it stopped, and it has the link Show the image too. It names the Linux golden VM where the agent does not say which
VMs the build covered, and every golden VM the build covered where none is reported as stopped. The state message leads on a band: the destructive tint for an error,
the neutral tint for a warning or a note, so that a warning differs from a note only by its
mark, and no colour token is added. Each item is a row of a list under a 1 px divider, with its
16 px mark, a 13/18 medium heading, its lines at 12/16 in the low tone, and its action or link
under its lines; an item's action is never solid, and the state message's may be. An error state message keeps all its lines but the last in a box on the card's
fill, and an error item draws its lines plainly. In forced colours the tints drop out, and the card's border, the dividers
and the marks, which differ by tone, carry the tones. Every heading starts with a
visually hidden tone word, "Error: ", "Warning: " or "Note: ", which the view gives each message
and the page sets before the heading as text. The region draws nothing while it holds nothing, so
an empty region takes no height; the full window has none. The live region says each message once
when it appears and not again while it shows, unless its announcement changes (a time in a heading that moves
from "today" to "yesterday" does not count, for the configuration's items, and neither does the
count of runners an oversize report left out), whether it is the
state message or an item and wherever it stands in the order, except a listener's item, which has
no announcement of its own because its pool's card says it; the first view is read with the page
and is not announced, and the tone word is not part of the announcement. `tests/view/region.rs`
pins the order, the words, the count, the tone words, the empty region and the announcements, and
`tests/frontend/region-page.test.mjs` pins how the page draws the region.

A message that names the host's log folder also offers Open Log Folder: a link that a click
or Enter activates, and that calls `open_log_folder` (see
[Webview Commands](./webview-commands.md)). The view decides it by one rule for every
message: the message has the link when one of its lines names the host's log folder, unless it
gives a link of its own, as the update items give Show Updates. The link
sits beside the message's one action, or alone where the message has none, and adds nothing
to the message's announcement. On both hosts' words the messages that have it are the
full-window message that says the agent did not start or did not come back, and these
banners: the image build failed, the runtime core's restart limit, lost contact after a failed
restart (not after a drop or a busy agent), restarting, containers or VMs left behind that
Marshal's next start removes, on their own or folded into Runners stopped by you, and
building the image (not stopping it). A banner that names only VMs of pools no longer
configured names the host's document and not the log folder, so it has no link.
`tests/view/states.rs` pins this set on both hosts' words.

A link can also be a jump: the view gives its label and a destination that names a tab and the
key of an element on it, and the page only follows it, so a later part adds a jump by adding the
view's link and a keyed element, not page code. Show Updates selects the Settings tab and moves
focus to the Updates row of the "Marshal" group, which has the key the view's row gives it and
`tabindex="-1"`. Show the token selects the Tokens tab and moves focus to the action of the pool's
token row, `row:<repository or organisation>:primary`, the button that sets or replaces the token. Show the
image selects the Pools tab and moves focus to the heading of the image card, which has the key the
card gives it, `image-card`, and `tabindex="-1"`. None calls a
command. Focus is then on a keyed element, so a redraw keeps it there; a target the view does
not draw leaves focus where it was. A link's key is its kind and its destination, and the message's own `key` where the view gives
one: a listener's item gives its pool's name, since two pools that share a token name one
destination, and an image item gives its image's subject, since the Mac's two golden VMs name the
card. The key does not depend on the other messages, so focus on a link holds across a
redraw while other items appear or go.
`tests/frontend/update-jump-page.test.mjs`, `tests/frontend/listener-jump-page.test.mjs` and
`tests/frontend/image-card-page.test.mjs` pin the tab, the focus, the redraw and the missing target.

A command that fails in a window with a header is said in the live region and drawn in the
header's notice line, and focus stays on the link or button that was pressed. The full window has no
header, so a failure of Try Again there is only said in the live region, and the page keeps no
notice for it, so a list that replaces this window shows none.

Open Log Folder's failure is the one exception. When the folder does not exist or cannot be
opened, from a banner's link, the full-window message's link or the Settings tab's "Marshal" group
button, the window's in-page dialog opens as an alert dialog, `aria-modal`, named by the heading
"Marshal could not open the log folder" and described by the app's sentence, which names the folder
(`The log folder %LOCALAPPDATA%\marshal\logs\ does not exist.`, for one). Its one
button, "OK", is neutral and 32 px, carries no icon and holds focus. Nothing is written to the live
region for it and the header's notice line stays empty, so the sentence is not read twice. Tab and
Shift+Tab stay on OK, and OK and Esc close the dialog. The page behind is inert only while it shows.
When it closes, focus returns to the link or button that was pressed, which the page takes from the
element that was activated; if a redraw removed that element, focus goes where the page already sends
it, to the window's heading. If another dialog is open when the failure arrives, that dialog stays and
the failure is said in the live region and drawn in the header's notice line, as any other command's.
A second failure that arrives while this dialog shows is dropped, since it would only repeat it.
The other direction differs: a Stop question that the tray's Stop All sends while this
dialog shows closes the dialog and takes its place, so that the menu's choice is never lost. The dialog
returns focus to the link or button that was pressed as it closes, the question then reads that as the
element to return to, and Cancel holds focus; the page behind stays inert. Another question that arrives
while a question shows is not drawn, as before.
The heading and the button's label are the same on both hosts and are literal in `main.js`, as the
editor's page-only sentences are literal in `editor.js`; the body is the string the command returns.
`tests/frontend/log-folder-dialog.test.mjs` pins the dialog's role, name, description, keys and focus,
and `message-link-page.test.mjs` and `settings-editor-page.test.mjs` pin the return of focus from a
banner's link, the full-window message's link and the "Marshal" group's button.

From `app/`, `cargo run -p marshal-view --example dump_view -- <fixture.json>` prints a
recorded snapshot's view as JSON, with options to set the connection, a pending
action, an open token form, a token result, the settled count, a recorded `github`
value or an agent without one, the app's version (`--app-version`), an update state for the Updates row and the update items (`--update`), whether the agent offers the configuration editor
(`--agent-offers-editor`, which decides the step the window names after a fix to
`config.toml`), and the host whose words it draws (`--host`) with the Mac's second
image (`--golden-macos-vm`, or `--golden-macos-vm-not-used`), the golden VMs the latest build names (`--golden-vms`) and the
first image's check verdict (`--image-verdict`) and a leftover of a stop (`--leftover`), which the
example's header comment lists, so the pages can be rendered outside the app.

### Labels on the Card

An always-on pool's card lists the labels its runners register with as one text line
under the runner-group line, if it has one, and above the card's note:
`Labels: self-hosted, linux, x64, axpc`. The list is in the order the agent reports them,
the platform's labels and then the routing label or the pool's own, and "Labels: " is in
the low tone. Each label is kept whole with its comma, so the line breaks between labels
and never at a hyphen; only a label wider than the line breaks inside it. A Mac draws its
native macOS pool's `Labels: self-hosted, macOS, ARM64, axmc` and its Linux pool's
`Labels: self-hosted, linux, ARM64, axmc` the same way. A pool that reports an empty list
reads `Labels: none`.

The line is on every always-on card the list shows, whatever its state: a Stopped or
Skipped card shows the labels its runners register with when they run, and a card under
lost contact shows the labels of the last list heard. A pool whose agent does not report its
labels, as [the agent protocol](../marshal-cli/agent-protocol.md) says a reader tells, reads
"Labels unavailable: the running agent does not report them." in the low tone. An on-demand
card has no labels line and keeps its scale-set name; an always-on pool that still carries
its old listener's line keeps its labels line beside it, and none is drawn while the runtime
core restarts, in a full-window state, or with no configuration or an invalid one, since no
card is listed then.

The view composes the words, the lead and each label with its comma, and the page draws
them as text with one space between labels; [CLI](../marshal-cli/agent-protocol.md) owns the
field. `app/crates/view/tests/view/labels.rs` covers the words,
`app/crates/app/tests/frontend/labels.test.mjs` the drawing, and the render check draws each
state in both themes, forced colours and at 880 and 480 px, and fails a label that breaks.

### The Image Card

The image card is the last card of the Pools tab, "Runner image" on Windows and "Golden VMs" on the Mac,
except that the editor's review card ("Apply these changes?" and then its result) follows it while it
shows. Its heading takes the key `image-card` and `tabindex="-1"` for the jump of the image items,
and the card has a block for each image the view gives. It draws no warning and no button: what is
wrong with an image is an item of the Messages region, and Build Image is in the header, which
offers it whenever any image is missing, does not match, is out of date or failed to build, the
golden macOS VM included. The card is part of the list, so the full window has none, and the footer
no longer carries the image's lines: it holds the request budget, the configuration line and the
close note. A state message or an item that names an image keeps its words, so what an image
says is in its item and on the card, which is a deliberate double.

An image's block has its label at the left, which is the image's name on Windows ("Image name
not known" while no configuration can be used), and "Golden VM" and "Golden macOS VM" on the Mac,
and at the right its state word with the mark of its tone, as a pool card has its state: a ring for
Building, a flag for the errors, a warning triangle for Out of date, and no mark for the neutral
words. The view gives the first of these states that applies, in this order, with the tone in
brackets where it is not neutral: Building (busy), Build failed (error), Does not match (error),
Not built, Not used, Not checked, Out of date (warning), Ready. The rows follow as terms with their
values, each row at least 32 px high, with the 112 px term column of the Settings groups:

| State              | Windows                                                                                        | The Mac's golden VM                                              | The golden macOS VM                                                |
| ------------------ | ---------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- | ------------------------------------------------------------------ |
| Ready, Out of date | Built, Contract, Runner                                                                        | VM, Built, Contract, Runner                                      | VM, Built, Version, Runner, macOS base                             |
| Does not match     | Built, Contract "2, and Marshal needs 3", Runner                                               | VM, Built, then the Version and the Contract that differ, Runner | VM, Built, Version "0, and Marshal needs 1", Runner, macOS base    |
| Not built          | Build "Build Image in the header builds it."                                                   | the same                                                         | the same                                                           |
| Not checked        | Check "Marshal checks the image when the runners start."                                       | Check "Marshal checks the golden VM when the runners start."     | Check "Marshal checks the golden macOS VM when the runners start." |
| Not used           | none                                                                                           | Use "No pool runs on Linux."                                     | Use "No pool runs on macOS."                                       |
| Building           | Started "today 03:43", So far "9 min 0 s"                                                      | the same                                                         | the same                                                           |
| Build failed       | Failed "today 03:45, after 2 min 41 s", Details "In the log in `%LOCALAPPDATA%\marshal\logs\`" | Details "In the log in ~/Library/Logs/marshal/"                  | the same                                                           |

The Built row reads "today" on the build's own day, then "1 day ago" and "`<n>` days ago", from
the agent's `image-built` line, which counts days, with no clock time; it reads "unknown" where the
agent reports no age, as an agent from before the golden macOS VM's build age does. The Details row
of a failed build names the log folder and offers no Open Log Folder: the message of the failed
build, which says the same, offers it, and the rule that a message that names the folder offers
the link is about messages, not this card. A date, such as "2026-09-20", is kept in one piece and
never breaks at its hyphens. With no usable configuration the snapshot lists no image, so Windows
draws one block, "Image name not known", Not checked and with no row, and the Mac both golden VMs,
each Not checked, and the card says why under its title: "The image's name comes from config.toml,
which Marshal cannot use now." on Windows, and "A golden VM's name comes from Marshal's version, the
runner and the build time, not from config.toml." on the Mac.

What a stop could not remove is listed after the last block, under "Leftover containers" on
Windows and "Leftover VMs" on the Mac, one line each, in the snapshot's order: "`<name>`: the next
start removes it." or "`<name>`: from a pool no longer configured; macOS Runner Host says how to
delete it.". A name is text with a token-shaped word replaced, as everywhere. Nothing is listed
when nothing was left, and the message or item that names the leftovers keeps them too.

`app/crates/view/tests/view/images.rs` pins the states and rows, the leftovers and the card's
key, `app/crates/app/tests/frontend/image-card-page.test.mjs` the drawing and the jump, and the
render check compares what the page draws with the view's card in every rendered state that has a list, before each state's measurements are filed: the scenarios, the editor's review, token and settings flows, and the saved states, whichever tab shows. A full window has no card, and the check skips it.

### Fonts and Colours

IBM Plex Sans is bundled as three WOFF2 files under `frontend/fonts/`, so nothing
is downloaded at run time. [`fonts/README.md`](../../app/crates/app/frontend/fonts/README.md)
records the release, its source, the archive's SHA-256 and each file's, and says how
to check and update them; `.gitattributes` keeps the files byte for byte. The colour
values in `tokens.css` are copied from Radix Colors 3.0.0, and the file's header
records the package, its licence and the roles each theme fills; the package's MIT
notice is kept as `colors-LICENSE.txt` beside it. Both licences ship in the licence
[licence notices](./notices.md#licence-notices). A font or colour update changes the record in the same commit.

A token field has a 1 px border in `--border-neutral-unselected-control`, which
turns `--text-destructive-low` when the field is invalid; a Windows contrast theme
keeps its own system colours. The ratios, by the WCAG
formula, against the card (`--list-card-fill`) and the field's fill
(`--component-neutral-rest`) are recorded here, all above the 3:1 a control's
boundary needs; a change to these tokens measures them again:

| Theme | State   | Border    | Against the card | Against the fill |
| ----- | ------- | --------- | ---------------- | ---------------- |
| Light | Rest    | `#80838d` | 3.78:1           | 3.33:1           |
| Light | Invalid | `#ca244d` | 5.43:1           | 4.77:1           |
| Dark  | Rest    | `#696e77` | 3.43:1           | 3.10:1           |
| Dark  | Invalid | `#ff949d` | 8.36:1           | 7.56:1           |

## Size Scale

Both windows share one scale for sizes, set as tokens in `tokens.css` and used by
`main.css`. It keeps the colours, their roles, the font, the 3 px focus outline at a
2 px offset, the 880 × 680 default size and the 480 px minimum width; the scale
changes sizes, not structure.

| Text role  | Size and line height | Taken by                                                                                                               |
| ---------- | -------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| Body       | 13/18                | The page, descriptions, buttons, tabs, fields, the diagnostics heading (semibold) and dialog text                      |
| Small      | 12/16                | Captions, pills, the balloon and the editor's chips                                                                    |
| Card title | 14/20, semibold      | A pool card's title, a token row's repository, a Settings group's title, the image card's title and each image's label |
| Heading    | 17/22, semibold      | The status heading, the full-window headings and a dialog's title                                                      |

No text is smaller than 12/16. These are the only size and line-height pairs; a
select box is the one element whose line height the page cannot set, because
Chromium computes `normal` for it, and its size is still one of the four.

- **Controls.** Buttons, tabs and text fields are 28 px high, small actions such as the
  pills are 24 px, dialog buttons are 32 px, and a checkbox is 16 × 16 px. Icons and
  glyphs in these controls are 16 px.
- **Rows.** A runner row, a Settings row, a token row, the messages region's heading
  row and each of its messages, and a row or a leftover line of the image card, are at
  least 32 px high.
- **Heights are minimums.** The heights of buttons, tabs, text fields, pills, dialog
  buttons and the runner row are `min-height` values, so text that wraps, or that a
  person spaces more widely, grows them and is never cut off. A Settings row and a
  token row take their 32 px from their content and padding and grow the same way, as
  do the messages region's heading row and each message.
  Of the controls, only the checkbox is a fixed size, 16 × 16 px.
- **Spacing.** Padding, gaps and margins take the steps 4, 8, 12, 16 and 24 px,
  except where the next paragraph exempts them.
- **Radii.** Buttons, fields and the balloon take 6 px; the messages region, cards, the token and
  Settings lists and the in-window dialog take 8 px; a banner's details list takes
  4 px; pills, tabs and chips are fully round. The confirmation window's dialog fills
  its window with square corners.
- **The header and the footer.** The footer's editor part is one row: the two lines of
  text, the configuration path and then the host-wide settings, with the Reload
  config.toml and Edit Host Settings buttons beside them. At 480 px the buttons wrap under
  the text; at 880 px they stay beside it. The editor part sits below the request budget
  line and above the note; the footer has no image line. The request budget line
  keeps its "15 s" together with a no-break space, so that it never breaks between the
  number and the unit; the announcement of the same words keeps a plain space. With the
  editor offered, the budget line shown, and nothing open, with focus where the
  page puts it at load, the header and the footer together take at most 192 px on Windows
  and 208 px on the Mac, at the default 880 × 680. The Mac's bound is higher because its host
  settings line lists more settings and wraps to two lines at that width.
- **Targets.** A button, tab, pill, text field, link or checkbox label is at least
  24 × 24 px, which meets
  [WCAG 2.2 success criterion 2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)
  (AA). The Open run link, the Open Log Folder link and the checkbox
  labels get that height from padding that a margin of the opposite sign takes back, so
  the row around them keeps its height.
  The 16 px checkbox meets the criterion through its spacing exception, which holds
  while the box stays at least 4 px clear of every other target, its label included;
  a label that wraps the box is the same target, so it is not held apart from it. The 44 px target of success criterion 2.5.5 (AAA) is given up.

The scale exempts the focus outline, which the tests do not read, and these named values,
which the tests allow and nothing else:

- the spacing and corner radii of an icon, an `svg` and anything inside it; and the status
  marks, the ring's 2 px and the dot's 5 px margin, and the round corners of both;
- the 3 px padding above and below, and the opposite 3 px margin, of the checkbox labels
  (`.set-label` and `.config-checkbox`), which give them their 24 px targets; the Open run link
  and the Open Log Folder link do the same with 4 px, a step of the scale, so they need no
  exemption;
- three alignment offsets: the 44 px left padding of a card's note, which lines it up with
  the runners' names (the row's 16 px gutter, the 16 px icon column and a 12 px gap); the 1 px
  top margin of a checkbox (`.check` and `.config-checkbox input`), which centres the 16 px box
  on the first 18 px line of text; and the 88 px left padding of the Mac header, which leaves
  room for the window buttons.

The tests read the padding, the margin, the row gap and the column gap of every rendered
element in the page's content (`html`, `body` and the window's wrapper are left out, and hold
none of these) as steps of 0, 4, 8, 12, 16 and 24 px, a margin of the opposite sign by its size,
and read all four corner radii, both radii of an elliptical corner included, as 0, 4, 6 or 8 px
or fully round (100 px or more), where pills, tabs and chips have to be fully round. A value
outside those that none of the rules above covers fails the state. Visually hidden `.vh`
text and elements without a box are skipped by these tests.

The main window's tests of these sizes are described under
[the configuration editor](./configuration.md#the-configuration-editor). The same tests
render the confirmation window, in its own 440 × 240 window with the longest Quit
question, and the in-window dialog in the main window's layer, on both hosts. The
confirmation window's dialog has to lie wholly inside its window, with nothing scrolling.

## The Icons

The notification-area icon has five states, all up, some not up, stopped, stopped by
an error and Marshal not in control of the runners, each in white for a dark taskbar
and in near-black for a light one, at 16, 20, 24, 28 and 32 px. The images are
masks in text, [`white.txt`](../../app/crates/tray/glyphs/white.txt) and
[`near-black.txt`](../../app/crates/tray/glyphs/near-black.txt) under
`app/crates/tray/glyphs/`, embedded with `include_str!` and turned into RGBA when
used, so the app links no image decoder. A file holds 25 blocks, one for each state
and size: a line `<state> <size>`, then `size` rows of `size` characters, where a hex
digit is a pixel's alpha in fifteenths (`f` is opaque) and `.` is none. The shapes were laid out for
each size on its own pixel grid, not scaled, and the white set is drawn a little
lighter than the near-black set because white on a dark ground looks heavier.

To change a glyph, edit the text in both files and run `mise run test:app`. The
tests in `app/crates/tray/tests/glyphs.rs` fail on a missing or malformed block, an
edge pixel, a mostly blank image or two states whose glyphs of one colour differ in
fewer than 12 whole pixels at any size, which is how the five states stay apart. The app polls the
taskbar's mode and the primary display's scaling once a second and replaces the
icon's image only when one changes. An unreadable or absent mode counts as dark, and
is logged once. A change is put on the icon from the event loop's thread, which reads
the newest look decided when it runs (`Watch::current`) and not the one that queued
it, so two looks decided on two threads and queued out of order leave the newer one
on the icon.

Two choices go beyond the design record. The maintainer approved both with the icon
sheet on 2026-11-11 (PT), as [issue #73's comment](https://github.com/axross/runners/issues/73#issuecomment-6870034247) records. The
record draws stopped by an error as a red disc with an exclamation mark; the glyph
is an exclamation mark inside the outline frame in the glyph's own colour, because
the images have two colours only and one mask format. The app icon is the record's
Iris tile with three lines, with 20 and 40 px sizes added, not an outline glyph.

The app icon's source is
[`app-icon.txt`](../../app/crates/tray/glyphs/app-icon.txt). From `app/`,
`cargo run -p marshal-tray --example icons -- app-icon crates/app/icons` writes
`icon.ico` and `icon.png`, at 16, 20, 24, 32, 40 and 48 px, and
`cargo run -p marshal-tray --example icons -- sheet <file.png>` writes the icon
sheet: every state at 16 to 32 px in both colours on a light and a dark taskbar, two
mismatched pairings, and the app icon. The files are written without compression so
the output is the same every time, and `tests/app_icon.rs` fails if the checked-in
icon files differ from what the source produces.

## The Icon's Click, Menu and Tooltip

A click on the icon depends on the host. On Windows, a left click shows the main
window when the button is released, and the menu opens on a right click. On the Mac, a
left click opens the menu, as a click on a menu bar item does, and the window opens
from the menu's Open Marshal.

The menu holds a first line, a separator and five items. The first line is the
summary, a label that cannot be chosen. The items come in this order, in sentence case
on Windows and title case on the Mac:

| Item         | Windows           | Mac               |
| ------------ | ----------------- | ----------------- |
| Open Marshal | Open Marshal      | Open Marshal      |
| Start All    | Start all runners | Start All Runners |
| Stop All     | Stop all runners  | Stop All Runners  |
| Build        | Build image       | Build Image       |
| Quit         | Quit Marshal      | Quit Marshal      |

An item that cannot be chosen now stays in its place, made unavailable when the menu is
built, because Windows does not grey an item that is disabled in place. A menu cannot
say why. The window's tooltips give each reason.

The menu's first line, the icon's tooltip and the live region's summary use one set of
phrases. The first line is the phrase with a capital (`Stopped by you`), the tooltip is
the phrase in lower case after the prefix `Marshal:` (`Marshal: stopped by you`), and
the live region says the first line, with the count of running jobs that GitHub reports
added only while the agent runs. The tooltip is also the icon's accessible name. The
window's heading counts runners, or on a host with only on-demand pools its listeners, and its
summary line, the context line, names the state
the phrase names, with its time where it has one, and then the line's other facts after
`·`. The summary line counts the running jobs and names the running on-demand runners;
the first line, the tooltip and the heading do not. The summary line also names or counts
the pools that do not listen, as the phrase does, as `· ci-large not listening` after the
pools and before the on-demand runners, and GitHub's `· 2 running jobs` come last while it
reports jobs. Every count in the summary line is
joined to the word after it by a no-break space (`3 pools`, `1 skipped`,
`2 on-demand runners running`, `2 running jobs`, `failed 4 times`,
`waiting for 2 runners`), so a count never breaks from its word where the line wraps.
The table below writes them with ordinary spaces. The first line, the tooltip and the
live region's summary keep ordinary spaces. The Settings tab's Updates row repeats the
summary line's drain text, no-break space included. The hyphen in `on-demand` is still a
place where the line can break, after `on-`.

| State                                                   | Context line                                                                                                                                                  |
| ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Running, with nothing below applying                    | `Running since today 03:15 · 3 pools, 1 skipped`, then the not-listening clause, `· 2 on-demand runners running` while any runs, then `· 2 running jobs` last |
| Running, with a restart of the runtime core due         | `Restarting after a failure at 03:52 · running since today 03:15`, with the pools, the on-demand clause and jobs after it                                     |
| Running, with every pool waiting for the engine         | `Waiting for Docker · running since today 03:15 · 3 pools` (`Waiting for Tart`), with the on-demand clause as running has it                                  |
| Starting, stopping, quitting, building                  | `Starting since today 03:52 · 3 pools`, with the on-demand clause as running has it, `Stopping since today 03:52`, and the like                               |
| Stopped by you                                          | `Stopped by you since today 03:40`                                                                                                                            |
| Stopped for a reason the phrase names                   | `Stopped since today 03:41 · the runtime core failed 4 times`: the words of the phrase after its comma follow the middle dot                                  |
| Stopped by a sleep or a network change, a resume armed  | `Stopped after a sleep since today 03:40 · the runners start again on the network they stopped on`                                                            |
| Stopped by a sleep or a network change, no resume armed | `Stopped after a network change since today 03:40`                                                                                                            |
| Stopped after resuming too often                        | `Stopped since today 03:40 · the runners resumed too often`                                                                                                   |
| Stopped for another reason                              | `Stopped since today 03:40`                                                                                                                                   |
| Draining for an update                                  | `Updating to 1.4.0: waiting for 2 runners to finish`, as the phrase, with a capital                                                                           |
| Lost contact, or a state this version lacks             | `Last heard from the agent at 03:52`, or `The agent's state is not known to this version`                                                                     |

A reason that the agent or the system worded, and Marshal did not write, starts a message's
line, and follows the heading's full stop in the message's announcement, with a capital: a
stop's reason, the agent's reason that the runner image cannot run jobs, and a failed
build's message. After a colon it keeps its source's case, so
`The image is missing: docker says no such image` keeps its `docker`. Three kinds of text
keep the case they have:

- a configuration problem, or the agent's message about the configuration when it lists none,
  which start with the name of a setting or of the file;
- the detail on a pool or runner card;
- the notes of the Settings tab, apart from the keep-awake warning, which starts with a
  capital as a sentence.

One phrase differs between the first line and the tooltip. A stopped agent whose
configuration is missing or not valid has no runners to count, so the first line reads
`No runners up`, where the tooltip reads `Marshal: stopped, there is no configuration`
or `Marshal: stopped, the configuration is not valid`.

The count in a phrase is `N of M runners up`, or `all M runners up` when every runner
of two or more is up, or `no runners up` when none is wanted, which a running agent
says of a host with no pool listed. M is the slots of the always-on pools and N the
runners up in them, and the heading, the icon and the settled count use the same
numbers. A pool's runners above its
slots, which an edit that lowered them is stopping, are not counted. A count held above
the slots an edit just removed is cut to the slots at once. A pool the snapshot marks
on-demand, by its `on_demand` entry, is an on-demand pool: its running runners are not
counted, and its slots are not wanted. A pool whose edit removed `scale_set` keeps that
mark while its listener's cleanup waits, so until then its slots stay out of the count and
its runners count as on-demand. When the agent leaves pools out of a snapshot because it
is too large, the count covers only the listed pools, so it can read all up while a pool
that is not listed is down. This is the maintainer's reading of "the target" in
[#72](https://github.com/axross/runners/issues/72#issuecomment-7435029973): the target is
the always-on slots, and running on-demand runners are not counted against it. A host
with only on-demand pools, which is one whose snapshot lists at least one pool and every
listed pool is on-demand, has no slots to count, so it counts its listeners instead (below).
The summary line says how many
on-demand runners run, and they remain runners that may be running a job: the questions
before Stop All and Quit and the stopping and quitting banners mention a job that fails
while any runner is up, on-demand ones included. The states that put a word before the
count (starting, stopping, quitting) leave the count out when none is wanted, except that on
a host with only on-demand pools starting and stopping count its listeners and quitting stays
`quitting`. While the
runners run or start, the count is the settled one: a rise counts at once, and a fall counts once it
has lasted 30 s, so a runner that registers again between jobs does not flip the
tooltip, the menu or the icon. The settle also covers each on-demand pool's listener, by
the pool's name: a pool shows as listening on those surfaces if it listened at any moment
of the last 30 s, going not listening counts after 30 s, listening again counts at once, the
first observation is shown as it is, a pool that leaves the snapshot is forgotten, and a
stop forgets all of it. The context line follows the listeners at once, and the heading
keeps the live count of runners, or of listeners.

A listener does not listen when its state is anything but `listening`, a state this version
does not know included, or when its pool is skipped. The running phrase and context line, the
ones nothing below qualifies, add the pools that do not listen after the count of a host with
at least one always-on pool: `all 4 runners up, ci-large not listening`,
`all 4 runners up, ci-large and ci-small not listening`. The pools are named, by the pool
name in the snapshot's order, only while the tooltip's prefix `Marshal:` and its space, with the whole phrase, fit in the 127
UTF-16 units that the Windows tooltip shows of its 128. Otherwise, and always from three
pools, they are counted: `all 4 runners up, 2 on-demand pools not listening`. The rule is
the same on the Mac, so one state reads the same on both hosts. The context line decides
between naming and counting from the phrase built from the count and the listeners as they
are now, so that once they settle the line and the phrase agree. A pool that does not listen
keeps the icon on some not up, whatever the count, while the agent runs. The drain,
restarting, waiting for the engine, starting, stopping and quitting phrases and lines name
none.

On a host with only on-demand pools the heading, the phrase and the icon count the listeners
that listen, out of the on-demand pools. While the agent's state is running, whether plain, a
drain or waiting for the engine, and every listener listens now, the heading reads
`All on-demand pools listening`. The agent lists no pools while a restart is due, so such a
host then reads `No runners up`. In every other state, a stop of any kind, starting,
stopping, quitting, building and a state outside the agent's control that still has a snapshot,
and whenever a listener does not listen, it reads `1 of 2 on-demand pools listening`: the
listeners listening now, out of the on-demand pools, so a single pool reads
`0 of 1 on-demand pools listening`. The plain running phrase is `all on-demand pools
listening` while every listener listens, as the icon and the tooltip settle it, and otherwise
the pools that do not listen alone, with no count in front: `ci-large not listening`,
`ci-large and ci-small not listening`, `3 on-demand pools not listening`. They are named or
counted by the rule above, measuring `Marshal:` and its space and the clause alone, so two
64-character names are counted. Starting says `starting, 1 of 2 on-demand pools listening`
with the settled listeners, and stopping says `stopping, 1 of 2 on-demand pools listening`
with the live ones. Quitting, the drain, a restart due, waiting for the engine, building and
every stop keep their phrases. The icon is all up while the agent's state is running, no restart is due and
every listener listens, as the settle shows it. The context line names or counts the pools that
do not listen as a running line does, from the listeners as they are now, and the starting,
stopping and stopped lines are the ones above.

The menu's first line and the live region's summary say the phrase with its first letter in
upper case, except a phrase that starts with a pool's name, which keeps the name as written:
the tooltip reads `Marshal: ci-large not listening`, and the first line and the announcement
read `ci-large not listening`. The phrase for each state is below, with the Mac's words in
brackets.

| State                                                      | Phrase                                                                                                                    |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| Draining for an update, while the agent's state is running | `updating to <version>: waiting for N runner(s) to finish`, or `updating to <version>`                                    |
| Running, with a restart of the runtime core due            | `restarting after a failure`                                                                                              |
| Running, with every pool waiting for the container engine  | `waiting for Docker` (`waiting for Tart`)                                                                                 |
| Running on a host with only on-demand pools, plain         | `all on-demand pools listening`, or the pools that do not listen alone: `ci-large not listening`                          |
| Running on any other host, when none of the above applies  | `N of M runners up`, then `, ci-large not listening` or `, 2 on-demand pools not listening` while a pool does not listen  |
| Starting, on a host with only on-demand pools              | `starting, N of M on-demand pools listening`                                                                              |
| Starting on any other host, after Start All or a resume    | `starting, N of M runners up`, or `starting` when no runner is wanted                                                     |
| Stopping or quitting, on a host with only on-demand pools  | `stopping, N of M on-demand pools listening`, and `quitting` alone                                                        |
| Stopping or quitting, on any other host                    | `stopping` or `quitting`, with `, N of M runners up` when a runner is wanted                                              |
| Building the image, or stopping the build                  | `building the runner image` (`building the golden VM`), or `stopping the build`                                           |
| Stopped by you                                             | `stopped by you`                                                                                                          |
| Stopped with no configuration, or one that is not valid    | `stopped, there is no configuration`, or `stopped, the configuration is not valid`                                        |
| Stopped because the image cannot run jobs                  | `stopped, the runner image cannot run jobs` (`stopped, the golden VM cannot run jobs`)                                    |
| Stopped because no pool could start                        | `stopped, no pool could start`                                                                                            |
| Stopped after the runtime core failed four times           | `stopped, the runtime core failed 4 times`                                                                                |
| Stopped after a failed build of the image                  | `stopped, the image build failed` (`stopped, the golden VM build failed`)                                                 |
| Stopped by a sleep or a network change, a resume armed     | `stopped after a sleep, the runners start again on the network they stopped on`, or `after a network change` in its place |
| Stopped by a sleep or a network change, no resume armed    | `stopped after a sleep`, or `stopped after a network change`                                                              |
| Stopped after resuming too often                           | `stopped, the runners resumed too often`                                                                                  |
| Stopped for another reason                                 | `runners stopped`                                                                                                         |
| The app is starting Marshal's agent                        | `starting`                                                                                                                |
| No agent, or one that does not answer                      | `agent not reachable`, or `the agent is not answering`                                                                    |
| Another Marshal process holds the runner lock              | `another Marshal is running`                                                                                              |
| The Mac app is running from outside Applications           | `not in Applications`                                                                                                     |
| The app has lost contact with the agent                    | `lost contact with the agent`                                                                                             |
| An agent state this version does not know                  | `the agent is in a state this version does not know`                                                                      |

Of the running rows, the first that applies is shown, in the order of the table: the
drain, then a restart due, then every pool waiting for the container engine. The count, or
on a host with only on-demand pools its listeners, applies when none of them does.

A stop or a quit asked for during an update's drain shows as stopping or quitting
instead of the drain.

A sleep or a network change stops every runner, and whether that counts as an error depends on
whether a resume is armed, which the snapshot's `lifecycle.resume` says: `waiting` is armed, and
`no_gateway`, no value, or a value this version does not know is not. A stop for resuming too
often is never armed. With a resume armed the icon shows stopped, the banner is neutral and says the
runners start again on their own once the network they stopped on has settled, that on another
network they stay stopped until Start All, and that Start All starts them now. Without one the icon
shows stopped by an error, the banner is an error, the phrase names the cause, and the banner
tells the reader to choose Start All to run the runners again. When no gateway hardware address was
recorded, it first says they will not start again on their own on this network.
The banner's announcement ends with what the runners will do, unless the reason already says it,
as the reason for resuming too often does, or the stop is for a code this version does not know.
Such a stop stays stopped, neutral and `runners stopped`, its announcement is its reason alone,
and its banner offers Start All whatever the resume says.

## Text Size

The window follows no text-size setting of its own, and the app offers no zoom. The
maintainer decided this on 2026-12-05 (PST), as
[#239](https://github.com/axross/runners/issues/239) records. These are known
limitations, and none of them is tested.

- **Windows.** The window is laid out for 100% text size. WebView2 probably
  enlarges the page at a larger size, since it folds the text size into its
  rasterization scale, while the window's own size may follow only the monitor's scale, which is untested without a real device. If
  so, the page has fewer CSS pixels than at 100%: at 200% the default 880 × 680 window is
  about 440 × 340. At sizes such as 200% and 225%, the main window's list has little
  or no room, and the confirmation window, which has a fixed size, can cut off its
  buttons. Both follow from the code's sizes and have not been rendered.
- **Mac.** No documented route was found that lets a third-party app follow the system's text size, so
  the window does not. The display scaling ("Larger Text") and the Zoom feature enlarge
  the whole screen, so they are expected to enlarge Marshal with it.
