---
type: Specification
title: "GitHub status in the window"
description: "When does the window subscribe to GitHub, what can its indicators establish, and what does an always-on pool's card say about its labels?"
---

# GitHub status in the window

While the main window is shown and not minimized, the session opens a second
connection to the agent and holds the `github` subscription on it, renewing it every
30 s and subscribing again when the agent answers `not_subscribed`. Hiding or
minimizing the window closes that connection, which ends the subscription, so the
agent collects GitHub display status only while someone can see the answer; [CLI](../marshal-cli/github-status.md#github-status)
owns the topic and what the agent does with it. The app tells the session when the
window is shown, hidden, minimized or restored, from the window's events and from
every place it shows or hides it.

Each runner with a registration gets a GitHub column beside its local state, in words
that begin "GitHub:": checking…, offline, idle, running a job, not listed, or not shown
when the agent's value left the runner out for size. A runner reads as checking until
its repository was checked after both the window opened and the runner entered its
current state, so a list read before then never makes it not listed. The window looks a
runner up under its `registered_name` from the snapshot, which on a native macOS pool is
not the name of its job VM, and under its `workload` where a row has none. A runner
waiting for its VM's deletion holds no registration, so it gets no GitHub column, no
GitHub words in its accessible label and no place in the running jobs. While checks are
paused, or GitHub cannot answer for the repository, the last values read since the
runner entered its state stay, marked with their time, even when they were read before
the window opened. A busy runner
whose job is known shows the workflow and job names, cleaned again and cut to 120 code
points, and an Open run link. Open run is an element with the link role that takes Tab
in list order; its accessible name names the job and the runner. It passes the pool
and the runner's name to `open_job`; the session builds the address from the pool's
configured repository and the job's two numbers, and when the runner or its job is
gone nothing opens and the pool says "That job has ended." for a minute. If a focused
Open run goes away with its runner, focus moves to the pool's heading. The agent's
value does not say which runners it left out for size, so while it left any out,
every registered runner it does not list reads "not shown" rather than "not listed".
A word of the topic's open sets this reader does not know reads as checking, or says
nothing on the card.

An organisation pool uses its organisation and runner group to select GitHub
status, then matches the host's runner by name. Its busy runner reads
"Job not shown for organisation runners" and has no Open run link. The session
also refuses a job-page request for an organisation pool, rather than using a
repository entry with the same runner name. Organisation status keeps the same
freshness and held-value rules as repository status.

A pool's card says when job names are hidden or could not be read, and when GitHub
cannot answer for its repository, with the last check's time and when Marshal tries
again; a token cause W1's card already gives is not said twice, and a repository with
no stored token shows nothing from GitHub. The footer's first line is the request
budget, "not known yet" before any answer, and says when checks are slowed; a pause is
a banner. The summary line counts running jobs; the menu, the icon and its tooltip do
not. An agent without the topic, or one with no room for the subscription, is said in
the footer, and the latter is asked again every 60 s.

The live region says the running-jobs count with the summary, at most once per 5 s,
and each one-time GitHub announcement once, queued in order and written at least 5 s
after the last write: checks slowing or back to every 15 s, hidden or unreadable job
names, a repository GitHub cannot answer for, GitHub status unavailable, and a job that
has ended. A pause is said at once by its banner.

`app/crates/view/tests/view/github.rs` covers the states from a recorded value in
`tests/fixtures/github/`, `app/crates/session/tests/session/github.rs` the
subscription's lifecycle and Open run's address, `tests/frontend/github.test.mjs` the
column, the link's Tab stop, name and focus move, and `tests/ipc.rs` that showing and
hiding the window opens and ends the subscription and that the opener plugin's own
commands are refused.

## On-Demand Pools in the Window

A pool with `scale_set` adds a text line to its existing card:
"On demand · `<scale set>` · `<listener state>`". While listening with the window
subscribed to `github`, it adds "`<n>` assigned" from that pool's `scale_sets`
entry. The assigned, running and registered-idle counts come from the listener's
existing session statistics; showing them makes no extra display request. The
entry can exist without a repository display entry, and an unanswered initial
session is not a measured zero. The `repositories` and `budget` scopes keep their
existing meanings. The window's count of runners up leaves an on-demand pool's runners
out, and the summary line says how many of them run: see
[the count rule](./window.md#the-icons-click-menu-and-tooltip). A listener that is not
listening also shows in the phrase, the summary line and the icon's glyph, by the pool's
name or in a count; on a host with only on-demand pools the listeners are what the
heading and the phrase count, as `1 of 2 on-demand pools listening`. A listener has no
item of its own until a later part of [#239](https://github.com/axross/runners/issues/239).

The listener states are listening, another listener, rejected, store error,
backing off and stopped. The card shows the applicable non-secret reason, HTTP
status, refused host, or token-store error kind and code; a status or host the
reason already names is not added a second time. The state word is the plain
"Rejected", because the reason says whether GitHub or Marshal refused the pool.
The view draws the line for any snapshot that carries `on_demand`, whatever the
host, so a Mac window draws it for a Linux pool with `scale_set` in the same words.
A Mac window shows none for a native macOS pool, because the Mac agent's
configuration check rejects `scale_set` there, not because the view tests the host.
A label mismatch says
"scale-set label mismatch", without inventing an HTTP status. Incomplete cleanup
keeps the exact pending non-secret runner identities visible; a stopped container
is not evidence that GitHub has removed the registration. Listener-state changes
use the existing status announcements without moving focus. There is no new
layout, control or view.

The listener belongs to the resident agent, not the window's display connection.
Hiding or minimizing the window ends display collection but jobs still start.
**Stop all runners**, **Start all runners**, **Quit Marshal** and update drain retain their existing
lifecycle behavior. [On-demand pools](../marshal-cli/on-demand-pools.md) owns admission,
failures, token refresh and cleanup, and
[Configure Windows runner pools](../runner-hosts/windows-pools.md#on-demand-pools-in-the-resident-agent)
and
[Configure Mac runner pools](../runner-hosts/mac-pools.md#on-demand-pools-in-the-resident-agent)
give the operator setup, and
[Removing an Unwanted Scale Set](../runner-hosts/windows-pools.md#removing-an-unwanted-scale-set)
the manual scale-set deletion, which is the same on both hosts.

This section describes the implementation contract, not a live product
verification result. Native-Windows rendering of every listener state, its status
announcement and hidden-window job delivery remain unverified here, and so does
every Mac on-demand state on a real Mac with Tart. The Mac window draws the line
from the same view code and fixtures, tested on any operating system with the Mac's
words; it adds no Mac layout, control or view, and its line changes no Mac always-on pool.
A native macOS pool cannot be on-demand.

## Labels on the Card

An always-on pool's card lists the labels its runners register with as one text line
under the runner-group line, if it has one, and above the card's note:
`Labels: self-hosted, linux, x64, axpc`. The list is in the order the agent reports them,
the platform's labels and then the routing label or the pool's own, and "Labels: " is in
the low tone. Each label is kept whole with its comma, so the line breaks between labels
and never at a hyphen; only a label wider than the line breaks inside it. A Mac draws its native macOS pool's
`Labels: self-hosted, macOS, ARM64, axmc` and its Linux pool's
`Labels: self-hosted, linux, ARM64, axmc` the same way. A pool that reports an empty list
reads `Labels: none`.

The line is on every always-on card the list shows, whatever its state: a Stopped or
Skipped card shows the labels its runners register with when they run, and a card under
lost contact shows the labels of the last list heard. An agent that does not report the
labels of a pool, which [CLI](../marshal-cli/agent-protocol.md) says how a reader tells, gets
"Labels unavailable: the running agent does not report them." in the low tone, as the
footer says of GitHub status. An on-demand card has no labels line and keeps its
scale-set name; an always-on pool that still carries its old listener's line keeps its
labels line beside it, and none is drawn while the runtime core restarts, in a full-window
state, or with no configuration or an invalid one, since no card is listed then.

The view composes the words, the lead and each label with its comma, and the page draws
them as text with one space between labels; [CLI](../marshal-cli/agent-protocol.md) owns the field.
`app/crates/view/tests/view/labels.rs` covers the words,
`app/crates/app/tests/frontend/labels.test.mjs` the drawing, and the render check draws each state in
both themes, forced colours and at 880 and 480 px, and fails a label that breaks.
