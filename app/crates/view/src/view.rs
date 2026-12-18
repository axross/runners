//! the view state: everything the window, the menu and the notification-area icon show,
//! computed from the agent's latest snapshot and the app's own state. The page sets the
//! text of every field as text and never as markup.

use marshal_cli::agent::snapshot::Snapshot;
use serde::Serialize;

use crate::banner::Banner;
use crate::clock::Clock;
use crate::confirm::confirmation;
use crate::control::{Action, Control, Look, control};
use crate::footer::{Footer, footer};
use crate::host::HostWords;
use crate::icon::{IconState, shape};
use crate::images::{self, ImageCard};
use crate::input::{Cause, Connection, Input};
use crate::menu::{Menu, menu};
use crate::pools::{PoolCard, cards};
use crate::region::Region;
use crate::settings::{self, SettingsTab};
use crate::state::{Context, Resident, Stop};
use crate::summary::{Summary, summary};
use crate::tokens::{self, TokensTab};

/// a tab of the window; the window opens on Pools or Tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    Pools,
    Tokens,
    Settings,
}

/// where a link or button takes the reader.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Destination {
    LogFolder,
    /// selects `tab`, then moves focus to the element of the page whose key is `target`;
    /// where no such element is drawn, focus stays where it was.
    Jump {
        tab: Tab,
        target: String,
    },
}

/// an action that takes the reader somewhere, as a message's link beside its one action or
/// the "Marshal" group's button: its text, and where the window takes them when it is
/// activated. The view names both, and the page follows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MessageLink {
    pub label: String,
    pub opens: Destination,
}

impl MessageLink {
    /// Open Log Folder.
    pub(crate) fn log_folder() -> Self {
        Self {
            label: "Open Log Folder".to_string(),
            opens: Destination::LogFolder,
        }
    }

    /// a link that moves the reader to the element of `tab` whose key is `target`.
    pub(crate) fn jump(label: &str, tab: Tab, target: &str) -> Self {
        Self {
            label: label.to_string(),
            opens: Destination::Jump {
                tab,
                target: target.to_string(),
            },
        }
    }

    /// the link a message's lines call for: Open Log Folder when a line names the host's log
    /// folder, which is when a message sends the reader there.
    pub(crate) fn for_lines(lines: &[String], words: &HostWords) -> Option<Self> {
        lines
            .iter()
            .any(|line| line.contains(words.log_folder))
            .then(Self::log_folder)
    }
}

