//! The selectable native shell. Its foreground entity outlives every window;
//! only the session's completion ends the ordinary application loop.

mod activation;
mod bridge;
#[cfg(any(windows, target_os = "macos"))]
mod native;
mod question;
mod routing;
mod token;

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
use marshal_session::{Act, Chosen, Confirmable, Handle, NoUpdates, Present, Then, choose};
use marshal_view::View;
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
    let primary = match runtime.block_on(activation::claim()) {
        Ok(Some(primary)) => primary,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: Marshal cannot establish GUI activation: {error}");
            return ExitCode::FAILURE;
        }
    };
    let (bridge, inbox) = bridge::channel();
    let activation = bridge.clone();
    let listener = runtime.spawn(primary.listen(move || activation.send(Effect::Show)));
    let executor = runtime.handle().clone();
    let status = Rc::new(Cell::new(ExitCode::SUCCESS));
    let result = Rc::clone(&status);
    let app = gpui_kit::application().with_quit_mode(QuitMode::Explicit);
    #[cfg(any(windows, target_os = "macos"))]
    let app = app.with_windowing(gpui_kit::WindowingRequest::Headless);
    let reopen = bridge.clone();
    app.on_reopen(move |_| reopen.send(Effect::Show));
    app.run(move |cx| {
        if let Err(error) = start(executor, bridge, inbox, cx) {
            eprintln!("error: Marshal cannot start: {error}");
            result.set(ExitCode::FAILURE);
            cx.quit();
        }
    });
    // A platform-forced exit can return before the session ends. Never wait
    // for a callback on the event loop that has already returned.
    listener.abort();
    runtime.shutdown_timeout(Duration::from_secs(2));
    status.get()
}

struct Resident {
    screen: Entity<Screen>,
    _receiver: gpui_kit::Task<()>,
}
impl Global for Resident {}

