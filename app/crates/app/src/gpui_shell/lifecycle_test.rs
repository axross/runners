//! Exercise the real foreground event loop with Pre's display-free Linux windows.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use gpui_kit::accesskit::{Action, Node};
use gpui_kit::base::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Context, Element, Entity, EntityInputHandler, KeyUpEvent, Keystroke, MouseButton,
    MouseDownEvent, MouseUpEvent, Pixels, PlatformInput, QuitMode, Role, Window, div, px,
};
use marshal_cli::{agent::Launch, instance::roots::Roots};
use marshal_session::{
    Act, ConfigAnswer, Library, Log, NoUpdates, OwnExecutable, Present, Seams, Session, Shown,
    Then, WallClock,
};
use marshal_view::{Clock, Confirmation, Connection, Input, build};

use super::{Delivery, Effect, Resident, Screen, attach, bridge, open, question::Pending};

struct Silent;
impl Log for Silent {
    fn info(&self, _: &str) {}
    fn warn(&self, _: &str) {}
}

#[test]
fn the_window_reopens_with_its_latest_view_and_ordinary_draft() {
    let (done, finished) = mpsc::channel();
    let foreground = std::thread::spawn(move || {
        gpui_kit::platform::headless()
            .with_quit_mode(QuitMode::Explicit)
            .run(exercise);
        done.send(()).unwrap();
    });
    finished.recv_timeout(Duration::from_secs(15)).unwrap();
    foreground.join().unwrap();
}

fn exercise(cx: &mut App) {
    gpui_kit::init(cx);
    let (bridge, inbox) = bridge::channel();
    // The session is never run. Reads resolve as disconnected while the test
    // delivers the same messages a live session would send to its presenter.
    let (_, handle) = Session::new(Seams {
        dial: Library::new(Roots::for_tests(&std::env::temp_dir()), "test"),
        launcher: Arc::new(OwnExecutable::at(PathBuf::new(), Arc::new(Silent))),
        present: bridge.clone(),
        log: Arc::new(Silent),
        time: Arc::new(WallClock::new(|| 0)),
        version: "test".into(),
        agent_version: "test".into(),
        launch: Launch::Stopped,
        fresh: false,
        updater: None,
        processes: Arc::new(NoUpdates),
        record: Arc::new(NoUpdates),
        words: marshal_view::HOST,
        login_item: None,
    });
    attach(handle, bridge.clone(), inbox, true, cx).unwrap();
    let screen = cx.global::<Resident>().screen.clone();
    assert!(cx.windows().is_empty());
    let question = |then| {
        Delivery::Effect(Effect::Question {
            question: Confirmation {
                title: "Stop?".into(),
                body: "A runner is working.".into(),
                confirm: "Stop".into(),
                cancel: "Cancel".into(),
            },
            then,
        })
    };
    let standalone = screen.update(cx, |screen, cx| {
        screen.deliver(question(Then::Quit), cx);
        let pending = screen.question.as_ref().unwrap().window();
        screen.deliver(question(Then::Act(Act::StopAll)), cx);
        assert_eq!(screen.question.as_ref().unwrap().window(), pending);
        pending
    });
    assert_eq!(cx.windows(), [standalone]);
    standalone
        .update(cx, |_, window, cx| {
            press("enter", window, cx);
        })
        .unwrap();
    assert!(screen.read(cx).question.is_none());
    assert!(cx.windows().is_empty());
    bridge.send(Effect::Show);
    cx.spawn(async move |cx| {
        let first = loop {
            if let Some(first) = cx.update(|cx| screen.read(cx).main) {
                break first;
            }
            cx.background_executor()
                .timer(Duration::from_millis(10))
                .await;
        };
        cx.update(|cx| {
            // The headless platform reports every window hidden. Deliver the
            // same visibility change as a desktop window becoming visible.
            screen.update(cx, |screen, cx| {
                screen.deliver(Delivery::Effect(Effect::WindowShown), cx);
                screen.deliver(question(Then::Act(Act::StopAll)), cx);
                assert!(matches!(screen.question, Some(Pending::InMain(_, _))));
                screen.deliver(question(Then::Quit), cx);
                assert!(matches!(screen.question, Some(Pending::InMain(_, _))));
            });
            assert_eq!(cx.windows(), [first]);
        });
        first
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.update(|cx| {
            assert!(screen.read(cx).main.is_none());
            assert!(screen.read(cx).question.is_none());
        });
        let expected = build(&Input::new(
            Connection::StartingMarshal,
            None,
            Clock::new(0, 0),
        ));
        bridge.present(&Shown {
            revision: 2,
            view: expected.clone(),
            announce: vec!["while closed".into()],
        });
        // Wait for the foreground mailbox to deliver the snapshot independently
        // of any window. The outer test bounds the complete event loop.
        while !cx.update(|cx| screen.read(cx).view.is_some()) {
            cx.background_executor()
                .timer(Duration::from_millis(10))
                .await;
        }
        cx.update(|cx| {
            open(&screen, cx).unwrap();
            let state = screen.read(cx);
            assert_eq!(state.view.as_deref(), Some(&expected));
            assert_ne!(state.main.unwrap(), first);
            assert!(state.announcements.is_empty());
            assert!(state.announced.is_empty());
        });
        cx.update(|cx| exercise_fields(&screen, cx));
        bridge.send(bridge::Effect::Shutdown);
    })
    .detach();
}