/// the whole window saying why Marshal does not control the runners.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FullWindow {
    pub heading: String,
    pub lines: Vec<String>,
    pub action: Option<Control>,
    /// Open Log Folder, when a line names the host's log folder. The announcement does
    /// not carry it.
    pub link: Option<MessageLink>,
    pub announcement: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Header {
    pub heading: String,
    pub line: String,
    /// Start All, Stop All and, while an image needs building, Build Image.
    pub controls: Vec<Control>,
    /// the tab the window opens on: Tokens while no repository has a token.
    pub opens_on: Tab,
    /// the chip on the Tokens tab.
    pub tokens_chip: Option<String>,
    /// the chip on the Settings tab.
    pub settings_chip: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListWindow {
    pub header: Header,
    /// the region that leads the scrolling list, over every tab. Boxed, so the list
    /// window stays near the size of the full window.
    pub region: Box<Region>,
    pub pools: Vec<PoolCard>,
    /// what stands where the pools would be when there are none.
    pub pools_note: Option<String>,
    /// each image's state and rows, and the leftovers, as the image card draws them. Boxed, as
    /// the region is, so the list window stays near the size of the full window.
    pub image_card: Box<ImageCard>,
    pub tokens: TokensTab,
    pub settings: SettingsTab,
    /// whether the list is the last one heard: its words take the low-emphasis colour.
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Body {
    Full(FullWindow),
    List(ListWindow),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Window {
    pub body: Body,
    pub footer: Footer,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor: Option<crate::EditorAccess>,
}

/// something that needs the user's eye, which the live region says when it appears.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Attention {
    pub key: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct View {
    pub icon: IconState,
    pub tooltip: String,
    pub summary: Summary,
    pub menu: Menu,
    pub window: Window,
    pub attention: Vec<Attention>,
    /// GitHub status's one-time announcements, which the live region says once each,
    /// in order, at least 5 s apart.
    pub github_attention: Vec<Attention>,
    /// the request budget's level, while the window shows GitHub status.
    pub github_level: Option<String>,
}

fn full_window(context: &Context<'_>) -> FullWindow {
    let try_again = || control(context, Action::TryAgain, "Try Again", Look::Solid, None);
    let (heading, lines, action): (&str, Vec<String>, Option<Control>) = match &context.resident {
        Resident::NoAgent
        | Resident::LostContact {
            cause: Cause::RestartFailed,
            ..
        } => (
            "Marshal cannot reach its agent",
            vec![format!(
                "The agent did not start, or stopped answering and did not come back after one restart. The log in {} says why.",
                context.input.words.log_folder
            )],
            Some(try_again()),
        ),
        Resident::LostContact {
            cause: Cause::Busy, ..
        } => (
            "Marshal cannot reach its agent",
            vec!["The agent is busy. Marshal tries again every 5 s.".to_string()],
            Some(try_again()),
        ),
        Resident::NotAnswering => (
            "The agent is not answering",
            vec![
                "Marshal's agent did not answer within 5 s, and its runners may still be running."
                    .to_string(),
                context.input.words.end_stuck_agent.to_string(),
            ],
            Some(try_again()),
        ),
        Resident::LockHeld => (
            "Another Marshal is running",
            vec![context.input.words.lock_held.to_string()],
            None,
        ),
        Resident::OutsideApplications => (
            "Move Marshal to Applications",
            vec![
                "Marshal runs its runners only when it is opened from Applications.".to_string(),
                "Quit this copy, move Marshal to the Applications folder, and open it from there."
                    .to_string(),
            ],
            Some(control(
                context,
                Action::Quit,
                "Quit Marshal",
                Look::Solid,
                None,
            )),
        ),
        Resident::Quitting => (
            "Quitting Marshal",
            vec!["The window closes with the app.".to_string()],
            None,
        ),
        _ => (
            "Starting Marshal",
            vec!["Connecting to the agent.".to_string()],
            None,
        ),
    };
    let lead = lines.first().cloned().unwrap_or_default();
    FullWindow {
        heading: heading.to_string(),
        announcement: format!("{heading}. {lead}"),
        link: MessageLink::for_lines(&lines, &context.input.words),
        lines,
        action,
    }
}

/// whether the header offers Build Image: a build runs or has just failed, or any image is
/// missing, does not match, is out of date or failed to build.
fn header_offers_build(context: &Context<'_>, images: &ImageCard) -> bool {
    matches!(context.resident, Resident::Building { .. })
        || matches!(context.resident, Resident::Stopped(Stop::ImageBuildFailed))
        || images.calls_for_a_build()
}

fn header(
    context: &Context<'_>,
    summary: &Summary,
    region: &Region,
    images: &ImageCard,
    tokens: &TokensTab,
    settings: &SettingsTab,
) -> Header {
    let banner_leads = region.messages().any(|banner| {
        banner.action.as_ref().is_some_and(|action| {
            action.available && matches!(action.action, Action::BuildImage | Action::TryAgain)
        })
    });
    let start_look = if banner_leads {
        Look::Neutral
    } else {
        Look::Solid
    };
    let mut controls = vec![
        control(context, Action::StartAll, "Start All", start_look, None),
        control(
            context,
            Action::StopAll,
            "Stop All",
            Look::Destructive,
            confirmation(context, &Action::StopAll),
        ),
    ];
    if header_offers_build(context, images) {
        controls.push(control(
            context,
            Action::BuildImage,
            "Build Image",
            Look::Tonal,
            None,
        ));
    }
    Header {
        heading: summary.heading.clone(),
        line: summary.line.clone(),
        controls,
        opens_on: if tokens::none_has_a_token(context) {
            Tab::Tokens
        } else {
            Tab::Pools
        },
        tokens_chip: tokens.chip.clone(),
        settings_chip: settings.chip.clone(),
    }
}

fn pools_note(context: &Context<'_>) -> Option<String> {
    if !context.pools.is_empty() {
        return None;
    }
    match &context.resident {
        Resident::Stopped(Stop::NoConfiguration) => {
            Some("No pools are listed while there is no configuration.".to_string())
        }
        Resident::Stopped(Stop::InvalidConfiguration) => {
            Some("No pools are listed while the configuration cannot be read.".to_string())
        }
        _ => None,
    }
}

fn attention(cards: &[PoolCard]) -> Vec<Attention> {
    let mut found = Vec::new();
    for card in cards {
        found.extend(
            card.on_demand
                .as_ref()
                .and_then(|listener| listener.attention.clone()),
        );
        let skipped = card.state == "Skipped" && card.mark.is_some();
        let rejected = card
            .pill
            .as_ref()
            .is_some_and(|pill| matches!(pill.action, Action::ReplaceToken(_)));
        if let Some(note) = card.note.as_ref().filter(|_| skipped || rejected) {
            found.push(Attention {
                key: format!("pool:{}:{note}", card.name),
                text: format!("Pool {}: {note}", card.name),
            });
        }
        for item in card
            .diagnostics
            .iter()
            .flat_map(|section| &section.items)
            .filter(|item| item.problem)
        {
            found.push(Attention {
                key: format!("diagnostics:{}:{}:{}", card.name, item.container, item.text),
                text: format!("Pool {}: {}: {}", card.name, item.container, item.text),
            });
        }
    }
    found
}

fn github_attention(cards: &[PoolCard]) -> Vec<Attention> {
    let mut found: Vec<Attention> = Vec::new();
    for item in cards
        .iter()
        .flat_map(|card| &card.github_notes)
        .filter_map(|note| note.attention.clone())
    {
        if !found.iter().any(|each| each.key == item.key) {
            found.push(item);
        }
    }
    found
}

/// the view for `input`.
#[must_use]
pub fn build(input: &Input<'_>) -> View {
    let context = Context::new(input);
    let editor = input.editor.then(|| {
        crate::editor_access(
            if cfg!(target_os = "macos") {
                marshal_cli::profile::Profile::Axmc
            } else {
                marshal_cli::profile::Profile::Axpc
            },
            input.connection,
            input.snapshot,
        )
    });
    let summary = summary(&context);
    let footer = footer(&context);
    let menu = menu(&context, &summary.menu_line);
    let icon = shape(&context);
    let tooltip = summary.tooltip.clone();
    if !context.has_list() {
        return View {
            icon,
            tooltip,
            menu,
            window: Window {
                body: Body::Full(full_window(&context)),
                footer,
                editor,
            },
            summary,
            attention: Vec::new(),
            github_attention: Vec::new(),
            github_level: None,
        };
    }
    let region = Box::new(Region::of(&context));
    let tokens = tokens::tab(&context);
    let settings = settings::tab(&context);
    let images = images::card(&context);
    let header = header(&context, &summary, &region, &images, &tokens, &settings);
    let pools = cards(&context);
    View {
        icon,
        tooltip,
        menu,
        attention: attention(&pools),
        github_attention: github_attention(&pools),
        github_level: crate::github::level(&context),
        window: Window {
            body: Body::List(ListWindow {
                header,
                region,
                pools_note: pools_note(&context),
                pools,
                image_card: Box::new(images),
                tokens,
                settings,
                stale: context.is_stale(),
            }),
            footer,
            editor,
        },
        summary,
    }
}

impl View {
    /// the messages of the list's region, the state message first, or none while the
    /// whole window speaks.
    #[must_use]
    pub fn banners(&self) -> Vec<&Banner> {
        match &self.window.body {
            Body::List(list) => list.region.messages().collect(),
            Body::Full(_) => Vec::new(),
        }
    }

    /// the list of the window, when it shows one.
    #[must_use]
    pub fn list(&self) -> Option<&ListWindow> {
        match &self.window.body {
            Body::List(list) => Some(list),
            Body::Full(_) => None,
        }
    }

    /// the full-window state, when the whole window speaks.
    #[must_use]
    pub fn full(&self) -> Option<&FullWindow> {
        match &self.window.body {
            Body::Full(full) => Some(full),
            Body::List(_) => None,
        }
    }
}

/// the view of a snapshot alone, as the agent's latest and connected: for a caller that
/// has no more than a snapshot to show.
fn of_snapshot(snapshot: Option<&Snapshot>) -> View {
    let connection = if snapshot.is_some() {
        Connection::Connected
    } else {
        Connection::StartingMarshal
    };
    build(&Input::new(connection, snapshot, Clock::new(0, 0)))
}

/// the icon's state for a snapshot alone.
#[must_use]
pub fn icon_state(snapshot: Option<&Snapshot>) -> IconState {
    of_snapshot(snapshot).icon
}

/// the icon's tooltip for a snapshot alone.
#[must_use]
pub fn tooltip(snapshot: Option<&Snapshot>) -> String {
    of_snapshot(snapshot).tooltip
}
