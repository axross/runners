use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Bounds, Context, FocusHandle, TitlebarOptions, Window, WindowBounds,
    WindowOptions, px, size,
};
use marshal_session::{Handle, Then};
use marshal_view::Confirmation;
use tokio::sync::oneshot;

struct Question {
    words: Confirmation,
    cancel: FocusHandle,
    answer: Option<oneshot::Sender<bool>>,
}

pub(super) fn open(
    words: Confirmation,
    then: Then,
    handle: Handle,
    cx: &mut App,
) -> Result<AnyWindowHandle, Box<dyn std::error::Error>> {
    let (answer, answered) = oneshot::channel();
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
        ..Default::default()
    };
    let (window, _) = gpui_kit::open_window(options, cx, |window, cx| {
        let cancel = cx.focus_handle();
        cancel.focus(window, cx);
        cx.new(|_| Question {
            words,
            cancel,
            answer: Some(answer),
        })
    })?;
    cx.spawn(async move |_| {
        if answered.await == Ok(true) {
            match then {
                Then::Quit => handle.quit(),
                Then::Act(act) => {
                    let _ = handle.act(act).await;
                }
            }
        }
    })
    .detach();
    Ok(window)
}

impl Question {
    fn answer(&mut self, yes: bool, window: &mut Window) {
        if let Some(answer) = self.answer.take() {
            let _ = answer.send(yes);
        }
        window.remove_window();
    }
}

impl Render for Question {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (panel, colors) = super::panel(window);
        panel
            .on_key_down(
                cx.listener(|question, key: &gpui_kit::KeyDownEvent, window, _| {
                    if key.keystroke.key == "escape" {
                        question.answer(false, window);
                    }
                }),
            )
            .child(self.words.title.clone())
            .child(self.words.body.clone())
            .child(
                super::button("cancel", self.words.cancel.clone(), &colors)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|question, _, window, _| question.answer(false, window))),
            )
            .child(
                super::button("confirm", self.words.confirm.clone(), &colors)
                    .on_click(cx.listener(|question, _, window, _| question.answer(true, window))),
            )
    }
}
