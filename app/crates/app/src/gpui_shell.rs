//! The selectable native shell. Its foreground entity outlives every window;
//! only the session's completion ends the ordinary application loop.

mod bridge;
mod question;

use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::{Button, ColorTokens};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Context, Div, Entity, Global, QuitMode, Role, TitlebarOptions, Window,
    WindowAppearance, WindowOptions, div,
};
use marshal_session::{Chosen, Handle, NoUpdates, Present, Then, choose};
use marshal_view::{Action, View};
use tokio::runtime::{Builder, Handle as RuntimeHandle};

use crate::host::Host;
use bridge::{Bridge, Delivery, Effect};

pub fn run() -> ExitCode {
    let runtime = match Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: Marshal cannot start its session runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    let executor = runtime.handle().clone();
    let status = Rc::new(Cell::new(ExitCode::SUCCESS));
    let result = Rc::clone(&status);
    let app = gpui_kit::application().with_quit_mode(QuitMode::Explicit);
    app.on_reopen(|cx| {
        if let Some(entity) = cx
            .try_global::<Resident>()
            .map(|resident| resident.screen.clone())
            && let Err(error) = open(&entity, cx)
        {
            eprintln!("error: Marshal cannot reopen its window: {error}");
        }
    });
    app.run(move |cx| {
        if let Err(error) = start(executor, cx) {
            eprintln!("error: Marshal cannot start: {error}");
            result.set(ExitCode::FAILURE);
            cx.quit();
        }
    });
    // A platform-forced exit can return before the session ends. Never wait
    // for a callback on the event loop that has already returned.
    runtime.shutdown_timeout(Duration::from_secs(2));
    status.get()
}

struct Resident {
    screen: Entity<Screen>,
    _receiver: gpui_kit::Task<()>,
}
impl Global for Resident {}

fn start(runtime: RuntimeHandle, cx: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let host = Host::resolve()?;
    let at_login = host.at_login;
    gpui_kit::init(cx);
    let (bridge, inbox) = bridge::channel();
    let (handle, session) = host.session(bridge.clone(), |_, _, _, _| (None, Arc::new(NoUpdates)));
    attach(handle, Arc::clone(&bridge), inbox, at_login, cx)?;
    runtime.spawn(async move {
        session.await;
        bridge.send(Effect::Shutdown);
    });
    Ok(())
}

fn attach(
    handle: Handle,
    bridge: Arc<Bridge>,
    mut inbox: bridge::Inbox,
    at_login: bool,
    cx: &mut App,
) -> Result<(), Box<dyn std::error::Error>> {
    let screen = cx.new(|_| Screen {
        handle,
        bridge,
        main: None,
        question: None,
        view: None,
        visible: false,
        announcement_id: 0,
        announcements: Vec::new(),
        announced: String::new(),
    });
    let observed = screen.clone();
    cx.on_window_closed(move |cx, id| {
        observed.update(cx, |screen, _| {
            if screen.main.is_some_and(|window| window.window_id() == id) {
                screen.main = None;
                screen.handle.window_shown(false);
                screen.bridge.send(Effect::ClearSecrets);
            }
            if screen
                .question
                .is_some_and(|window| window.window_id() == id)
            {
                screen.question = None;
            }
        });
    })
    .detach();
    if !at_login {
        open(&screen, cx)?;
    }
    let weak = screen.downgrade();
    let receiver = cx.spawn(async move |cx| {
        while let Some(delivery) = inbox.recv().await {
            if matches!(delivery, Delivery::Effect(Effect::Shutdown)) {
                cx.update(|cx| cx.quit());
                break;
            }
            if weak
                .update(cx, |screen, cx| screen.deliver(delivery, cx))
                .is_err()
            {
                break;
            }
        }
    });
    cx.set_global(Resident {
        screen,
        _receiver: receiver,
    });
    Ok(())
}

