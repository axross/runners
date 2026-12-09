//! Exercise the real foreground event loop with Pre's display-free Linux windows.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use gpui_kit::{App, KeyUpEvent, Keystroke, PlatformInput, QuitMode};
use marshal_cli::{agent::Launch, instance::roots::Roots};
use marshal_session::{
    Act, Library, Log, NoUpdates, OwnExecutable, Present, Seams, Session, Shown, Then, WallClock,
};
use marshal_view::{Clock, Confirmation, Connection, Input, build};

use super::{Delivery, Effect, Resident, attach, bridge, open, question::Pending};

struct Silent;
impl Log for Silent {
    fn info(&self, _: &str) {}
    fn warn(&self, _: &str) {}
}

#[test]
fn a_closed_window_reopens_on_the_latest_view() {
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
            let keystroke = Keystroke::parse("enter").unwrap();
            window.dispatch_keystroke(keystroke.clone(), cx);
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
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
        bridge.send(bridge::Effect::Shutdown);
    })
    .detach();
}