fn exercise_fields(screen: &Entity<Screen>, cx: &mut App) {
    let snapshot =
        serde_json::from_str(include_str!("../../../view/tests/fixtures/running.json")).unwrap();
    let view =
        build(&Input::new(Connection::Connected, Some(&snapshot), Clock::new(0, 0)).editor(true));
    screen.update(cx, |screen, cx| {
        screen.deliver(Delivery::Snapshot(Box::new(view)), cx);
        let read = serde_json::from_value(serde_json::json!({
            "status": "valid", "revision": "r1", "settings": {"routing_label": "initial"}
        }))
        .unwrap();
        screen.routing.read(ConfigAnswer::Read(read)).unwrap();
        screen.set_visible(true, cx);
    });
    let first = screen.read(cx).main.unwrap();
    let hidden = first
        .update(cx, |_, window, cx| {
            window.draw(cx).clear(cx);
            let fields = screen.read(cx);
            let draft = fields.routing.input().unwrap().clone();
            let token = fields.token.input().unwrap().clone();
            draft.update(cx, |state, cx| {
                state.replace_all("edited-label", window, cx)
            });
            token.update(cx, |state, cx| {
                state.set_value("previous-unsent-entry", window, cx);
                state.replace_all("discard-on-hide", window, cx);
            });
            screen.update(cx, |screen, cx| {
                screen.visibility_changed(false, window, cx)
            });
            assert!(token.read(cx).value().is_empty());
            window.remove_window();
            token
        })
        .unwrap();
    assert!(screen.read(cx).main.is_none());
    assert!(screen.read(cx).token.input().is_none());
    assert_cleared_history(hidden, cx);
    open(screen, cx).unwrap();
    screen.update(cx, |screen, cx| screen.set_visible(true, cx));
    let reopened = screen.read(cx).main.unwrap();
    assert_ne!(first, reopened);
    let submitted = reopened
        .update(cx, |_, window, cx| {
            window.draw(cx).clear(cx);
            let fields = screen.read(cx);
            assert_eq!(
                fields.routing.input().unwrap().read(cx).value(),
                "edited-label"
            );
            let token = fields.token.input().unwrap().clone();
            assert!(token.read(cx).value().is_empty());
            token.update(cx, |input, cx| input.focus(window, cx));
            window.draw(cx).clear(cx);
            let field = window.focused(cx).unwrap();
            press("tab", window, cx);
            let save = window.focused(cx).unwrap();
            assert_ne!(field, save);
            for key in ["space", "enter"] {
                press(key, window, cx);
                assert!(save.is_focused(window));
                assert_eq!(screen.read(cx).token.input(), Some(&token));
                assert!(token.read(cx).value().is_empty());
            }
            token.update(cx, |input, cx| {
                input.set_value("previous-entry", window, cx);
                input.replace_all("test-entry", window, cx);
                input.set_selected_range(0..10, cx);
                assert!(!input.is_copyable());
                assert_eq!(
                    input.text_for_range(0..10, &mut None, window, cx),
                    Some("•".repeat(10))
                );
            });
            screen.update(cx, |screen, cx| {
                screen
                    .token
                    .submit(screen.view.as_deref(), &screen.handle, window, cx);
                assert!(screen.token.input().is_none());
            });
            assert!(token.read(cx).value().is_empty());
            token
        })
        .unwrap();
    assert_cleared_history(submitted, cx);
    exercise_unavailable_save(cx);
    super::routing::exercise_review_bounds(screen, cx);
}