fn open(screen: &Entity<Screen>, cx: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(main) = screen.read(cx).main {
        main.update(cx, |_, window, _| window.activate_window())?;
        return Ok(());
    }
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Marshal".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let (window, _) = gpui_kit::open_window(options, cx, |window, cx| {
        let handle = screen.read(cx).handle.clone();
        let bridge = Arc::clone(&screen.read(cx).bridge);
        let set_visible = move |visible| {
            handle.window_shown(visible);
            bridge.send(if visible {
                Effect::WindowShown
            } else {
                Effect::ClearSecrets
            });
        };
        set_visible(window.is_visible());
        window
            .observe_window_visibility(move |visibility, _, _| set_visible(visibility.is_visible()))
            .detach();
        screen.clone()
    })?;
    screen.update(cx, |screen, cx| {
        screen.main = Some(window);
        let handle = screen.handle.clone();
        let bridge = Arc::clone(&screen.bridge);
        cx.spawn(async move |_, _| {
            if let Ok(shown) = handle.read_view(None).await {
                bridge.present(&shown);
            }
        })
        .detach();
    });
    Ok(())
}

struct Screen {
    handle: Handle,
    bridge: Arc<Bridge>,
    main: Option<AnyWindowHandle>,
    question: Option<AnyWindowHandle>,
    view: Option<Box<View>>,
    visible: bool,
    announcement_id: u64,
    announcements: Vec<String>,
    announced: String,
}

impl Screen {
    fn deliver(&mut self, delivery: Delivery, cx: &mut Context<Self>) {
        match delivery {
            Delivery::Snapshot(view) => self.view = Some(view),
            Delivery::Effect(Effect::Announce(message)) => {
                if self.visible && self.main.is_some() {
                    self.announcements.push(message);
                }
            }
            Delivery::Effect(Effect::WindowShown) => self.visible = true,
            Delivery::Effect(Effect::ClearSecrets) => {
                self.visible = false;
                self.announcements.clear();
                self.announced.clear();
            }
            Delivery::Effect(Effect::Question { question, then }) => {
                if let Some(window) = self.question {
                    let _ = window.update(cx, |_, window, _| window.activate_window());
                } else {
                    match question::open(question, then, self.handle.clone(), cx) {
                        Ok(window) => self.question = Some(window),
                        Err(error) => eprintln!("error: Marshal cannot show its question: {error}"),
                    }
                }
            }
            Delivery::Effect(Effect::Shutdown) => {}
        }
        cx.notify();
    }

    fn request_quit(&self) {
        let Some(item) = self.view.as_ref().and_then(|view| {
            view.menu
                .items
                .iter()
                .find(|item| item.action == Action::Quit)
        }) else {
            return;
        };
        match choose(item, self.main.is_some()) {
            Chosen::Quit => self.handle.quit(),
            Chosen::AskInOwnWindow {
                question,
                then: Then::Quit,
            } => self.bridge.send(Effect::Question {
                question,
                then: Then::Quit,
            }),
            _ => {}
        }
    }
}

fn panel(window: &Window) -> (Div, ColorTokens) {
    let colors = match window.appearance() {
        WindowAppearance::Light | WindowAppearance::VibrantLight => ColorTokens::light(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark => ColorTokens::dark(),
    };
    let panel = div()
        .size_full()
        .flex()
        .flex_col()
        .items_start()
        .gap_4()
        .p_4()
        .bg(colors.background)
        .text_color(colors.foreground);
    (panel, colors)
}

fn button(id: &'static str, label: String, colors: &ColorTokens) -> Button {
    Button::new(id)
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(colors.border)
        .bg(colors.secondary)
        .text_color(colors.secondary_foreground)
        .focus_visible(|style| style.border_color(colors.ring))
        .accessibility_label(label.clone())
        .child(label)
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let summary = self
            .view
            .as_ref()
            .map_or("Connecting to the agent", |view| &view.menu.summary);
        if !self.announcements.is_empty() {
            self.announcement_id = self.announcement_id.wrapping_add(1);
            self.announced = self.announcements.join("\n");
            self.announcements.clear();
        }
        let (panel, colors) = panel(window);
        panel
            .child(summary.to_owned())
            .child(
                div()
                    .id(("announcement", self.announcement_id))
                    .role(Role::Status)
                    .child(self.announced.clone()),
            )
            .child(
                button("quit", "Quit Marshal".into(), &colors)
                    .disabled(self.view.is_none())
                    .on_click(cx.listener(|screen, _, _, _| screen.request_quit())),
            )
    }
}

#[cfg(all(test, debug_assertions, target_os = "linux"))]
mod lifecycle_test;