fn start(
    runtime: RuntimeHandle,
    bridge: Arc<Bridge>,
    inbox: bridge::Inbox,
    cx: &mut App,
) -> Result<(), Box<dyn std::error::Error>> {
    let host = Host::resolve()?;
    let at_login = host.at_login;
    gpui_kit::init(cx);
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
    #[cfg(any(windows, target_os = "macos"))]
    let tray = native::Tray::new(bridge.clone(), cx)?;
    let screen = cx.new(|_| Screen {
        #[cfg(any(windows, target_os = "macos"))]
        tray,
        handle,
        bridge,
        routing: routing::Routing::default(),
        token: token::TokenEditor::default(),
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
        observed.update(cx, |screen, cx| {
            if screen.main.is_some_and(|window| window.window_id() == id) {
                screen.main = None;
                #[cfg(target_os = "macos")]
                cx.set_activation_policy(gpui_kit::ActivationPolicy::Accessory);
                screen.set_visible(false, cx);
            }
            if screen
                .question
                .as_ref()
                .is_some_and(|pending| pending.window().window_id() == id)
            {
                screen.question = None;
            }
            cx.notify();
        });
        #[cfg(windows)]
        release_unused_gpu(cx);
    })
    .detach();
    if !at_login {
        screen.read(cx).bridge.send(Effect::Show);
    }
    let weak = screen.downgrade();
    let receiver = cx.spawn(async move |cx| {
        while let Some(delivery) = inbox.recv().await {
            if matches!(delivery, Delivery::Effect(Effect::Shutdown)) {
                cx.update(|cx| cx.quit());
                break;
            }
            #[cfg(windows)]
            if matches!(
                delivery,
                Delivery::Effect(Effect::Show | Effect::Question { .. })
            ) && let Some(attach) = cx.update(|cx| {
                cx.graphical_environment().is_none().then(|| {
                    cx.request_windowing(gpui_kit::WindowingRequest::Windowed(
                        gpui_kit::GraphicalEnvironment::detect(),
                    ))
                })
            }) && let Err(error) = attach.await
            {
                eprintln!("error: Marshal cannot attach its display: {error}");
                continue;
            }
            if matches!(delivery, Delivery::Effect(Effect::Show)) {
                cx.update(|cx| {
                    let screen = cx.global::<Resident>().screen.clone();
                    if let Err(error) = open(&screen, cx) {
                        eprintln!("error: Marshal cannot show its window: {error}");
                        #[cfg(windows)]
                        release_unused_gpu(cx);
                    }
                });
                continue;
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

#[cfg(windows)]
fn release_unused_gpu(cx: &App) {
    use gpui_kit::TaskExt as _;
    if cx.windows().is_empty() && cx.graphical_environment().is_some() {
        cx.request_windowing(gpui_kit::WindowingRequest::Headless)
            .detach_and_log_err(cx);
    }
}

fn open(screen: &Entity<Screen>, cx: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(main) = screen.read(cx).main {
        cx.activate(true);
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
        screen.update(cx, |screen, cx| screen.set_visible(window.is_visible(), cx));
        let observed = screen.downgrade();
        window
            .observe_window_visibility(move |visibility, window, cx| {
                let _ = observed.update(cx, |screen, cx| {
                    screen.visibility_changed(visibility.is_visible(), window, cx);
                });
            })
            .detach();
        let closing = screen.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let _ = closing.update(cx, |screen, cx| screen.token.clear_in(window, cx));
            true
        });
        screen.clone()
    })?;
    #[cfg(target_os = "macos")]
    cx.set_activation_policy(gpui_kit::ActivationPolicy::Regular);
    cx.activate(true);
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
    #[cfg(any(windows, target_os = "macos"))]
    tray: native::Tray,
    handle: Handle,
    bridge: Arc<Bridge>,
    routing: routing::Routing,
    token: token::TokenEditor,
    main: Option<AnyWindowHandle>,
    question: Option<question::Pending>,
    view: Option<Box<View>>,
    visible: bool,
    announcement_id: u64,
    announcements: Vec<String>,
    announced: String,
}

impl Screen {
    fn visibility_changed(&mut self, visible: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !visible {
            self.token.clear_in(window, cx);
        }
        self.set_visible(visible, cx);
    }

    fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.handle.window_shown(visible);
        self.deliver(
            Delivery::Effect(if visible {
                Effect::WindowShown
            } else {
                Effect::ClearSecrets
            }),
            cx,
        );
    }

    fn deliver(&mut self, delivery: Delivery, cx: &mut Context<Self>) {
        match delivery {
            Delivery::Snapshot(view) => {
                #[cfg(any(windows, target_os = "macos"))]
                self.tray.show(&view, cx);
                self.routing.availability(view.window.editor.as_ref());
                self.token.reconcile(&view);
                self.view = Some(view);
            }
            Delivery::Effect(Effect::Menu(id)) => self.run_menu_item(&id, cx),
            Delivery::Effect(Effect::Announce(message)) => {
                if self.visible && self.main.is_some() {
                    self.announcements.push(message);
                }
            }
            Delivery::Effect(Effect::WindowShown) => self.visible = true,
            Delivery::Effect(Effect::ClearSecrets) => {
                self.token.clear();
                self.routing.hidden(cx);
                self.visible = false;
                self.announcements.clear();
                self.announced.clear();
            }
            Delivery::Effect(Effect::Question { question, then }) => {
                self.routing.hidden(cx);
                self.token.clear();
                if let Err(error) = question::ask(self, question, then, cx) {
                    eprintln!("error: Marshal cannot show its question: {error}");
                    #[cfg(windows)]
                    release_unused_gpu(cx);
                }
            }
            Delivery::Effect(Effect::Show | Effect::Shutdown) => {}
        }
        cx.notify();
    }

    fn run_menu_item(&self, id: &str, cx: &mut Context<Self>) {
        let Some(item) = self.view.as_ref().and_then(|view| {
            view.menu
                .items
                .iter()
                .find(|item| marshal_tray::menu_id(&item.action) == Some(id))
        }) else {
            return;
        };
        match choose(item, self.visible && self.main.is_some()) {
            Chosen::Open => self.bridge.send(Effect::Show),
            Chosen::Quit => self.handle.quit(),
            Chosen::AskInMainWindow { question, then } => {
                let act = match then {
                    Confirmable::StopAll => Act::StopAll,
                    Confirmable::StopBuild => Act::StopBuild,
                };
                self.bridge.send(Effect::Question {
                    question,
                    then: Then::Act(act),
                });
            }
            Chosen::AskInOwnWindow { question, then } => {
                self.bridge.send(Effect::Question { question, then })
            }
            choice @ (Chosen::Run(_) | Chosen::TryAgain) => {
                let handle = self.handle.clone();
                cx.spawn(async move |_, _| {
                    let result = if let Chosen::Run(act) = choice {
                        handle.act(act).await
                    } else {
                        handle.try_again().await
                    };
                    if let Err(error) = result {
                        eprintln!("warning: Marshal menu action failed: {error}");
                    }
                })
                .detach();
            }
            Chosen::Nothing => {}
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
        if let Some(question::Pending::InMain(_, question)) = &self.question {
            return div().size_full().child(question.clone()).into_any_element();
        }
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
        let mut panel = panel.child(summary.to_owned());
        if let Some(list) = self.view.as_deref().and_then(View::list) {
            if let Some(pool) = list.pools.first() {
                panel = panel.child(pool.name.clone()).child(pool.line.clone());
            } else if let Some(note) = &list.pools_note {
                panel = panel.child(note.clone());
            }
        }
        let token = if self.visible {
            self.token.render(self.view.as_deref(), window, cx)
        } else {
            None
        };
        let quit_item = self.view.as_ref().and_then(|view| {
            view.menu
                .items
                .iter()
                .find(|item| item.action == marshal_view::Action::Quit)
        });
        let quit_label = quit_item.map_or("Quit Marshal", |item| item.label.as_str());
        let quit = if quit_item.is_some_and(|item| item.available) {
            button("quit", quit_label.into(), &colors)
                .on_click(
                    cx.listener(|screen, _, _, _| screen.bridge.send(Effect::Menu("quit".into()))),
                )
                .into_any_element()
        } else {
            token::unavailable(
                "quit",
                quit_label,
                quit_item
                    .and_then(|item| item.reason.as_deref())
                    .unwrap_or("Waiting for the agent's state."),
                &colors,
                window,
                cx,
            )
            .into_any_element()
        };
        panel
            .id("marshal-panel")
            .overflow_y_scroll()
            .child(routing::controls(self, window, cx))
            .children(token)
            .child(
                div()
                    .id(("announcement", self.announcement_id))
                    .role(Role::Status)
                    .child(self.announced.clone()),
            )
            .child(quit)
            .into_any_element()
    }
}

#[cfg(all(test, debug_assertions, target_os = "linux"))]
mod lifecycle_test;
