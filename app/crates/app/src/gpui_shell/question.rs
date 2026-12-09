use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, Bounds, Context, Entity, FocusHandle, TitlebarOptions, WeakEntity, Window,
    WindowBounds, WindowKind, WindowOptions, px, size,
};
use marshal_session::{Act, Handle, Then};
use marshal_view::Confirmation;

use super::Screen;

pub(super) enum Pending {
    InMain(AnyWindowHandle, Entity<Question>),
    Separate(AnyWindowHandle),
}

impl Pending {
    pub(super) fn window(&self) -> AnyWindowHandle {
        match self {
            Self::InMain(window, _) | Self::Separate(window) => *window,
        }
    }
}

pub(super) struct Question {
    words: Confirmation,
    cancel: FocusHandle,
    then: Option<Then>,
    handle: Handle,
    main: Option<WeakEntity<Screen>>,
}

pub(super) fn ask(
    screen: &mut Screen,
    words: Confirmation,
    then: Then,
    cx: &mut Context<Screen>,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(pending) = &screen.question {
        pending
            .window()
            .update(cx, |_, window, _| window.activate_window())?;
        cx.activate(true);
        return Ok(());
    }
    let cancel = cx.focus_handle();
    let mut question = Question {
        words,
        cancel: cancel.clone(),
        then: Some(then),
        handle: screen.handle.clone(),
        main: None,
    };
    if matches!(then, Then::Act(Act::StopAll | Act::StopBuild))
        && screen.visible
        && let Some(main) = screen.main
    {
        question.main = Some(cx.weak_entity());
        let question = cx.new(|_| question);
        main.update(cx, |_, window, cx| {
            window.activate_window();
            cancel.focus(window, cx);
        })?;
        screen.question = Some(Pending::InMain(main, question));
    } else {
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Marshal".into()),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(440.), px(240.)),
                cx,
            ))),
            kind: WindowKind::Floating,
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        };
        let (window, _) = gpui_kit::open_window(options, cx, |window, cx| {
            cancel.focus(window, cx);
            cx.new(|_| question)
        })?;
        screen.question = Some(Pending::Separate(window));
    }
    cx.activate(true);
    Ok(())
}

impl Question {
    fn answer(&mut self, yes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(then) = self.then.take() else { return };
        if let Some(main) = &self.main {
            let _ = main.update(cx, |screen, cx| {
                screen.question = None;
                cx.notify();
            });
        } else {
            window.remove_window();
        }
        if yes {
            match then {
                Then::Quit => self.handle.quit(),
                Then::Act(act) => {
                    let handle = self.handle.clone();
                    cx.spawn(async move |_, _| {
                        let _ = handle.act(act).await;
                    })
                    .detach();
                }
            }
        }
    }
}

impl Render for Question {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (panel, colors) = super::panel(window);
        panel
            .on_key_down(
                cx.listener(|question, key: &gpui_kit::KeyDownEvent, window, cx| {
                    if key.keystroke.key == "escape" {
                        question.answer(false, window, cx);
                    }
                }),
            )
            .child(self.words.title.clone())
            .child(self.words.body.clone())
            .child(
                super::button("cancel", self.words.cancel.clone(), &colors)
                    .track_focus(&self.cancel)
                    .on_click(
                        cx.listener(|question, _, window, cx| question.answer(false, window, cx)),
                    ),
            )
            .child(
                super::button("confirm", self.words.confirm.clone(), &colors).on_click(
                    cx.listener(|question, _, window, cx| question.answer(true, window, cx)),
                ),
            )
    }
}