// Keep the old input alive in a test window so Undo and Redo reach
// the same editing history even after the production form has dropped it.
fn assert_cleared_history(input: Entity<InputState>, cx: &mut App) {
    let (probe, _) = gpui_kit::open_window(Default::default(), cx, |_, cx| {
        cx.new(|_| ClearedInput(input.clone()))
    })
    .unwrap();
    probe
        .update(cx, |_, window, cx| {
            input.update(cx, |state, cx| state.focus(window, cx));
            window.draw(cx).clear(cx);
            for key in ["ctrl-z", "ctrl-y"] {
                assert!(window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx));
                assert!(input.read(cx).value().is_empty());
            }
            window.remove_window();
        })
        .unwrap();
}

struct ClearedInput(Entity<InputState>);

impl Render for ClearedInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0.update(cx, |input, cx| {
            let field = input.render(window, cx).into_element();
            let mut node = Node::new(field.a11y_role().unwrap());
            field.write_a11y_info(&mut node);
            assert_eq!(node.role(), Role::PasswordInput);
            assert_eq!(node.label(), Some("Token for owner/app"));
            assert_eq!(node.value(), None);
            field.into_any_element()
        })
    }
}

#[test]
fn token_accessibility_names_the_field_and_suppresses_the_value() {
    let field = super::token::accessibility("Token for owner/app".into());
    assert_eq!(field.role(), Some(Role::PasswordInput));
    assert_eq!(
        field.label().map(|label| label.as_ref()),
        Some("Token for owner/app")
    );
    assert!(!field.value_exposed());
}

fn press(key: &'static str, window: &mut Window, cx: &mut App) {
    let keystroke = Keystroke::parse(key).unwrap();
    window.dispatch_keystroke(keystroke.clone(), cx);
    window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
}

struct EmptySave(Rc<Cell<Bounds<Pixels>>>);

impl Render for EmptySave {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (_, colors) = super::panel(window);
        let reason = "Unavailable: the field is empty.";
        let button = super::token::unavailable_button(
            "token-save",
            "Save token",
            reason,
            &colors,
            window,
            cx,
        );
        let mut node = Node::new(button.a11y_role().unwrap());
        button.write_a11y_info(&mut node);
        assert_eq!(node.role(), Role::Button);
        assert_eq!(node.description(), Some(reason));
        assert_eq!(node.label(), Some("Save token"));
        assert!(node.is_disabled());
        assert!(!node.supports_action(Action::Click));
        let bounds = self.0.clone();
        div()
            .child(button)
            .on_children_prepainted(move |children, _, _| {
                bounds.set(*children.first().unwrap());
            })
    }
}

fn exercise_unavailable_save(cx: &mut App) {
    let bounds = Rc::new(Cell::new(Bounds::default()));
    let (probe, _) = gpui_kit::open_window(Default::default(), cx, |_, cx| {
        cx.new(|_| EmptySave(bounds.clone()))
    })
    .unwrap();
    probe
        .update(cx, |_, window, cx| {
            window.blur(cx);
            window.draw(cx).clear(cx);
            assert!(window.focused(cx).is_none());
            press("tab", window, cx);
            let save = window
                .focused(cx)
                .expect("Tab reaches the unavailable button");
            for key in ["space", "enter"] {
                press(key, window, cx);
                assert!(save.is_focused(window));
            }
            let bounds = bounds.get();
            assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
            let position = bounds.center();
            assert!(
                window.bounds().size.width > position.x && window.bounds().size.height > position.y
            );

            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    position,
                    button: MouseButton::Left,
                    modifiers: Default::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            window.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    position,
                    button: MouseButton::Left,
                    modifiers: Default::default(),
                    click_count: 1,
                }),
                cx,
            );
            assert!(save.is_focused(window));
            window.remove_window();
        })
        .unwrap();
}
